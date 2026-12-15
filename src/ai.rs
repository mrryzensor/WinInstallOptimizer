use crate::models::{AiProviderKind, AiSettings, ScriptLanguage};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static KEY_ROTATION_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug)]
pub enum AiStreamEvent {
    Reset,
    Status(String),
    Chunk(String),
    Done { provider: String, model: String },
    Error(String),
}

#[derive(Debug)]
struct ApiCallError {
    status: Option<u16>,
    message: String,
    streamed_any: bool,
}

impl ApiCallError {
    fn is_overloaded(&self) -> bool {
        matches!(self.status, Some(500 | 502 | 503 | 504))
            || self.message.to_lowercase().contains("overloaded")
            || self.message.to_lowercase().contains("high demand")
            || self.message.to_lowercase().contains("unavailable")
    }

    fn is_rate_limited(&self) -> bool {
        self.status == Some(429)
            || self.message.to_lowercase().contains("quota")
            || self.message.to_lowercase().contains("rate limit")
            || self.message.to_lowercase().contains("resource_exhausted")
    }

    fn is_model_invalid(&self) -> bool {
        self.status == Some(404) || self.message.to_lowercase().contains("not found")
    }

    fn is_thinking_unsupported(&self) -> bool {
        self.status == Some(400)
            && (self.message.to_lowercase().contains("thinking")
                || self.message.to_lowercase().contains("generation_config")
                || self.message.to_lowercase().contains("generationconfig"))
    }
}

fn http_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(45)))
        .timeout_recv_body(Some(Duration::from_secs(240)))
        .build();
    config.into()
}

/// Extracts a concise human-readable error message from a JSON error response body.
fn parse_api_error_body(status: u16, raw_body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(raw_body) {
        if let Some(msg) = val["error"]["message"].as_str() {
            let clean: String = msg.chars().take(160).collect();
            return format!("HTTP {status}: {clean}");
        }
        if let Some(msg) = val[0]["error"]["message"].as_str() {
            let clean: String = msg.chars().take(160).collect();
            return format!("HTTP {status}: {clean}");
        }
    }
    let clean: String = raw_body.trim().chars().take(140).collect();
    if clean.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}: {clean}")
    }
}

/// Strips markdown code fences (` ```powershell ... ``` `) if an AI model included them despite instructions.
pub fn strip_markdown_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_first_line = match rest.find('\n') {
            Some(pos) => &rest[pos + 1..],
            None => rest,
        };
        let without_closing = after_first_line
            .trim_end()
            .strip_suffix("```")
            .unwrap_or(after_first_line);
        return without_closing.trim().to_string();
    }
    trimmed.to_string()
}

/// Extracts `(major, minor)` version numbers from a Gemini model name (e.g. `gemini-4-hydrogen` -> `(4, 0)`, `gemini-3.8-flash` -> `(3, 8)`).
fn gemini_version_tuple(name: &str) -> (u32, u32) {
    let rest = name.strip_prefix("gemini-").unwrap_or(name);
    let ver_part = rest.split('-').next().unwrap_or("");
    let mut parts = ver_part.split('.');
    let major = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    (major, minor)
}

fn is_usable_gemini_text_model(name: &str) -> bool {
    let n = name.to_lowercase();
    if !n.starts_with("gemini-") {
        return false;
    }
    let excluded = [
        "-tts",
        "-image",
        "-audio",
        "-robotics",
        "-computer-use",
        "-embedding",
        "-live",
        "-veo",
        "-aqa",
        "gemini-1.0",
        "gemini-1.5",
        "exp-08",
        "exp-11",
        "exp-12",
    ];
    !excluded.iter().any(|bad| n.contains(bad))
}

