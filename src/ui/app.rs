use crate::ai::{self, AiStreamEvent};
use crate::icons::AppIcon;
use crate::installer::{self, InstallerEvent, QueueControl, ScanEvent};
use crate::models::{
    ActiveTab, AppConfig, InstallerItem, InstallerStatus, OptimizationAction, RamCleanResult,
    SavedScript, ScriptLanguage, SystemSnapshot, SystemTelemetry,
};
use crate::optimizer;
use crate::scripts::{self, ScriptRunEvent};
use crate::ui::advanced_optimizer_view::render_advanced_optimizer_view;
use crate::ui::charts::minimalist_area_chart;
use crate::ui::desktop_widget::{
    DesktopWidgetView, WidgetBridge, WidgetCommand, compute_widget_size,
};
use crate::ui::installer_view::render_installer_view;
use crate::ui::optimizer_view::render_metrics_and_ram_view;
use crate::ui::scripts_view::render_script_generator_view;
use crate::ui::settings_view::render_settings_view;
use crate::ui::widgets_view::render_widgets_view;
use crate::ui::{
    Palette, apply_futuristic_theme, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary,
    palette,
};
use crate::win32;
use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::InputState;
use gpui_component::notification::Notification;
use gpui_component::{Icon, IconName, Root, Sizable, TitleBar, WindowExt};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct AttachedScriptImage {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub gpui_image: std::sync::Arc<gpui::Image>,
}

pub struct WinOptApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub telemetry: Arc<RwLock<SystemTelemetry>>,
    pub last_ram_clean: Option<RamCleanResult>,
    pub is_cleaning_ram: bool,
    pub installers: Vec<InstallerItem>,
    pub visible_installer_limit: usize,
    pub installer_scroll_handle: ScrollHandle,
    pub examples_scroll_handle: ScrollHandle,
    pub script_attached_image: Option<AttachedScriptImage>,
    pub script_image_preview_open: bool,
    pub is_scanning: bool,
    pub scan_rx: Option<Receiver<ScanEvent>>,
    pub scan_prev_selection: HashMap<String, (bool, usize)>,
    pub is_installing: bool,
    pub queue_control: Option<QueueControl>,
    pub installer_rx: Option<Receiver<InstallerEvent>>,
    pub installer_logs: Vec<String>,
    pub search_input: Entity<InputState>,
    pub editing_args_id: Option<String>,
    pub args_input: Entity<InputState>,
    pub opt_actions: Vec<OptimizationAction>,
    pub snapshots: Vec<SystemSnapshot>,
    pub opt_logs: Vec<String>,
    pub is_analyzing_opt: bool,
    pub is_applying_opt: bool,
    pub widget_window: Option<WindowHandle<DesktopWidgetView>>,
    pub widget_bridge: Arc<RwLock<WidgetBridge>>,
    pub script_language: ScriptLanguage,
    pub script_prompt_input: Entity<InputState>,
    pub script_search_input: Entity<InputState>,
    pub script_code_input: Entity<InputState>,
    pub is_generating_script: bool,
    pub ai_stream_rx: Option<Receiver<AiStreamEvent>>,
    pub ai_stream_buffer: String,
    pub ai_status_message: Option<String>,
    pub is_running_script: bool,
    pub script_run_rx: Option<Receiver<ScriptRunEvent>>,
    pub script_cancel_flag: Option<Arc<AtomicBool>>,
    pub script_output_logs: Vec<String>,
    pub ai_key_inputs: Vec<Entity<InputState>>,
    pub ai_extra_key_inputs: Vec<Entity<InputState>>,
    pub fetching_models_idx: Option<usize>,
    focus_requested: Arc<AtomicBool>,
}

