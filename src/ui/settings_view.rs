use crate::icons::AppIcon;
use crate::ui::app::WinOptApp;
use crate::ui::{cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, palette};
use crate::win32;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName, Sizable};

pub fn render_settings_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);

    let mut provider_cards = Vec::new();
    for idx in 0..app.config.ai.providers.len() {
        let p = app.config.ai.providers[idx].clone();
        let key_input = app.ai_key_inputs[idx].clone();
        let extra_key_input = app.ai_extra_key_inputs[idx].clone();
        let extra_keys = p.extra_api_keys.clone();
        let is_fetching = app.fetching_models_idx == Some(idx);

        provider_cards.push(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(14.0))
                .bg(pal.surface)
                .border_1()
                .border_color(if p.enabled && !p.api_key.trim().is_empty() {
                    pal.accent_cpu.opacity(0.45)
                } else {
                    pal.border
                })
                // Provider Header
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
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(pal.accent_cpu.opacity(0.15))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(pal.accent_cpu)
                                        .child(if idx == 0 {
                                            "#1 Primario".to_string()
                                        } else {
                                            format!("#{} Failover", idx + 1)
                                        }),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(p.kind.label()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new(("open-key-url", idx))
                                        .custom(glass_btn)
                                        .xsmall()
                                        .icon(IconName::ExternalLink)
                                        .label("Obtener API Key")
                                        .on_click(move |_, _, _| {
                                            win32::open_url(p.kind.api_key_url());
                                        }),
                                )
                                .child(
                                    Switch::new(("ai-en", idx))
                                        .checked(p.enabled)
                                        .label("Activo")
                                        .on_click(cx.listener(move |this, next, _, cx| {
                                            if let Some(prov) =
                                                this.config.ai.providers.get_mut(idx)
                                            {
                                                prov.enabled = *next;
                                                this.config.save();
                                            }
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                // Guide box
                .child(
                    div()
                        .p_2p5()
                        .rounded(px(9.0))
                        .bg(pal.surface_elevated)
                        .text_xs()
                        .text_color(pal.text_muted)
                        .child(p.kind.guide_steps()),
                )
                // API Key input + Save + Fetch dynamic models
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(220.0))
                                .child(Input::new(&key_input).cleanable(true)),
                        )
                        .child(
                            Button::new(("save-key", idx))
                                .custom(emerald_btn)
                                .small()
                                .icon(IconName::Check)
                                .label("Guardar clave")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.save_ai_api_key(idx, Some(window), cx);
                                })),
                        )
                        .child(
                            Button::new(("fetch-models", idx))
                                .custom(primary_btn)
                                .small()
                                .icon(Icon::new(AppIcon::RotateCcw).size(px(14.0)))
                                .label(if is_fetching {
                                    "Consultando..."
                                } else {
                                    "Actualizar modelos"
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.refresh_ai_models(idx, Some(window), cx);
                                })),
                        ),
                )
                // Extra backup API keys for this provider
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .when(!extra_keys.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1p5()
                                    .children(extra_keys.into_iter().enumerate().map(
                                        |(k_idx, k_val)| {
                                            let tail: String = k_val
                                                .chars()
                                                .rev()
                                                .take(4)
                                                .collect::<String>()
                                                .chars()
                                                .rev()
                                                .collect();
                                            let masked = format!("Clave #{}: ••••{}", k_idx + 2, tail);
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(pal.surface_elevated)
                                                .border_1()
                                                .border_color(pal.border)
                                                .text_xs()
                                                .text_color(pal.text_muted)
                                                .child(masked)
                                                .child(
                                                    div()
                                                        .id(("del-extra-key", idx * 100 + k_idx))
                                                        .cursor_pointer()
                                                        .px_1()
                                                        .text_color(pal.text_muted)
                                                        .hover(|s| s.text_color(pal.danger))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.remove_extra_ai_api_key(
                                                                    idx, k_idx, cx,
                                                                );
                                                            },
                                                        ))
                                                        .child("×"),
                                                )
                                        },
                                    )),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(220.0))
                                        .child(Input::new(&extra_key_input).cleanable(true)),
                                )
                                .child(
                                    Button::new(("add-extra-key", idx))
                                        .custom(glass_btn)
                                        .small()
                                        .icon(IconName::Plus)
                                        .label("Agregar clave")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.add_extra_ai_api_key(idx, window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.text_muted)
                                .child("Rotación Round-Robin activa entre claves. En Google AI Studio las cuotas son por Proyecto Cloud: crea cada clave de respaldo en un proyecto distinto para multiplicar tu cuota."),
                        ),
                )
                // Dynamic Model Selector Chips
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(format!(
                                    "Modelos disponibles (seleccionado: {}):",
                                    p.selected_model
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1p5()
                                .children(p.available_models.iter().take(20).enumerate().map(
                                    |(m_idx, model_name)| {
                                        let is_sel = p.selected_model == *model_name;
                                        let m_owned = model_name.clone();
                                        let btn = Button::new(("sel-model", idx * 100 + m_idx))
                                            .xsmall()
                                            .label(model_name.clone());
                                        let btn = if is_sel {
                                            btn.custom(primary_btn)
                                        } else {
                                            btn.custom(glass_btn)
                                        };
                                        btn.on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(prov) =
                                                this.config.ai.providers.get_mut(idx)
                                            {
                                                prov.selected_model = m_owned.clone();
                                                this.config.save();
                                            }
                                            cx.notify();
                                        }))
                                    },
                                )),
                        ),
                ),
        );
    }

    div()
        .id("settings-scroll")
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .gap_4()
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
                                .child("Ajustes de Inteligencia Artificial y API Keys"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Configura tus claves API de Gemini, ChatGPT y Claude, elige el modelo más rápido/económico y activa el failover automático."),
                        ),
                )
                .child(
                    Switch::new("ai-failover-toggle")
                        .checked(app.config.ai.enable_failover)
                        .label("Failover automático")
                        .on_click(cx.listener(|this, next, _, cx| {
                            this.config.ai.enable_failover = *next;
                            this.config.save();
                            cx.notify();
                        })),
                ),
        )
        .children(provider_cards)
}