/// Fetches live available models from the provider's API, prioritizing fast/cheap/free models first.
pub fn fetch_models_for_provider(
    kind: AiProviderKind,
    api_key: &str,
) -> Result<Vec<String>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Ingresa una API key primero.".into());
    }
    let agent = http_agent();

    match kind {
        AiProviderKind::Gemini => {
            let mut resp = agent
                .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=200")
                .header("x-goog-api-key", key)
                .call()
                .map_err(|e| format!("Error Gemini API: {e}"))?;
            let status = resp.status().as_u16();
            if status >= 400 {
                let err_text = resp.body_mut().read_to_string().unwrap_or_default();
                return Err(parse_api_error_body(status, &err_text));
            }
            let json: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("JSON inválido: {e}"))?;
            let mut models: Vec<String> = json["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            let methods = m["supportedGenerationMethods"].as_array()?;
                            let supports_gen = methods
                                .iter()
                                .any(|v| v.as_str() == Some("generateContent"));
                            if !supports_gen {
                                return None;
                            }
                            let name = m["name"].as_str()?;
                            Some(name.trim_start_matches("models/").to_string())
                        })
                        .filter(|n| is_usable_gemini_text_model(n))
                        .collect()
                })
                .unwrap_or_default();

            models.sort_by_key(|m| {
                let (maj, min) = gemini_version_tuple(m);
                let is_preview = u8::from(m.contains("preview") || m.contains("exp"));
                let tier = if m.contains("hydrogen") {
                    0
                } else if m.contains("flash-lite") {
                    1
                } else if m.contains("flash") {
                    2
                } else {
                    3
                };
                (std::cmp::Reverse((maj, min)), tier, is_preview)
            });
            models.dedup();
            if models.is_empty() {
                return Ok(kind.fallback_models());
            }
            Ok(models)
        }
        AiProviderKind::OpenAI => {
            let mut resp = agent
                .get("https://api.openai.com/v1/models")
                .header("Authorization", &format!("Bearer {key}"))
                .call()
                .map_err(|e| format!("Error OpenAI API: {e}"))?;
            let status = resp.status().as_u16();
            if status >= 400 {
                let err_text = resp.body_mut().read_to_string().unwrap_or_default();
                return Err(parse_api_error_body(status, &err_text));
            }
            let json: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("JSON inválido: {e}"))?;
            let mut models: Vec<String> = json["data"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["id"].as_str().map(String::from))
                        .filter(|id| {
                            (id.starts_with("gpt-4")
                                || id.starts_with("gpt-5")
                                || id.starts_with("gpt-6")
                                || id.starts_with("o3")
                                || id.starts_with("o4"))
                                && !id.contains("realtime")
                                && !id.contains("audio")
                                && !id.contains("transcribe")
                                && !id.contains("image")
                                && !id.contains("tts")
                        })
                        .collect()
                })
                .unwrap_or_default();

            models.sort_by_key(|m| {
                if m.contains("mini") || m.contains("nano") {
                    0
                } else {
                    1
                }
            });
            if models.is_empty() {
                return Ok(kind.fallback_models());
            }
            Ok(models)
        }
        AiProviderKind::Claude => {
            let mut resp = agent
                .get("https://api.anthropic.com/v1/models")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .call()
                .map_err(|e| format!("Error Anthropic API: {e}"))?;
            let status = resp.status().as_u16();
            if status >= 400 {
                let err_text = resp.body_mut().read_to_string().unwrap_or_default();
                return Err(parse_api_error_body(status, &err_text));
            }
            let json: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("JSON inválido: {e}"))?;
            let mut models: Vec<String> = json["data"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["id"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            models.sort_by_key(|m| if m.contains("haiku") { 0 } else { 1 });
            if models.is_empty() {
                return Ok(kind.fallback_models());
            }
            Ok(models)
        }
    }
}

/// Encodes raw bytes into standard Base64 without external dependencies.
fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Rotates keys using a global round-robin offset so consecutive requests balance load across projects.
fn rotated_keys(all_keys: &[String], enable_failover: bool) -> Vec<(usize, String)> {
    if all_keys.is_empty() {
        return Vec::new();
    }
    let start = KEY_ROTATION_COUNTER.fetch_add(1, Ordering::Relaxed) % all_keys.len();
    let count = if enable_failover { all_keys.len() } else { 1 };
    (0..count)
        .map(|offset| {
            let idx = (start + offset) % all_keys.len();
            (idx + 1, all_keys[idx].clone())
        })
        .collect()
}