impl WinOptApp {
    pub fn new(
        config: AppConfig,
        telemetry: Arc<RwLock<SystemTelemetry>>,
        focus_requested: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        apply_futuristic_theme(cx, config.dark_mode);

        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar instalador..."));
        let args_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Comodín silencioso (ej. /S)"));
        let ai_extra_key_inputs: Vec<Entity<InputState>> = config
            .ai
            .providers
            .iter()
            .map(|_| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(true)
                        .placeholder("Agregar otra API Key de respaldo...")
                })
            })
            .collect();

        let script_prompt_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Describe el script que necesitas (ej. Limpiar caché DNS y reiniciar adaptador Wi-Fi)...")
        });
        let script_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Buscar script...")
        });

        let script_code_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder("# El script generado o de ejemplo aparecerá aquí en tiempo real...")
        });
        let ai_key_inputs: Vec<Entity<InputState>> = config
            .ai
            .providers
            .iter()
            .map(|p| {
                let initial = p.api_key.clone();
                cx.new(|cx| {
                    let mut st = InputState::new(window, cx)
                        .masked(true)
                        .placeholder("Pega tu API Key aquí...");
                    if !initial.is_empty() {
                        st.set_value(initial, window, cx);
                    }
                    st
                })
            })
            .collect();
        let main_win_handle = window.window_handle();

        let bridge = Arc::new(RwLock::new(WidgetBridge {
            config: config.widget.clone(),
            dark_mode: config.dark_mode,
            last_ram_clean: None,
            is_cleaning: false,
            pending_command: None,
        }));

        let snapshots = optimizer::load_snapshots();

        cx.subscribe_in(
            &script_prompt_input,
            window,
            |this, state, ev: &gpui_component::input::InputEvent, window, cx| {
                if matches!(ev, gpui_component::input::InputEvent::Change) {
                    let raw = state.read(cx).value().trim().trim_matches('"').to_string();
                    let p = std::path::Path::new(&raw);
                    if !raw.is_empty()
                        && p.is_file()
                        && matches!(
                            p.extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.to_lowercase())
                                .as_deref(),
                            Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
                        )
                    {
                        this.attach_script_image_from_path(p, window, cx);
                        state.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                }
            },
        )
        .detach();

        let mut app = Self {
            config: config.clone(),
            active_tab: ActiveTab::Installer,
            telemetry,
            last_ram_clean: None,
            is_cleaning_ram: false,
            installers: Vec::new(),
            visible_installer_limit: 20,
            installer_scroll_handle: ScrollHandle::new(),
            examples_scroll_handle: ScrollHandle::new(),
            script_attached_image: None,
            script_image_preview_open: false,
            is_scanning: false,
            scan_rx: None,
            scan_prev_selection: HashMap::new(),
            is_installing: false,
            queue_control: None,
            installer_rx: None,
            installer_logs: Vec::new(),
            search_input,
            editing_args_id: None,
            args_input,
            opt_actions: Vec::new(),
            snapshots,
            opt_logs: Vec::new(),
            is_analyzing_opt: false,
            is_applying_opt: false,
            widget_window: None,
            widget_bridge: bridge,
            script_language: ScriptLanguage::PowerShell,
            script_prompt_input,
            script_search_input,
            script_code_input,
            is_generating_script: false,
            ai_stream_rx: None,
            ai_stream_buffer: String::new(),
            ai_status_message: None,
            is_running_script: false,
            script_run_rx: None,
            script_cancel_flag: None,
            script_output_logs: Vec::new(),
            ai_key_inputs,
            ai_extra_key_inputs,
            fetching_models_idx: None,
            focus_requested,
        };

        if !config.installer.folders.is_empty() {
            app.rescan_installers(cx);
        }
        if config.widget.enabled {
            app.open_widget_window(cx);
        }

        // Periodic UI sync loop (streaming scan batches, HUD metrics, installer events, widget IPC)
        cx.spawn(async move |this, cx| {
            let mut last_hud_tick = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;

                let ok = this.update(cx, |this, cx| {
                    let mut should_notify = false;

                    if this.focus_requested.swap(false, Ordering::SeqCst) {
                        win32::focus_window_by_title("WinInstallOptimizer");
                    }

                    // Drain streaming installer scan batches (N by N) without blocking UI
                    let mut scan_batches = Vec::new();
                    let mut scan_done = false;
                    if let Some(ref rx) = this.scan_rx {
                        // Cap per-tick batches so UI stays ultra-responsive
                        for _ in 0..4 {
                            match rx.try_recv() {
                                Ok(ScanEvent::Batch(chunk)) => scan_batches.push(chunk),
                                Ok(ScanEvent::Finished) => {
                                    scan_done = true;
                                    break;
                                }
                                Err(_) => break,
                            }
                        }
                    }
                    if !scan_batches.is_empty() {
                        should_notify = true;
                        for mut chunk in scan_batches {
                            for item in &mut chunk {
                                if let Some(&(sel, ord)) = this.scan_prev_selection.get(&item.id) {
                                    item.selected = sel;
                                    item.order = ord;
                                }
                            }
                            this.installers.extend(chunk);
                        }
                        this.installers.sort_by_key(|i| i.order);
                    }
                    if scan_done {
                        this.is_scanning = false;
                        this.scan_rx = None;
                        this.scan_prev_selection.clear();
                        for (idx, it) in this.installers.iter_mut().enumerate() {
                            it.order = idx;
                        }
                        should_notify = true;
                    }

                    // Handle commands sent from floating desktop widget
                    let cmd = this.widget_bridge.write().pending_command.take();
                    if let Some(cmd) = cmd {
                        match cmd {
                            WidgetCommand::OpenMainApp => {
                                win32::focus_window_by_title("WinInstallOptimizer");
                            }
                            WidgetCommand::OpenAdvancedOptimizer => {
                                this.active_tab = ActiveTab::AdvancedOptimizer;
                                win32::focus_window_by_title("WinInstallOptimizer");
                                should_notify = true;
                            }
                            WidgetCommand::CloseWidget => {
                                this.config.widget.enabled = false;
                                this.config.save();
                                this.widget_window = None;
                                should_notify = true;
                            }
                            WidgetCommand::ToggleAlwaysOnTop(val) => {
                                this.config.widget.always_on_top = val;
                                this.config.save();
                                should_notify = true;
                            }
                        }
                    }

                    // Sync RAM result if widget performed a cleanup
                    let bridge_clean = this.widget_bridge.read().last_ram_clean.clone();
                    if let Some(res) = bridge_clean {
                        let changed = this
                            .last_ram_clean
                            .as_ref()
                            .map(|prev| prev.timestamp != res.timestamp)
                            .unwrap_or(true);
                        if changed {
                            this.last_ram_clean = Some(res);
                            should_notify = true;
                        }
                    }

                    // Drain installer execution events
                    let mut drained = Vec::new();
                    if let Some(ref rx) = this.installer_rx {
                        while let Ok(ev) = rx.try_recv() {
                            drained.push(ev);
                        }
                    }
                    if !drained.is_empty() {
                        should_notify = true;
                        for ev in drained {
                            match ev {
                                InstallerEvent::StatusChanged {
                                    id,
                                    status,
                                    duration_secs,
                                } => {
                                    if let Some(item) =
                                        this.installers.iter_mut().find(|i| i.id == id)
                                    {
                                        item.status = status;
                                        item.duration_secs = duration_secs;
                                    }
                                }
                                InstallerEvent::Log(line) => {
                                    this.installer_logs.push(line);
                                    if this.installer_logs.len() > 100 {
                                        this.installer_logs.remove(0);
                                    }
                                }
                                InstallerEvent::QueueFinished => {
                                    this.is_installing = false;
                                    this.queue_control = None;
                                    this.installer_rx = None;
                                }
                            }
                        }
                    }

                    // Always keep the futuristic HUD metrics strip live across all tabs (~900ms)
                    if last_hud_tick.elapsed() >= Duration::from_millis(900) {
                        last_hud_tick = Instant::now();
                        should_notify = true;
                    }

                    // Auto-expand installer list when scrolling near bottom (or dragging scrollbar)
                    if this.active_tab == ActiveTab::Installer && this.check_scroll_load_more() {
                        should_notify = true;
                    }

                    // Drain AI script generation stream (real-time visualization)
                    let mut ai_events = Vec::new();
                    if let Some(ref rx) = this.ai_stream_rx {
                        while let Ok(ev) = rx.try_recv() {
                            ai_events.push(ev);
                        }
                    }
                    let mut stream_text_updated = false;
                    if !ai_events.is_empty() {
                        should_notify = true;
                        for ev in ai_events {
                            match ev {
                                AiStreamEvent::Reset => {
                                    this.ai_stream_buffer.clear();
                                    stream_text_updated = true;
                                }
                                AiStreamEvent::Status(msg) => {
                                    this.ai_status_message = Some(msg);
                                }
                                AiStreamEvent::Chunk(chunk) => {
                                    this.ai_stream_buffer.push_str(&chunk);
                                    stream_text_updated = true;
                                }
                                AiStreamEvent::Done { provider, model } => {
                                    this.is_generating_script = false;
                                    this.ai_stream_rx = None;
                                    let code = ai::strip_markdown_code_fences(&this.ai_stream_buffer);
                                    this.ai_stream_buffer = code.clone();
                                    stream_text_updated = true;
                                    if !code.is_empty() {
                                        let prompt = this
                                            .script_prompt_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        let title = if prompt.is_empty() {
                                            "Script generado con IA".to_string()
                                        } else {
                                            let mut t: String = prompt.chars().take(42).collect();
                                            if prompt.chars().count() > 42 {
                                                t.push('…');
                                            }
                                            t
                                        };
                                        let id = format!(
                                            "{}",
                                            std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .unwrap_or_default()
                                                .as_millis()
                                        );
                                        this.config.saved_scripts.insert(
                                            0,
                                            SavedScript {
                                                id,
                                                title,
                                                prompt,
                                                language: this.script_language,
                                                code,
                                                provider: provider.clone(),
                                                model: model.clone(),
                                            },
                                        );
                                        this.config.save();
                                    }
                                    this.ai_status_message = Some(format!(
                                        "Generado con {provider} ({model})"
                                    ));
                                }
                                AiStreamEvent::Error(err) => {
                                    this.is_generating_script = false;
                                    this.ai_stream_rx = None;
                                    this.ai_status_message = Some(err);
                                }
                            }
                        }
                    }

                    // Drain live script execution output
                    let mut run_events = Vec::new();
                    if let Some(ref rx) = this.script_run_rx {
                        while let Ok(ev) = rx.try_recv() {
                            run_events.push(ev);
                        }
                    }
                    if !run_events.is_empty() {
                        should_notify = true;
                        for ev in run_events {
                            match ev {
                                ScriptRunEvent::Output(line) => {
                                    this.script_output_logs.push(line);
                                    if this.script_output_logs.len() > 300 {
                                        this.script_output_logs.remove(0);
                                    }
                                }
                                ScriptRunEvent::Finished(code) => {
                                    this.is_running_script = false;
                                    this.script_run_rx = None;
                                    this.script_cancel_flag = None;
                                    this.script_output_logs.push(format!(
                                        "[Finalizado con código de salida {code}]"
                                    ));
                                }
                                ScriptRunEvent::Error(err) => {
                                    this.is_running_script = false;
                                    this.script_run_rx = None;
                                    this.script_cancel_flag = None;
                                    this.script_output_logs.push(format!("[ERR] {err}"));
                                }
                            }
                        }
                    }

                    let code_snapshot = if stream_text_updated {
                        Some((this.script_code_input.clone(), this.ai_stream_buffer.clone()))
                    } else {
                        None
                    };

                    if should_notify {
                        cx.notify();
                    }
                    code_snapshot
                });

                match ok {
                    Ok(Some((code_entity, text))) => {
                        let _ = main_win_handle.update(cx, |_, window, cx| {
                            code_entity.update(cx, |state, cx| {
                                state.set_value(text, window, cx);
                            });
                        });
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        })
        .detach();

        app
    }

    pub fn toggle_theme(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.config.dark_mode = !self.config.dark_mode;
        self.config.save();
        apply_futuristic_theme(cx, self.config.dark_mode);
        self.widget_bridge.write().dark_mode = self.config.dark_mode;
        if let Some(ref handle) = self.widget_window {
            let _ = handle.update(cx, |_, _, cx| cx.notify());
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.config.sidebar_collapsed = !self.config.sidebar_collapsed;
        self.config.save();
        cx.notify();
    }

    pub fn check_scroll_load_more(&mut self) -> bool {
        if self.visible_installer_limit >= self.installers.len() {
            return false;
        }
        let max_h = f32::from(self.installer_scroll_handle.max_offset().height);
        let cur_y = -f32::from(self.installer_scroll_handle.offset().y);
        if max_h <= 12.0 || cur_y >= (max_h - 220.0) {
            self.visible_installer_limit =
                (self.visible_installer_limit + 20).min(self.installers.len());
            return true;
        }
        false
    }

    pub fn load_example_script(
        &mut self,
        code: String,
        lang: ScriptLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.script_language = lang;
        self.script_code_input.update(cx, |state, cx| {
            state.set_value(code, window, cx);
        });
        cx.notify();
    }

    pub fn delete_saved_script(&mut self, id: &str, cx: &mut Context<Self>) {
        self.config.saved_scripts.retain(|s| s.id != id);
        self.config.save();
        cx.notify();
    }

    pub fn attach_script_image_from_path(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let (mime, img_fmt) = match ext.as_str() {
            "png" => ("image/png", gpui::ImageFormat::Png),
            "jpg" | "jpeg" => ("image/jpeg", gpui::ImageFormat::Jpeg),
            "webp" => ("image/webp", gpui::ImageFormat::Webp),
            "bmp" => ("image/bmp", gpui::ImageFormat::Bmp),
            _ => {
                window.push_notification(
                    Notification::warning("Formato no soportado. Usa PNG, JPG o WEBP."),
                    cx,
                );
                return;
            }
        };
        if let Ok(bytes) = std::fs::read(path) {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("imagen")
                .to_string();
            let gpui_image = std::sync::Arc::new(gpui::Image::from_bytes(img_fmt, bytes.clone()));
            self.script_attached_image = Some(AttachedScriptImage {
                name,
                mime: mime.to_string(),
                bytes,
                gpui_image,
            });
            cx.notify();
        }
    }

    pub fn attach_script_image_from_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Seleccionar imagen".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.attach_script_image_from_path(&path, window, cx);
                });
            }
        })
        .detach();
    }

    pub fn paste_script_image_from_clipboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(item) = cx.read_from_clipboard() {
            for entry in item.into_entries() {
                match entry {
                    gpui::ClipboardEntry::Image(img) => {
                        let mime = match img.format {
                            gpui::ImageFormat::Png => "image/png",
                            gpui::ImageFormat::Jpeg => "image/jpeg",
                            gpui::ImageFormat::Webp => "image/webp",
                            gpui::ImageFormat::Bmp => "image/bmp",
                            _ => "image/png",
                        };
                        let bytes = img.bytes.to_vec();
                        let gpui_image =
                            std::sync::Arc::new(gpui::Image::from_bytes(img.format, bytes.clone()));
                        self.script_attached_image = Some(AttachedScriptImage {
                            name: "Captura portapapeles".to_string(),
                            mime: mime.to_string(),
                            bytes,
                            gpui_image,
                        });
                        window.push_notification(
                            Notification::success("Imagen pegada desde el portapapeles."),
                            cx,
                        );
                        cx.notify();
                        return true;
                    }
                    gpui::ClipboardEntry::String(s) => {
                        let raw = s.text().trim().trim_matches('"');
                        let p = std::path::Path::new(raw);
                        if p.is_file()
                            && matches!(
                                p.extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.to_lowercase())
                                    .as_deref(),
                                Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
                            )
                        {
                            self.attach_script_image_from_path(p, window, cx);
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn clear_script_image(&mut self, cx: &mut Context<Self>) {
        self.script_attached_image = None;
        self.script_image_preview_open = false;
        cx.notify();
    }

    pub fn start_ai_script_generation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_generating_script {
            return;
        }
        let mut prompt = self.script_prompt_input.read(cx).value().trim().to_string();
        if prompt.is_empty() && self.script_attached_image.is_none() {
            window.push_notification(
                Notification::warning("Describe qué script deseas generar o adjunta una imagen."),
                cx,
            );
            return;
        }
        if prompt.is_empty() {
            prompt = "Analiza la imagen adjunta y genera el script de Windows adecuado para resolver el problema o tarea mostrado.".to_string();
        }

        let existing_code = self.script_code_input.read(cx).value().trim().to_string();
        if !existing_code.is_empty() && !existing_code.starts_with("# El script generado") {
            prompt = format!(
                "Tienes el siguiente script actual:\n\n{existing_code}\n\nModifícalo o mejóralo según esta petición del usuario (manteniendo la interfaz gráfica moderna en modo oscuro si es PowerShell): {prompt}"
            );
        }

        self.is_generating_script = true;
        self.ai_stream_buffer.clear();
        self.ai_status_message = Some("Conectando con proveedor de IA…".into());
        self.script_code_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });

        let attached = self
            .script_attached_image
            .as_ref()
            .map(|img| (img.mime.clone(), img.bytes.clone()));

        let (tx, rx) = mpsc::channel();
        self.ai_stream_rx = Some(rx);
        ai::generate_script_streaming(
            self.config.ai.clone(),
            prompt,
            self.script_language,
            attached,
            move |ev| {
                let _ = tx.send(ev);
            },
        );
        cx.notify();
    }

    pub fn run_current_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_running_script {
            return;
        }
        let code = self.script_code_input.read(cx).value().to_string();
        if code.trim().is_empty() {
            window.push_notification(
                Notification::warning("El editor de script está vacío."),
                cx,
            );
            return;
        }

        let (tx, rx) = mpsc::channel();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.is_running_script = true;
        self.script_run_rx = Some(rx);
        self.script_cancel_flag = Some(cancel_flag.clone());
        self.script_output_logs.clear();
        self.script_output_logs.push(format!(
            "[Ejecutando {} con permisos de Administrador…]",
            self.script_language.label()
        ));

        scripts::run_script_streaming(code, self.script_language, cancel_flag, move |ev| {
            let _ = tx.send(ev);
        });
        cx.notify();
    }

    pub fn stop_running_script(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.script_cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub fn save_ai_api_key(
        &mut self,
        idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let (Some(prov), Some(input)) = (
            self.config.ai.providers.get_mut(idx),
            self.ai_key_inputs.get(idx),
        ) {
            let label = prov.kind.label();
            prov.api_key = input.read(cx).value().trim().to_string();
            self.config.save();
            if let Some(w) = window {
                w.push_notification(
                    Notification::success(format!("Clave guardada para {label}")),
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn add_extra_ai_api_key(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.ai_extra_key_inputs.get(idx).cloned() else {
            return;
        };
        let val = input.read(cx).value().trim().to_string();
        if val.is_empty() {
            return;
        }
        if let Some(prov) = self.config.ai.providers.get_mut(idx) {
            if prov.api_key.trim() != val && !prov.extra_api_keys.iter().any(|k| k.trim() == val) {
                prov.extra_api_keys.push(val);
                let label = prov.kind.label().to_string();
                self.config.save();
                input.update(cx, |s, cx| s.set_value("", window, cx));
                window.push_notification(
                    Notification::success(format!("Clave adicional agregada a {label}")),
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn remove_extra_ai_api_key(
        &mut self,
        provider_idx: usize,
        key_idx: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(prov) = self.config.ai.providers.get_mut(provider_idx) {
            if key_idx < prov.extra_api_keys.len() {
                prov.extra_api_keys.remove(key_idx);
                self.config.save();
            }
        }
        cx.notify();
    }

    pub fn refresh_ai_models(
        &mut self,
        idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.fetching_models_idx.is_some() {
            return;
        }
        self.save_ai_api_key(idx, None, cx);
        let Some(prov) = self.config.ai.providers.get(idx).cloned() else {
            return;
        };
        let keys = prov.all_api_keys();
        if keys.is_empty() {
            if let Some(w) = window {
                w.push_notification(
                    Notification::warning("Ingresa una API Key primero."),
                    cx,
                );
            }
            return;
        }

        self.fetching_models_idx = Some(idx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut last_err = String::new();
                    for k in keys {
                        match ai::fetch_models_for_provider(prov.kind, &k) {
                            Ok(m) => return Ok(m),
                            Err(e) => last_err = e,
                        }
                    }
                    Err(last_err)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.fetching_models_idx = None;
                if let Ok(models) = res
                    && let Some(p) = this.config.ai.providers.get_mut(idx)
                {
                    if !models.contains(&p.selected_model)
                        && let Some(first) = models.first()
                    {
                        p.selected_model = first.clone();
                    }
                    p.available_models = models;
                    this.config.save();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_installer_folders(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;

            if !picked.is_empty() {
                let _ = this.update(cx, |this, cx| {
                    for f in picked {
                        if !this.config.installer.folders.contains(&f) {
                            this.config.installer.folders.push(f);
                        }
                    }
                    this.config.save();
                    this.rescan_installers(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_installer_folder(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.config.installer.folders.len() {
            self.config.installer.folders.remove(idx);
            self.config.save();
            self.rescan_installers(cx);
            cx.notify();
        }
    }

    pub fn rescan_installers(&mut self, cx: &mut Context<Self>) {
        if self.is_scanning {
            return;
        }
        self.scan_prev_selection = self
            .installers
            .iter()
            .map(|i| (i.id.clone(), (i.selected, i.order)))
            .collect();
        self.installers.clear();
        self.visible_installer_limit = 20;
        self.is_scanning = true;

        let settings = self.config.installer.clone();
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        installer::scan_folders_streaming(settings, 8, move |ev| {
            let _ = tx.send(ev);
        });
        cx.notify();
    }

    pub fn move_installer(&mut self, idx: usize, delta: isize, cx: &mut Context<Self>) {
        let target = idx as isize + delta;
        if target < 0 || target >= self.installers.len() as isize {
            return;
        }
        self.installers.swap(idx, target as usize);
        for (i, it) in self.installers.iter_mut().enumerate() {
            it.order = i;
        }
        cx.notify();
    }

    pub fn toggle_edit_installer_args(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.installers.get(idx) else {
            return;
        };
        if self.editing_args_id.as_deref() == Some(&item.id) {
            self.editing_args_id = None;
        } else {
            let args = item.silent_args.clone();
            self.editing_args_id = Some(item.id.clone());
            self.args_input.update(cx, |state, cx| {
                state.set_value(args, window, cx);
            });
        }
        cx.notify();
    }

    pub fn apply_silent_preset(
        &mut self,
        idx: usize,
        preset: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let val = preset.to_string();
        self.args_input.update(cx, |state, cx| {
            state.set_value(val.clone(), window, cx);
        });
        if let Some(item) = self.installers.get_mut(idx) {
            item.silent_args = val.clone();
            self.config
                .installer
                .custom_args_by_id
                .insert(item.id.clone(), val);
            self.config.save();
        }
        cx.notify();
    }

    pub fn save_edited_installer_args(&mut self, idx: usize, cx: &mut Context<Self>) {
        let val = self.args_input.read(cx).value().to_string();
        if let Some(item) = self.installers.get_mut(idx) {
            item.silent_args = val.clone();
            self.config
                .installer
                .custom_args_by_id
                .insert(item.id.clone(), val);
            self.config.save();
        }
        self.editing_args_id = None;
        cx.notify();
    }

    pub fn start_installation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_installing {
            return;
        }
        let mut queue = Vec::new();
        for item in &mut self.installers {
            if item.selected {
                item.status = InstallerStatus::Queued;
                item.duration_secs = None;
                queue.push(item.clone());
            }
        }
        if queue.is_empty() {
            window.push_notification(
                Notification::warning("Selecciona al menos una aplicación para instalar."),
                cx,
            );
            return;
        }

        let (tx, rx) = mpsc::channel();
        let control = QueueControl::new();
        self.is_installing = true;
        self.queue_control = Some(control.clone());
        self.installer_rx = Some(rx);
        self.installer_logs.clear();

        installer::run_install_queue(
            queue,
            self.config.installer.clone(),
            control,
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );
        cx.notify();
    }

    pub fn cancel_installation(&mut self, cx: &mut Context<Self>) {
        if let Some(ctrl) = &self.queue_control {
            ctrl.cancel_flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub fn run_ram_optimization(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.is_cleaning_ram {
            return;
        }
        self.is_cleaning_ram = true;
        self.widget_bridge.write().is_cleaning = true;
        cx.notify();

        if let Some(w) = window {
            w.push_notification(Notification::info("Optimizando memoria RAM..."), cx);
        }

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { optimizer::optimize_ram_now() })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_cleaning_ram = false;
                this.last_ram_clean = Some(result.clone());
                let mut g = this.widget_bridge.write();
                g.is_cleaning = false;
                g.last_ram_clean = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn analyze_optimizations(&mut self, cx: &mut Context<Self>) {
        if self.is_analyzing_opt {
            return;
        }
        self.is_analyzing_opt = true;
        let answers = self.config.questionnaire.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let plan = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.opt_actions = plan;
                this.is_analyzing_opt = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_selected_optimizations(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.is_applying_opt || self.opt_actions.is_empty() {
            return;
        }
        self.is_applying_opt = true;
        let actions = self.opt_actions.clone();
        cx.notify();

        if let Some(w) = window {
            w.push_notification(
                Notification::info("Guardando respaldo inicial y aplicando optimizaciones..."),
                cx,
            );
        }

        cx.spawn(async move |this, cx| {
            let (_snap, logs) = cx
                .background_executor()
                .spawn(async move { optimizer::apply_optimizations_with_snapshot(&actions) })
                .await;
            let snapshots = optimizer::load_snapshots();
            let answers = this
                .read_with(cx, |app, _| app.config.questionnaire.clone())
                .unwrap_or_default();
            let refreshed = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.snapshots = snapshots;
                this.opt_logs = logs;
                this.opt_actions = refreshed;
                this.is_applying_opt = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn revert_to_original_baseline(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(orig) = self
            .snapshots
            .iter()
            .find(|s| s.is_original_baseline)
            .cloned()
        {
            self.restore_specific_snapshot(orig, window, cx);
        }
    }

    pub fn restore_specific_snapshot(
        &mut self,
        snap: SystemSnapshot,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(w) = window {
            w.push_notification(
                Notification::info("Restaurando configuraciones desde respaldo..."),
                cx,
            );
        }

        cx.spawn(async move |this, cx| {
            let logs = cx
                .background_executor()
                .spawn(async move { optimizer::restore_snapshot(&snap) })
                .await;
            let answers = this
                .read_with(cx, |app, _| app.config.questionnaire.clone())
                .unwrap_or_default();
            let refreshed = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.opt_logs = logs;
                this.opt_actions = refreshed;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_widget_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.widget.enabled = enabled;
        self.config.save();
        self.widget_bridge.write().config = self.config.widget.clone();

        if enabled {
            self.open_widget_window(cx);
        } else if let Some(handle) = self.widget_window.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
        cx.notify();
    }

    pub fn sync_widget_bridge_and_window(&mut self, cx: &mut Context<Self>) {
        self.config.save();
        {
            let mut g = self.widget_bridge.write();
            g.config = self.config.widget.clone();
            g.dark_mode = self.config.dark_mode;
        }
        if let Some(ref handle) = self.widget_window {
            let _ = handle.update(cx, |_, _, cx| {
                cx.notify();
            });
        }
        if self.config.widget.enabled {
            win32::configure_widget_window(
                "WinInstallOptimizer Widget",
                self.config.widget.always_on_top,
                true,
            );
        }
    }

    fn open_widget_window(&mut self, cx: &mut Context<Self>) {
        if self.widget_window.is_some() {
            return;
        }
        let telemetry = self.telemetry.clone();
        let bridge = self.widget_bridge.clone();
        let topmost = self.config.widget.always_on_top;
        let has_banner = self.widget_bridge.read().last_ram_clean.is_some();
        let (w, h) = compute_widget_size(&self.config.widget, has_banner);

        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // `appears_transparent: true` hides the OS titlebar; `win32::configure_widget_window`
            // subclasses WM_NCCALCSIZE to eliminate Windows 11's 1-2px top non-client line.
            titlebar: Some(TitlebarOptions {
                title: Some("WinInstallOptimizer Widget".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        if let Ok(handle) = cx.open_window(opts, move |_, cx| {
            cx.new(|cx| DesktopWidgetView::new(telemetry, bridge, cx))
        }) {
            self.widget_window = Some(handle);
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                win32::configure_widget_window("WinInstallOptimizer Widget", topmost, true);
            })
            .detach();
        }
    }

    fn render_always_visible_hud(
        &mut self,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let telem = self.telemetry.read().clone();
        let latest = telem.latest;
        let cpu_hist: Vec<f32> = telem.history.iter().map(|p| p.cpu_percent).collect();
        let gpu_hist: Vec<f32> = telem.history.iter().map(|p| p.gpu_percent).collect();
        let ram_hist: Vec<f32> = telem.history.iter().map(|p| p.ram_percent).collect();
        let disk_hist: Vec<f32> = telem.history.iter().map(|p| p.disk_percent).collect();

        div()
            .flex()
            .flex_col()
            .w_full()
            .px_4()
            .py_2p5()
            .gap_2()
            .bg(pal.surface.opacity(0.65))
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .flex_wrap()
                            .child(hud_mini_card(
                                "CPU",
                                format!("{:.0}%", latest.cpu_percent),
                                format!("{} hilos", telem.core_count),
                                AppIcon::Cpu,
                                pal.accent_cpu,
                                cpu_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "GPU",
                                format!("{:.0}%", latest.gpu_percent),
                                if latest.vram_total_gb > 0.1 {
                                    format!(
                                        "{:.1}/{:.0}G",
                                        latest.vram_used_gb, latest.vram_total_gb
                                    )
                                } else {
                                    "3D".into()
                                },
                                AppIcon::Gpu,
                                pal.accent_gpu,
                                gpu_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "RAM",
                                format!("{:.0}%", latest.ram_percent),
                                format!("{:.1}/{:.0}G", latest.ram_used_gb, latest.ram_total_gb),
                                AppIcon::Memory,
                                pal.accent_ram,
                                ram_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "DISCO",
                                format!("{:.0}%", latest.disk_percent),
                                format!(
                                    "{:.0}/{:.0}M",
                                    latest.disk_read_mb_s, latest.disk_write_mb_s
                                ),
                                AppIcon::HardDrive,
                                pal.accent_disk,
                                disk_hist,
                                pal,
                            )),
                    )
                    .child(
                        Button::new("hud-quick-ram")
                            .custom(cyber_btn_emerald(pal, cx))
                            .small()
                            .icon(Icon::new(AppIcon::Zap).size(px(14.0)))
                            .label(if self.is_cleaning_ram {
                                "Optimizando..."
                            } else {
                                "Optimizar RAM"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_ram_optimization(Some(window), cx);
                            })),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn hud_mini_card(
    title: &str,
    pct: String,
    sub: String,
    icon: AppIcon,
    accent: gpui::Hsla,
    hist: Vec<f32>,
    pal: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_1()
        .min_w(px(140.0))
        .h(px(46.0))
        .px_2p5()
        .py_1()
        .gap_2()
        .rounded(px(10.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(accent.opacity(0.32))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w(px(62.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(pal.text_muted)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(accent)
                                .child(pct),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .truncate()
                                .child(sub),
                        ),
                ),
        )
        .child(
            div().flex_1().min_w(px(52.0)).h(px(30.0)).child(
                minimalist_area_chart(hist, accent, pal.border.opacity(0.25), px(30.0), false, 1.6),
            ),
        )
}

impl Render for WinOptApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = palette(self.config.dark_mode);
        let collapsed = self.config.sidebar_collapsed;
        let viewport_w = f32::from(window.viewport_size().width);
        let effective_collapsed = collapsed || (viewport_w > 100.0 && viewport_w < 860.0);

        let telem_full = self.telemetry.read().clone();
        let short_cpu = shorten_hw_name(&telem_full.cpu_name, 24);
        let short_gpu = shorten_hw_name(&telem_full.gpu_name, 24);

        let dialog_layer = Root::render_dialog_layer(window, cx);
        let notification_layer = Root::render_notification_layer(window, cx);

        let sidebar_w = if effective_collapsed {
            px(64.0)
        } else {
            px(248.0)
        };

        let glass_tb = cyber_btn_glass(pal, cx);
        let active_widget_tb = if self.config.widget.enabled {
            cyber_btn_primary(pal, cx)
        } else {
            glass_tb
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.text)
            // Custom TitleBar with Sidebar Toggle & Futuristic Pills
            .child(
                TitleBar::new().child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .pr_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("tb-sidebar-toggle")
                                        .custom(glass_tb)
                                        .xsmall()
                                        .icon(if self.config.sidebar_collapsed {
                                            IconName::PanelLeftOpen
                                        } else {
                                            IconName::PanelLeftClose
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sidebar(cx);
                                        })),
                                )
                                .child(
                                    Icon::new(AppIcon::ShieldCheck)
                                        .size(px(16.0))
                                        .text_color(pal.accent_ram),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("WinInstallOptimizer"),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(px(5.0))
                                        .bg(pal.accent_ram.opacity(0.16))
                                        .border_1()
                                        .border_color(pal.accent_ram.opacity(0.35))
                                        .text_xs()
                                        .text_color(pal.accent_ram)
                                        .child("ADMIN"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("tb-widget")
                                        .custom(active_widget_tb)
                                        .xsmall()
                                        .icon(Icon::new(AppIcon::Layers).size(px(13.0)))
                                        .label(if self.config.widget.enabled {
                                            "Widget ON"
                                        } else {
                                            "Widget"
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let next = !this.config.widget.enabled;
                                            this.set_widget_enabled(next, cx);
                                        })),
                                )
                                .child(
                                    Button::new("tb-theme")
                                        .custom(glass_tb)
                                        .xsmall()
                                        .icon(if self.config.dark_mode {
                                            IconName::Sun
                                        } else {
                                            IconName::Moon
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_theme(window, cx);
                                        })),
                                ),
                        ),
                ),
            )
            // Futuristic Neon Top Hairline
            .child(
                div().w_full().h(px(2.0)).bg(linear_gradient(
                    90.0,
                    linear_color_stop(pal.accent_cpu, 0.0),
                    linear_color_stop(pal.accent_gpu, 1.0),
                )),
            )
            // Main Body: Redesigned Futuristic Sidebar + Content
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    // Redesigned Sidebar
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .w(sidebar_w)
                            .h_full()
                            .p_2p5()
                            .gap_3()
                            .bg(pal.surface)
                            .border_r_1()
                            .border_color(pal.border)
                            // Top: Navigation Cards
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .when(!effective_collapsed, |d| {
                                        d.child(
                                            div()
                                                .px_2()
                                                .pb_1()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.text_muted)
                                                .child("MÓDULOS"),
                                        )
                                    })
                                    .child(nav_card(
                                        "nav-inst",
                                        "Instalador",
                                        "Cola y comodines",
                                        AppIcon::Package,
                                        pal.accent_cpu,
                                        self.active_tab == ActiveTab::Installer,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Installer;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-ram",
                                        "RAM y Métricas",
                                        "Telemetría y limpieza",
                                        AppIcon::Activity,
                                        pal.accent_ram,
                                        self.active_tab == ActiveTab::MetricsAndRam,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::MetricsAndRam;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-adv",
                                        "Optimizador",
                                        "Servicios y reversión",
                                        AppIcon::Sliders,
                                        pal.accent_gpu,
                                        self.active_tab == ActiveTab::AdvancedOptimizer,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::AdvancedOptimizer;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-scripts",
                                        "Scripts IA",
                                        "Generador y ejecutor",
                                        AppIcon::Wrench,
                                        pal.accent_cpu,
                                        self.active_tab == ActiveTab::ScriptGenerator,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::ScriptGenerator;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-widgets",
                                        "Widgets HUD",
                                        "Monitor flotante",
                                        AppIcon::Layers,
                                        pal.accent_disk,
                                        self.active_tab == ActiveTab::Widgets,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Widgets;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-settings",
                                        "Ajustes",
                                        "API Keys y modelos IA",
                                        AppIcon::Sliders,
                                        pal.accent_gpu,
                                        self.active_tab == ActiveTab::Settings,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Settings;
                                            cx.notify();
                                        }),
                                    )),
                            )
                            // Bottom: Hardware Profile + System Status + Collapse Button
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .when(!effective_collapsed, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1p5()
                                                .p_2p5()
                                                .rounded(px(10.0))
                                                .bg(pal.surface_elevated)
                                                .border_1()
                                                .border_color(pal.border)
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(pal.text_muted)
                                                        .child("SISTEMA ACTIVO"),
                                                )
                                                .child(sidebar_info_row(
                                                    AppIcon::Cpu,
                                                    pal.accent_cpu,
                                                    short_cpu,
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::Gpu,
                                                    pal.accent_gpu,
                                                    short_gpu,
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::Memory,
                                                    pal.accent_ram,
                                                    format!(
                                                        "{:.1} GB RAM · {} núcleos",
                                                        telem_full.ram_total_gb,
                                                        telem_full.core_count
                                                    ),
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::ShieldCheck,
                                                    pal.success,
                                                    if self
                                                        .snapshots
                                                        .iter()
                                                        .any(|s| s.is_original_baseline)
                                                    {
                                                        "Respaldo original listo".into()
                                                    } else {
                                                        "Sin cambios aplicados".into()
                                                    },
                                                    pal,
                                                )),
                                        )
                                    })
                                    .child(
                                        Button::new("side-collapse-btn")
                                            .custom(glass_tb)
                                            .small()
                                            .w_full()
                                            .icon(if self.config.sidebar_collapsed {
                                                IconName::PanelLeftOpen
                                            } else {
                                                IconName::PanelLeftClose
                                            })
                                            .when(!effective_collapsed, |b| b.label("Contraer barra"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_sidebar(cx);
                                            })),
                                    ),
                            ),
                    )
                    // Right Content Column: Always-Visible Futuristic HUD Strip + Active Tab View
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(self.render_always_visible_hud(pal, cx))
                            .child(div().flex().flex_1().min_w_0().min_h_0().child(
                                match self.active_tab {
                                    ActiveTab::Installer => {
                                        render_installer_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::MetricsAndRam => {
                                        render_metrics_and_ram_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::AdvancedOptimizer => {
                                        render_advanced_optimizer_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::ScriptGenerator => {
                                        render_script_generator_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::Widgets => {
                                        render_widgets_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::Settings => {
                                        render_settings_view(self, window, cx).into_any_element()
                                    }
                                },
                            )),
                    ),
            )
            .children(dialog_layer)
            .children(notification_layer)
    }
}

fn shorten_hw_name(s: &str, max_chars: usize) -> String {
    let cleaned = s
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("CPU ", "")
        .replace("  ", " ")
        .trim()
        .to_string();
    if cleaned.chars().count() <= max_chars {
        cleaned
    } else {
        let truncated: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

fn sidebar_info_row(
    icon: AppIcon,
    accent: gpui::Hsla,
    label: String,
    pal: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .min_w_0()
        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
        .child(
            div()
                .text_xs()
                .text_color(pal.text_muted)
                .truncate()
                .child(label),
        )
}

#[allow(clippy::too_many_arguments)]
fn nav_card(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon: AppIcon,
    accent: gpui::Hsla,
    active: bool,
    collapsed: bool,
    pal: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2p5()
        .w_full()
        .px_2p5()
        .py_2()
        .rounded(px(10.0))
        .cursor_pointer()
        .bg(if active {
            accent.opacity(0.14)
        } else {
            gpui::transparent_black()
        })
        .border_1()
        .border_color(if active {
            accent.opacity(0.45)
        } else {
            gpui::transparent_black()
        })
        .hover(|s| {
            s.bg(if active {
                accent.opacity(0.18)
            } else {
                pal.surface_elevated
            })
        })
        .when(collapsed, |d| d.justify_center().px_1())
        .on_click(on_click)
        .when(!collapsed && active, |d| {
            d.child(div().w(px(3.0)).h(px(24.0)).rounded(px(2.0)).bg(accent))
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(7.0))
                .bg(if active {
                    accent.opacity(0.20)
                } else {
                    pal.surface_elevated
                })
                .child(Icon::new(icon).size(px(15.0)).text_color(if active {
                    accent
                } else {
                    pal.text_muted
                })),
        )
        .when(!collapsed, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if active { pal.text } else { pal.text_muted })
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted.opacity(0.8))
                            .truncate()
                            .child(subtitle),
                    ),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn _unused_nav_marker(_v: AnyView) {}
