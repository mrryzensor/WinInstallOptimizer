use crate::icons::AppIcon;
use crate::models::{ActiveTab, ScriptLanguage};
use crate::scripts;
use crate::ui::app::WinOptApp;
use crate::ui::{
    cyber_btn_danger, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, palette,
};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::{Icon, IconName, Sizable};

pub fn render_script_generator_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);
    let danger_btn = cyber_btn_danger(pal, cx);

    let examples = scripts::example_scripts();
    let has_any_key = app
        .config
        .ai
        .providers
        .iter()
        .any(|p| p.enabled && !p.api_key.trim().is_empty());
    let active_provider_label = app
        .config
        .ai
        .providers
        .iter()
        .find(|p| p.enabled && !p.api_key.trim().is_empty())
        .map(|p| format!("{} ({})", p.kind.label(), p.selected_model))
        .unwrap_or_else(|| "Sin API Key configurada".into());

    div()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .p_5()
        .gap_3()
        // Header
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(240.0))
                        .gap_0p5()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("Generador y Ejecutor de Scripts Windows"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Usa ejemplos preprogramados o genera scripts con IA en tiempo real y ejecútalos directamente como Administrador."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2p5()
                                .py_1()
                                .rounded(px(7.0))
                                .bg(if has_any_key {
                                    pal.accent_cpu.opacity(0.14)
                                } else {
                                    pal.warning.opacity(0.14)
                                })
                                .border_1()
                                .border_color(if has_any_key {
                                    pal.accent_cpu.opacity(0.4)
                                } else {
                                    pal.warning.opacity(0.4)
                                })
                                .text_xs()
                                .text_color(if has_any_key {
                                    pal.accent_cpu
                                } else {
                                    pal.warning
                                })
                                .child(active_provider_label),
                        )
                        .child(
                            Button::new("go-ai-settings")
                                .custom(glass_btn)
                                .small()
                                .icon(IconName::Settings)
                                .label("Ajustes IA")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_tab = ActiveTab::Settings;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // AI Prompt Bar
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2p5()
                .p_3p5()
                .rounded(px(14.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.accent_cpu.opacity(0.32))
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
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(
                                    Icon::new(AppIcon::Sparkles)
                                        .size(px(15.0))
                                        .text_color(pal.accent_cpu),
                                )
                                .child("Generar script con IA (visualización en tiempo real)"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("lang-ps")
                                        .custom(if app.script_language == ScriptLanguage::PowerShell {
                                            primary_btn
                                        } else {
                                            glass_btn
                                        })
                                        .xsmall()
                                        .label("PowerShell (.ps1)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.script_language = ScriptLanguage::PowerShell;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("lang-bat")
                                        .custom(if app.script_language == ScriptLanguage::Batch {
                                            primary_btn
                                        } else {
                                            glass_btn
                                        })
                                        .xsmall()
                                        .label("Batch / CMD (.bat)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.script_language = ScriptLanguage::Batch;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("ai-prompt-bar")
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                            if let Some(first) = paths.paths().first() {
                                this.attach_script_image_from_path(first, window, cx);
                            }
                        }))
                        .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                            if ev.keystroke.modifiers.control
                                && ev.keystroke.key.eq_ignore_ascii_case("v")
                                && this.paste_script_image_from_clipboard(window, cx)
                            {
                                cx.stop_propagation();
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Input::new(&app.script_prompt_input).cleanable(true)),
                                )
                                .child(
                                    Button::new("attach-img-script")
                                        .custom(glass_btn)
                                        .small()
                                        .icon(IconName::Plus)
                                        .label("Imagen")
                                        .tooltip("Adjuntar imagen (o arrastra / Ctrl+V)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.attach_script_image_from_dialog(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("gen-ai-script")
                                        .custom(primary_btn)
                                        .small()
                                .icon(Icon::new(AppIcon::Sparkles).size(px(14.0)))
                                .label(if app.is_generating_script {
                                    "Generando..."
                                } else {
                                    "Generar con IA"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_ai_script_generation(window, cx);
                                })),
                        ),
                        )
                        .when_some(app.script_attached_image.as_ref(), |el, img| {
                            let label = format!("{} ({} KB) · Clic para ampliar", img.name, img.bytes.len() / 1024);
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(8.0))
                                    .bg(pal.accent_cpu.opacity(0.12))
                                    .border_1()
                                    .border_color(pal.accent_cpu.opacity(0.35))
                                    .text_xs()
                                    .text_color(pal.accent_cpu)
                                    .child(
                                        div()
                                            .id("thumb-preview-btn")
                                            .cursor_pointer()
                                            .rounded(px(6.0))
                                            .overflow_hidden()
                                            .border_1()
                                            .border_color(pal.accent_cpu.opacity(0.5))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.script_image_preview_open = true;
                                                cx.notify();
                                            }))
                                            .child(
                                                gpui::img(img.gpui_image.clone())
                                                    .w(px(36.0))
                                                    .h(px(36.0))
                                                    .object_fit(gpui::ObjectFit::Cover),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("thumb-label-btn")
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.script_image_preview_open = true;
                                                cx.notify();
                                            }))
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .id("clear-attached-img")
                                            .cursor_pointer()
                                            .px_1p5()
                                            .text_sm()
                                            .text_color(pal.text_muted)
                                            .hover(|s| s.text_color(pal.danger))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.clear_script_image(cx);
                                            }))
                                            .child("×"),
                                    ),
                            )
                        }),
                )
                .when_some(app.ai_status_message.clone(), |d, msg| {
                    d.child(div().text_xs().text_color(pal.accent_cpu).child(msg))
                }),
        )
        // Main Split: Example Scripts (independent scroll) + Live Script Editor & Console
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_4()
                // Left: Pre-programmed Example Scripts with own scroll
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(285.0))
                        .min_w(px(250.0))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_3()
                        .gap_2()
                        .rounded(px(14.0))
                        .bg(pal.surface)
                        .border_1()
                        .border_color(pal.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .flex_shrink_0()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(pal.text_muted)
                                .child(IconName::BookOpen)
                                .child("EJEMPLOS PREPROGRAMADOS"),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .child(Input::new(&app.script_search_input).cleanable(true)),
                        )
                        .child({
                            let max_h = f32::from(app.examples_scroll_handle.max_offset().height);
                            let cur_y = (-f32::from(app.examples_scroll_handle.offset().y))
                                .clamp(0.0, max_h.max(0.0));
                            let view_h = f32::from(app.examples_scroll_handle.bounds().size.height)
                                .max(1.0);
                            let total_h = (view_h + max_h).max(1.0);
                            let thumb_ratio = (view_h / total_h).clamp(0.15, 1.0);
                            let thumb_h = (view_h * thumb_ratio).max(24.0).min(view_h);
                            let scroll_frac = if max_h > 0.5 { cur_y / max_h } else { 0.0 };
                            let thumb_top = (scroll_frac * (view_h - thumb_h).max(0.0)).max(0.0);
                            let query = app.script_search_input.read(cx).value().trim().to_lowercase();
                            let saved_scripts: Vec<_> = app
                                .config
                                .saved_scripts
                                .iter()
                                .filter(|s| {
                                    query.is_empty()
                                        || s.title.to_lowercase().contains(&query)
                                        || s.prompt.to_lowercase().contains(&query)
                                        || s.code.to_lowercase().contains(&query)
                                        || s.language.extension().contains(&query)
                                })
                                .cloned()
                                .collect();
                            let filtered_examples: Vec<_> = examples
                                .into_iter()
                                .filter(|ex| {
                                    query.is_empty()
                                        || ex.title.to_lowercase().contains(&query)
                                        || ex.category.to_lowercase().contains(&query)
                                        || ex.description.to_lowercase().contains(&query)
                                        || ex.code.to_lowercase().contains(&query)
                                        || ex.language.extension().contains(&query)
                                })
                                .collect();

                            div()
                                .flex()
                                .flex_row()
                                .flex_1()
                                .min_h_0()
                                .min_w_0()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("examples-scroll")
                                        .track_scroll(&app.examples_scroll_handle)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_h_0()
                                        .min_w_0()
                                        .overflow_y_scroll()
                                        .gap_2()
                                        .pr_1()
                                        .when(!saved_scripts.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(pal.accent_ram)
                                                    .child(format!(
                                                        "GUARDADOS CON IA ({})",
                                                        saved_scripts.len()
                                                    )),
                                            )
                                            .children(saved_scripts.into_iter().enumerate().map(
                                                |(idx, saved)| {
                                                    let code = saved.code.clone();
                                                    let lang = saved.language;
                                                    let id_del = saved.id.clone();
                                                    div()
                                                        .id(("saved-script", idx))
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .p_2p5()
                                                        .rounded(px(9.0))
                                                        .bg(pal.surface_elevated)
                                                        .border_1()
                                                        .border_color(pal.accent_ram.opacity(0.35))
                                                        .cursor_pointer()
                                                        .hover(|s| {
                                                            s.border_color(
                                                                pal.accent_ram.opacity(0.75),
                                                            )
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.load_example_script(
                                                                    code.clone(),
                                                                    lang,
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_1()
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            gpui::FontWeight::SEMIBOLD,
                                                                        )
                                                                        .truncate()
                                                                        .child(saved.title),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .items_center()
                                                                        .gap_1()
                                                                        .child(
                                                                            div()
                                                                                .px_1p5()
                                                                                .py_0p5()
                                                                                .rounded(px(4.0))
                                                                                .bg(pal
                                                                                    .accent_ram
                                                                                    .opacity(0.14))
                                                                                .text_size(px(10.0))
                                                                                .text_color(
                                                                                    pal.accent_ram,
                                                                                )
                                                                                .child(
                                                                                    saved
                                                                                        .language
                                                                                        .extension()
                                                                                        .to_uppercase(),
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .id((
                                                                                    "del-saved",
                                                                                    idx,
                                                                                ))
                                                                                .px_1()
                                                                                .rounded(px(4.0))
                                                                                .text_xs()
                                                                                .text_color(
                                                                                    pal.text_muted,
                                                                                )
                                                                                .hover(|s| {
                                                                                    s.text_color(
                                                                                        pal.danger,
                                                                                    )
                                                                                })
                                                                                .on_click(
                                                                                    cx.listener(
                                                                                        move |this,
                                                                                              _,
                                                                                              _,
                                                                                              cx| {
                                                                                            cx.stop_propagation();
                                                                                            this.delete_saved_script(
                                                                                                &id_del,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    ),
                                                                                )
                                                                                .child("×"),
                                                                        ),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(11.0))
                                                                .text_color(pal.text_muted)
                                                                .truncate()
                                                                .child(format!(
                                                                    "{} · {}",
                                                                    saved.provider, saved.model
                                                                )),
                                                        )
                                                },
                                            ))
                                        })
                                        .children(filtered_examples.into_iter().enumerate().map(|(idx, ex)| {
                            let code = ex.code.to_string();
                            let lang = ex.language;
                            div()
                                .id(("ex-script", idx))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_2p5()
                                .rounded(px(9.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.border.opacity(0.8))
                                .cursor_pointer()
                                .hover(|s| s.border_color(pal.accent_cpu.opacity(0.6)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.load_example_script(code.clone(), lang, window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .truncate()
                                                .child(ex.title),
                                        )
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.0))
                                                .bg(pal.accent_cpu.opacity(0.14))
                                                .text_xs()
                                                .text_color(pal.accent_cpu)
                                                .child(if lang == ScriptLanguage::PowerShell {
                                                    "PS1"
                                                } else {
                                                    "BAT"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .child(format!("{} · {}", ex.category, ex.description)),
                                )
                        })),
                                )
                                .child(
                                    div()
                                        .w(px(6.0))
                                        .flex_shrink_0()
                                        .h_full()
                                        .rounded_full()
                                        .bg(pal.border.opacity(0.45))
                                        .relative()
                                        .child(
                                            div()
                                                .absolute()
                                                .left_0()
                                                .right_0()
                                                .top(px(thumb_top))
                                                .h(px(thumb_h))
                                                .rounded_full()
                                                .bg(pal.accent_cpu.opacity(0.8)),
                                        ),
                                )
                        }),
                )
                // Right: Live Script Editor + Execution Console (always visible)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(320.0))
                        .h_full()
                        .min_h_0()
                        .gap_3()
                        // Code Editor Card
                        .child(
                            div()
                                .id("img-lightbox-card")
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_h(px(140.0))
                                .p_3p5()
                                .gap_2()
                                .rounded(px(14.0))
                                .bg(pal.surface)
                                .border_1()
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
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(IconName::SquareTerminal)
                                                .child(format!(
                                                    "Vista en tiempo real ({})",
                                                    app.script_language.label()
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    Button::new("clear-script")
                                                        .custom(glass_btn)
                                                        .xsmall()
                                                        .label("Limpiar")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.script_code_input.update(cx, |s, cx| {
                                                                s.set_value("", window, cx);
                                                            });
                                                            this.script_output_logs.clear();
                                                            cx.notify();
                                                        })),
                                                )
                                                .when(app.is_running_script, |d| {
                                                    d.child(
                                                        Button::new("stop-script")
                                                            .custom(danger_btn)
                                                            .small()
                                                            .icon(IconName::CircleX)
                                                            .label("Detener")
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.stop_running_script(cx);
                                                            })),
                                                    )
                                                })
                                                .when(!app.is_running_script, |d| {
                                                    d.child(
                                                        Button::new("run-script")
                                                            .custom(emerald_btn)
                                                            .small()
                                                            .icon(Icon::new(AppIcon::Play).size(px(14.0)))
                                                            .label("Ejecutar como Admin")
                                                            .on_click(cx.listener(|this, _, window, cx| {
                                                                this.run_current_script(window, cx);
                                                            })),
                                                    )
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_h(px(100.0))
                                        .w_full()
                                        .child(Input::new(&app.script_code_input).h_full()),
                                ),
                        )
                        // Live Execution Console Output
                        .child(
                            div()
                                .id("img-lightbox-card")
                                .flex()
                                .flex_col()
                                .p_3p5()
                                .gap_2()
                                .rounded(px(14.0))
                                .bg(pal.surface)
                                .border_1()
                                .border_color(pal.border)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(pal.text_muted)
                                                .child(IconName::SquareTerminal)
                                                .child("Salida en vivo (Administrador)"),
                                        )
                                        .when(app.is_running_script, |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(pal.warning)
                                                    .child("Ejecutando…"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id("script-output-scroll")
                                        .flex()
                                        .flex_col()
                                        .h(px(150.0))
                                        .p_2p5()
                                        .rounded(px(9.0))
                                        .bg(pal.bg)
                                        .border_1()
                                        .border_color(pal.border.opacity(0.7))
                                        .overflow_y_scroll()
                                        .gap_0p5()
                                        .when(app.script_output_logs.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child("Aquí aparecerá la salida en tiempo real al ejecutar un script."),
                                            )
                                        })
                                        .children(app.script_output_logs.iter().map(|line| {
                                            div()
                                                .text_xs()
                                                .text_color(if line.starts_with("[ERR]") {
                                                    pal.danger
                                                } else {
                                                    pal.text
                                                })
                                                .child(line.clone())
                                        })),
                                ),
                        ),
                ),
        )
        .when(app.script_image_preview_open, |el| {
            if let Some(img) = app.script_attached_image.as_ref() {
                el.child(
                    div()
                        .id("img-lightbox-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(gpui::black().opacity(0.82))
                        .flex()
                        .items_center()
                        .justify_center()
                        .p_6()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.script_image_preview_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("img-lightbox-card")
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_3()
                                .rounded(px(14.0))
                                .bg(pal.surface)
                                .border_1()
                                .border_color(pal.border)
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(img.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .id("close-lightbox")
                                                .cursor_pointer()
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(6.0))
                                                .text_sm()
                                                .text_color(pal.text_muted)
                                                .hover(|s| s.text_color(pal.danger))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.script_image_preview_open = false;
                                                    cx.notify();
                                                }))
                                                .child("×"),
                                        ),
                                )
                                .child(
                                    gpui::img(img.gpui_image.clone())
                                        .max_w(px(820.0))
                                        .max_h(px(560.0))
                                        .object_fit(gpui::ObjectFit::Contain)
                                        .rounded(px(8.0)),
                                ),
                        ),
                )
            } else {
                el
            }
        })
}