/// Generates a Windows script using AI with real-time streaming, round-robin key load-balancing,
/// low-latency thinking configuration, SSE->REST fallback, and multi-model/provider failover.
pub fn generate_script_streaming(
    settings: AiSettings,
    user_prompt: String,
    lang: ScriptLanguage,
    attached_image: Option<(String, Vec<u8>)>,
    on_event: impl Fn(AiStreamEvent) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("ai-script-gen".into())
        .spawn(move || {
            let candidates: Vec<_> = settings
                .providers
                .iter()
                .filter(|p| p.enabled && !p.all_api_keys().is_empty())
                .cloned()
                .collect();

            if candidates.is_empty() {
                on_event(AiStreamEvent::Error(
                    "No hay ninguna API key configurada. Ve a la pestaña Ajustes para ingresar tu clave de Gemini, ChatGPT o Claude.".into(),
                ));
                return;
            }

            let system_prompt = match lang {
                ScriptLanguage::PowerShell => {
                    "Eres un experto ingeniero de sistemas Windows. Genera ÚNICAMENTE código PowerShell (.ps1) válido, seguro y listo para ejecutarse como Administrador en Windows 10/11. \
                    OBLIGATORIO: El script DEBE abrir una interfaz gráfica moderna en modo oscuro (usando System.Windows.Forms o WPF PresentationFramework, con fondo oscuro #0F172A/#121212, tarjetas #1E293B, texto claro y botones modernos). \
                    Asegúrate de que la ventana aparezca al frente al abrirse (por ejemplo activándola con Activate() / Topmost temporal). \
                    Si usas XAML en WPF, NO uses caracteres especiales XML sin escapar (&) ni emojis complejos que rompan XamlReader. \
                    NUNCA ejecutes acciones destructivas automáticamente al iniciar; muestra primero la ventana permitiendo elegir o confirmar con botones claros ('Ejecutar' / 'Cancelar') y progreso/estado en la interfaz. \
                    NO incluyas texto introductorio ni bloques markdown ```; devuelve únicamente el código PowerShell."
                }
                ScriptLanguage::Batch => {
                    "Eres un experto ingeniero de sistemas Windows. Genera ÚNICAMENTE código Batch (.bat) válido, seguro y listo para ejecutarse como Administrador en Windows 10/11. \
                    NUNCA ejecutes acciones destructivas automáticamente sin pedir confirmación clara al usuario primero (usando choice o set /p). \
                    NO incluyas texto introductorio ni bloques markdown ```; devuelve únicamente el código Batch."
                }
            };

            let max_providers = if settings.enable_failover {
                candidates.len()
            } else {
                1
            };

            let image_b64 = attached_image
                .as_ref()
                .map(|(mime, bytes)| (mime.as_str(), base64_encode(bytes)));

            let mut last_err = String::new();

            for provider in candidates.into_iter().take(max_providers) {
                let primary_model = if provider.selected_model.trim().is_empty() {
                    provider.kind.default_model().to_string()
                } else {
                    provider.selected_model.clone()
                };

                let mut models_to_try = vec![primary_model];
                if settings.enable_failover {
                    // Chain stable fallback models first, then discovered models, so we rapidly hit high-availability endpoints
                    for m in provider
                        .kind
                        .fallback_models()
                        .iter()
                        .chain(provider.available_models.iter())
                    {
                        let usable = match provider.kind {
                            AiProviderKind::Gemini => is_usable_gemini_text_model(m),
                            _ => !m.contains("-tts") && !m.contains("-image"),
                        };
                        if usable && !models_to_try.contains(m) {
                            models_to_try.push(m.clone());
                            if models_to_try.len() >= 6 {
                                break;
                            }
                        }
                    }
                }

                let all_keys = provider.all_api_keys();
                let keys_to_try = rotated_keys(&all_keys, settings.enable_failover);

                for model in &models_to_try {
                    for (attempt_idx, (key_num, api_key)) in keys_to_try.iter().enumerate() {
                        on_event(AiStreamEvent::Reset);
                        on_event(AiStreamEvent::Status(format!(
                            "Generando con {} ({}{})...",
                            provider.kind.label(),
                            model,
                            if all_keys.len() > 1 {
                                format!(" · Clave #{key_num}")
                            } else {
                                String::new()
                            }
                        )));

                        let res = match provider.kind {
                            AiProviderKind::Gemini => call_gemini_resilient(
                                api_key,
                                model,
                                &system_prompt,
                                &user_prompt,
                                image_b64.as_ref().map(|(m, b)| (*m, b.as_str())),
                                *key_num,
                                all_keys.len(),
                                &on_event,
                            ),
                            AiProviderKind::OpenAI => stream_openai(
                                api_key,
                                model,
                                &system_prompt,
                                &user_prompt,
                                image_b64.as_ref().map(|(m, b)| (*m, b.as_str())),
                                &on_event,
                            ),
                            AiProviderKind::Claude => stream_claude(
                                api_key,
                                model,
                                &system_prompt,
                                &user_prompt,
                                image_b64.as_ref().map(|(m, b)| (*m, b.as_str())),
                                &on_event,
                            ),
                        };

                        match res {
                            Ok(()) => {
                                on_event(AiStreamEvent::Done {
                                    provider: provider.kind.label().to_string(),
                                    model: model.clone(),
                                });
                                return;
                            }
                            Err(err) => {
                                last_err = format!(
                                    "{} ({}, Clave #{key_num}): {}",
                                    provider.kind.label(),
                                    model,
                                    err.message
                                );

                                // Model not found or server-side 503 overload: skip remaining keys for this model
                                // and immediately switch to a lighter/different model pool.
                                if err.is_model_invalid() || err.is_overloaded() {
                                    break;
                                }

                                // Rate-limited (429): brief pause before rotating to next API key
                                if err.is_rate_limited() && attempt_idx + 1 < keys_to_try.len() {
                                    std::thread::sleep(Duration::from_millis(750));
                                }
                            }
                        }
                    }
                }

                if !settings.enable_failover {
                    break;
                }
            }

            on_event(AiStreamEvent::Error(format!(
                "No se pudo completar tras reintentos/failover. Último error: {last_err}"
            )));
        })
        .ok();
}

/// Builds the Gemini JSON payload with low-latency `thinkingConfig` when `use_thinking_config` is true,
/// avoiding default `"high"` thinking delays and Free-Tier 503 TPU rejections.
fn build_gemini_body(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    use_thinking_config: bool,
) -> Value {
    let mut parts = vec![serde_json::json!({ "text": user_prompt })];
    if let Some((mime, b64)) = image {
        parts.push(serde_json::json!({
            "inline_data": { "mime_type": mime, "data": b64 }
        }));
    }

    let m_low = model.to_lowercase();
    let mut gen_cfg = serde_json::json!({
        "temperature": 0.2,
        "maxOutputTokens": 8192
    });

    if use_thinking_config {
        if m_low.starts_with("gemini-4") || m_low.starts_with("gemini-3") {
            gen_cfg["thinkingConfig"] = serde_json::json!({
                "thinkingLevel": "low"
            });
        } else if m_low.contains("2.5-flash") {
            gen_cfg["thinkingConfig"] = serde_json::json!({
                "thinkingBudget": 0
            });
        }
    }

    serde_json::json!({
        "systemInstruction": { "parts": [{ "text": system_prompt }] },
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": gen_cfg
    })
}

/// Extracts non-thought text chunks from a Gemini `candidates` JSON object.
fn extract_gemini_text_parts(val: &Value) -> String {
    let mut out = String::new();
    if let Some(parts) = val["candidates"][0]["content"]["parts"].as_array() {
        for part in parts {
            if part["thought"].as_bool() == Some(true) {
                continue;
            }
            if let Some(t) = part["text"].as_str() {
                out.push_str(t);
            }
        }
    }
    out
}

/// Resilient Gemini caller:
/// 1. Tries SSE `:streamGenerateContent?alt=sse` with `x-goog-api-key` header and low-latency `thinkingConfig`.
/// 2. If the model rejects `thinkingConfig` (HTTP 400), retries cleanly without `thinkingConfig`.
/// 3. If SSE streaming nodes return 503/timeout before streaming, backs off 1.2s and falls back to standard REST `:generateContent`.
#[allow(clippy::too_many_arguments)]
fn call_gemini_resilient(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    key_num: usize,
    total_keys: usize,
    on_event: &dyn Fn(AiStreamEvent),
) -> Result<(), ApiCallError> {
    let mut use_thinking = true;
    let first = stream_gemini_once(
        api_key,
        model,
        system_prompt,
        user_prompt,
        image,
        use_thinking,
        on_event,
    );

    let err = match first {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };

    // Automatic recovery if a preview/legacy variant doesn't accept thinkingConfig
    if err.is_thinking_unsupported() {
        use_thinking = false;
        on_event(AiStreamEvent::Reset);
        if let Ok(()) = stream_gemini_once(
            api_key,
            model,
            system_prompt,
            user_prompt,
            image,
            use_thinking,
            on_event,
        ) {
            return Ok(());
        }
    }

    // If SSE streaming endpoint is overloaded (503) or dropped before streaming, fall back to REST :generateContent
    if err.is_overloaded() || (!err.streamed_any && err.status.is_none()) {
        std::thread::sleep(Duration::from_millis(1200));
        on_event(AiStreamEvent::Reset);
        on_event(AiStreamEvent::Status(format!(
            "Streaming saturado en {model}{} -> probando modo directo REST...",
            if total_keys > 1 {
                format!(" (Clave #{key_num})")
            } else {
                String::new()
            }
        )));
        return generate_gemini_rest_once(
            api_key,
            model,
            system_prompt,
            user_prompt,
            image,
            use_thinking,
            on_event,
        );
    }

    Err(err)
}

fn stream_gemini_once(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    use_thinking_config: bool,
    on_event: &dyn Fn(AiStreamEvent),
) -> Result<(), ApiCallError> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"
    );
    let body = build_gemini_body(model, system_prompt, user_prompt, image, use_thinking_config);

    let mut resp = http_agent()
        .post(&url)
        .header("x-goog-api-key", api_key)
        .send_json(&body)
        .map_err(|e| ApiCallError {
            status: None,
            message: format!("{e}"),
            streamed_any: false,
        })?;

    let status = resp.status().as_u16();
    if status >= 400 {
        let raw = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(ApiCallError {
            status: Some(status),
            message: parse_api_error_body(status, &raw),
            streamed_any: false,
        });
    }

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut streamed_any = false;
    for line_res in reader.lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(e) => {
                if streamed_any {
                    break;
                }
                return Err(ApiCallError {
                    status: None,
                    message: format!("Stream interrumpido: {e}"),
                    streamed_any,
                });
            }
        };
        if let Some(data) = line.strip_prefix("data: ")
            && let Ok(val) = serde_json::from_str::<Value>(data.trim())
        {
            let chunk = extract_gemini_text_parts(&val);
            if !chunk.is_empty() {
                streamed_any = true;
                on_event(AiStreamEvent::Chunk(chunk));
            }
        }
    }

    if !streamed_any {
        return Err(ApiCallError {
            status: None,
            message: "Respuesta vacía del modelo".into(),
            streamed_any: false,
        });
    }
    Ok(())
}

fn generate_gemini_rest_once(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    use_thinking_config: bool,
    on_event: &dyn Fn(AiStreamEvent),
) -> Result<(), ApiCallError> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );
    let body = build_gemini_body(model, system_prompt, user_prompt, image, use_thinking_config);

    let mut resp = http_agent()
        .post(&url)
        .header("x-goog-api-key", api_key)
        .send_json(&body)
        .map_err(|e| ApiCallError {
            status: None,
            message: format!("{e}"),
            streamed_any: false,
        })?;

    let status = resp.status().as_u16();
    if status >= 400 {
        let raw = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(ApiCallError {
            status: Some(status),
            message: parse_api_error_body(status, &raw),
            streamed_any: false,
        });
    }

    let val: Value = resp.body_mut().read_json().map_err(|e| ApiCallError {
        status: None,
        message: format!("JSON inválido: {e}"),
        streamed_any: false,
    })?;

    let full_text = extract_gemini_text_parts(&val);
    if full_text.trim().is_empty() {
        return Err(ApiCallError {
            status: None,
            message: "Respuesta REST vacía del modelo".into(),
            streamed_any: false,
        });
    }

    on_event(AiStreamEvent::Chunk(full_text));
    Ok(())
}

fn stream_openai(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    on_event: &dyn Fn(AiStreamEvent),
) -> Result<(), ApiCallError> {
    let user_content = if let Some((mime, b64)) = image {
        serde_json::json!([
            { "type": "text", "text": user_prompt },
            { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{b64}") } }
        ])
    } else {
        serde_json::json!(user_prompt)
    };
    let body = serde_json::json!({
        "model": model,
        "stream": true,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    let mut resp = http_agent()
        .post("https://api.openai.com/v1/chat/completions")
        .header("Authorization", &format!("Bearer {api_key}"))
        .send_json(&body)
        .map_err(|e| ApiCallError {
            status: None,
            message: format!("{e}"),
            streamed_any: false,
        })?;

    let status = resp.status().as_u16();
    if status >= 400 {
        let raw = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(ApiCallError {
            status: Some(status),
            message: parse_api_error_body(status, &raw),
            streamed_any: false,
        });
    }

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut streamed_any = false;
    for line in reader.lines().map_while(Result::ok) {
        if let Some(data) = line.strip_prefix("data: ") {
            if data.trim() == "[DONE]" {
                break;
            }
            if let Ok(val) = serde_json::from_str::<Value>(data)
                && let Some(text) = val["choices"][0]["delta"]["content"].as_str()
                && !text.is_empty()
            {
                streamed_any = true;
                on_event(AiStreamEvent::Chunk(text.to_string()));
            }
        }
    }

    if !streamed_any {
        return Err(ApiCallError {
            status: None,
            message: "Respuesta vacía de OpenAI".into(),
            streamed_any: false,
        });
    }
    Ok(())
}

fn stream_claude(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
    on_event: &dyn Fn(AiStreamEvent),
) -> Result<(), ApiCallError> {
    let user_content = if let Some((mime, b64)) = image {
        serde_json::json!([
            {
                "type": "image",
                "source": { "type": "base64", "media_type": mime, "data": b64 }
            },
            { "type": "text", "text": user_prompt }
        ])
    } else {
        serde_json::json!(user_prompt)
    };
    let body = serde_json::json!({
        "model": model,
        "max_tokens": 8192,
        "stream": true,
        "system": system_prompt,
        "messages": [
            { "role": "user", "content": user_content }
        ]
    });

    let mut resp = http_agent()
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .send_json(&body)
        .map_err(|e| ApiCallError {
            status: None,
            message: format!("{e}"),
            streamed_any: false,
        })?;

    let status = resp.status().as_u16();
    if status >= 400 {
        let raw = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(ApiCallError {
            status: Some(status),
            message: parse_api_error_body(status, &raw),
            streamed_any: false,
        });
    }

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut streamed_any = false;
    for line in reader.lines().map_while(Result::ok) {
        if let Some(data) = line.strip_prefix("data: ")
            && let Ok(val) = serde_json::from_str::<Value>(data)
            && val["type"].as_str() == Some("content_block_delta")
            && let Some(text) = val["delta"]["text"].as_str()
            && !text.is_empty()
        {
            streamed_any = true;
            on_event(AiStreamEvent::Chunk(text.to_string()));
        }
    }

    if !streamed_any {
        return Err(ApiCallError {
            status: None,
            message: "Respuesta vacía de Claude".into(),
            streamed_any: false,
        });
    }
    Ok(())
}
