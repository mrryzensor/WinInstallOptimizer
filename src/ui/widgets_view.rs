use crate::icons::AppIcon;
use crate::models::ActiveTab;
use crate::ui::app::WinOptApp;
use crate::ui::charts::minimalist_area_chart_fill;
use crate::ui::{cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, palette};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable};

pub fn render_widgets_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let wcfg = app.config.widget.clone();
    let telem = app.telemetry.read().clone();
    let latest = telem.latest;

    let cpu_hist: Vec<f32> = telem.history.iter().map(|p| p.cpu_percent).collect();
    let gpu_hist: Vec<f32> = telem.history.iter().map(|p| p.gpu_percent).collect();
    let ram_hist: Vec<f32> = telem.history.iter().map(|p| p.ram_percent).collect();
    let disk_hist: Vec<f32> = telem.history.iter().map(|p| p.disk_percent).collect();

    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);

    let card_w = if wcfg.compact_mode {
        px(134.0)
    } else {
        px(158.0)
    };

    div()
        .id("widgets-scroll")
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
                                .child("Widgets Configurables de Escritorio"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Activa el widget flotante futurista en tu escritorio, personaliza sus métricas, tamaño compacto y si permanece sobre otras ventanas."),
                        ),
                )
                .child(
                    Button::new("toggle-floating-widget")
                        .custom(if wcfg.enabled { emerald_btn } else { primary_btn })
                        .small()
                        .icon(Icon::new(AppIcon::Layers).size(px(14.0)))
                        .label(if wcfg.enabled {
                            "Ocultar Widget Flotante"
                        } else {
                            "Mostrar Widget Flotante"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.config.widget.enabled;
                            this.set_widget_enabled(next, cx);
                        })),
                ),
        )
        // Configuration + Live Preview
        .child(
            div()
                .flex()
                .gap_4()
                .flex_wrap()
                // Left: Configuration options
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(280.0))
                        .p_4()
                        .gap_3()
                        .rounded(px(14.0))
                        .bg(pal.surface)
                        .border_1()
                        .border_color(pal.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(
                                    Icon::new(AppIcon::Sliders)
                                        .size(px(16.0))
                                        .text_color(pal.accent_cpu),
                                )
                                .child("Configuración del Widget"),
                        )
                        .child(config_toggle_row(
                            "w-enable",
                            "Widget flotante activo",
                            "Abre el HUD flotante arrastrable con esquinas curvas reales",
                            wcfg.enabled,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.set_widget_enabled(*next, cx);
                            }),
                        ))
                        .child(config_toggle_row(
                            "w-topmost",
                            "Mostrar sobre otras aplicaciones",
                            "Desactivado por defecto; actívalo si deseas fijarlo encima",
                            wcfg.always_on_top,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.widget.always_on_top = *next;
                                this.sync_widget_bridge_and_window(cx);
                                cx.notify();
                            }),
                        ))
                        .child(config_toggle_row(
                            "w-spark",
                            "Mostrar mini gráficas",
                            "Curvas suaves en tiempo real dentro de cada tarjeta",
                            wcfg.show_sparklines,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.widget.show_sparklines = *next;
                                this.sync_widget_bridge_and_window(cx);
                                cx.notify();
                            }),
                        ))
                        .child(config_toggle_row(
                            "w-compact",
                            "Modo compacto",
                            "Reduce las dimensiones reales de la ventana del widget",
                            wcfg.compact_mode,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.widget.compact_mode = *next;
                                this.sync_widget_bridge_and_window(cx);
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .pt_2()
                                .border_t_1()
                                .border_color(pal.border.opacity(0.6))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(pal.text_muted)
                                .child("Métricas visibles en el widget"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(metric_toggle_chip(
                                    "w-m-cpu",
                                    "CPU",
                                    AppIcon::Cpu,
                                    pal.accent_cpu,
                                    wcfg.show_cpu,
                                    pal,
                                    cx.listener(|this, next, _, cx| {
                                        this.config.widget.show_cpu = *next;
                                        this.sync_widget_bridge_and_window(cx);
                                        cx.notify();
                                    }),
                                ))
                                .child(metric_toggle_chip(
                                    "w-m-gpu",
                                    "GPU",
                                    AppIcon::Gpu,
                                    pal.accent_gpu,
                                    wcfg.show_gpu,
                                    pal,
                                    cx.listener(|this, next, _, cx| {
                                        this.config.widget.show_gpu = *next;
                                        this.sync_widget_bridge_and_window(cx);
                                        cx.notify();
                                    }),
                                ))
                                .child(metric_toggle_chip(
                                    "w-m-ram",
                                    "RAM",
                                    AppIcon::Memory,
                                    pal.accent_ram,
                                    wcfg.show_ram,
                                    pal,
                                    cx.listener(|this, next, _, cx| {
                                        this.config.widget.show_ram = *next;
                                        this.sync_widget_bridge_and_window(cx);
                                        cx.notify();
                                    }),
                                ))
                                .child(metric_toggle_chip(
                                    "w-m-disk",
                                    "Disco",
                                    AppIcon::HardDrive,
                                    pal.accent_disk,
                                    wcfg.show_disk,
                                    pal,
                                    cx.listener(|this, next, _, cx| {
                                        this.config.widget.show_disk = *next;
                                        this.sync_widget_bridge_and_window(cx);
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt_2()
                                .border_t_1()
                                .border_color(pal.border.opacity(0.6))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child("Opacidad del widget"),
                                )
                                .child(
                                    div().flex().items_center().gap_1p5().children(
                                        [0.80f32, 0.90, 0.95, 1.0]
                                            .into_iter()
                                            .enumerate()
                                            .map(|(idx, op)| {
                                                let active = (wcfg.opacity - op).abs() < 0.03;
                                                let btn = Button::new(("op-btn", idx))
                                                    .xsmall()
                                                    .label(format!("{:.0}%", op * 100.0));
                                                let btn = if active {
                                                    btn.custom(primary_btn)
                                                } else {
                                                    btn.custom(glass_btn)
                                                };
                                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.config.widget.opacity = op;
                                                    this.sync_widget_bridge_and_window(cx);
                                                    cx.notify();
                                                }))
                                            }),
                                    ),
                                ),
                        ),
                )
                // Right: Live Interactive Futuristic Preview
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(300.0))
                        .max_w(px(400.0))
                        .p_4()
                        .gap_3()
                        .rounded(px(14.0))
                        .bg(pal.surface)
                        .border_1()
                        .border_color(pal.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(
                                    Icon::new(AppIcon::AppWindow)
                                        .size(px(16.0))
                                        .text_color(pal.accent_ram),
                                )
                                .child("Vista previa en vivo"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .w(if wcfg.compact_mode {
                                    px(296.0)
                                } else {
                                    px(352.0)
                                })
                                .rounded(px(16.0))
                                .overflow_hidden()
                                .bg(pal.surface.opacity(wcfg.opacity))
                                .border_1()
                                .border_color(pal.border_glow)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .p(if wcfg.compact_mode { px(10.0) } else { px(12.0) })
                                        .gap(if wcfg.compact_mode { px(6.0) } else { px(8.0) })
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .pb_1()
                                                .border_b_1()
                                                .border_color(pal.border.opacity(0.6))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(
                                                            Icon::new(AppIcon::Activity)
                                                                .size(px(14.0))
                                                                .text_color(pal.accent_cpu),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .child(if wcfg.compact_mode {
                                                                    "HUD"
                                                                } else {
                                                                    "SYSTEM HUD"
                                                                }),
                                                        ),
                                                )
                                                .when(wcfg.always_on_top, |d| {
                                                    d.child(
                                                        Icon::new(AppIcon::Pin)
                                                            .size(px(12.0))
                                                            .text_color(pal.accent_cpu),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(if wcfg.compact_mode {
                                                    px(6.0)
                                                } else {
                                                    px(8.0)
                                                })
                                                .when(wcfg.show_cpu, |d| {
                                                    d.child(preview_card(
                                                        "CPU",
                                                        format!("{:.0}%", latest.cpu_percent),
                                                        AppIcon::Cpu,
                                                        pal.accent_cpu,
                                                        cpu_hist,
                                                        wcfg.show_sparklines,
                                                        wcfg.compact_mode,
                                                        card_w,
                                                        pal,
                                                    ))
                                                })
                                                .when(wcfg.show_gpu, |d| {
                                                    d.child(preview_card(
                                                        "GPU",
                                                        format!("{:.0}%", latest.gpu_percent),
                                                        AppIcon::Gpu,
                                                        pal.accent_gpu,
                                                        gpu_hist,
                                                        wcfg.show_sparklines,
                                                        wcfg.compact_mode,
                                                        card_w,
                                                        pal,
                                                    ))
                                                })
                                                .when(wcfg.show_ram, |d| {
                                                    d.child(preview_card(
                                                        "RAM",
                                                        format!("{:.0}%", latest.ram_percent),
                                                        AppIcon::Memory,
                                                        pal.accent_ram,
                                                        ram_hist,
                                                        wcfg.show_sparklines,
                                                        wcfg.compact_mode,
                                                        card_w,
                                                        pal,
                                                    ))
                                                })
                                                .when(wcfg.show_disk, |d| {
                                                    d.child(preview_card(
                                                        "Disco",
                                                        format!("{:.0}%", latest.disk_percent),
                                                        AppIcon::HardDrive,
                                                        pal.accent_disk,
                                                        disk_hist,
                                                        wcfg.show_sparklines,
                                                        wcfg.compact_mode,
                                                        card_w,
                                                        pal,
                                                    ))
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .pt_0p5()
                                                .child(
                                                    Button::new("prev-ram-opt")
                                                        .custom(emerald_btn)
                                                        .xsmall()
                                                        .flex_1()
                                                        .icon(Icon::new(AppIcon::Zap).size(px(13.0)))
                                                        .label(if wcfg.compact_mode {
                                                            "RAM"
                                                        } else {
                                                            "Optimizar RAM"
                                                        })
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.run_ram_optimization(
                                                                Some(window),
                                                                cx,
                                                            );
                                                        })),
                                                )
                                                .child(
                                                    Button::new("prev-open-app")
                                                        .custom(glass_btn)
                                                        .xsmall()
                                                        .icon(
                                                            Icon::new(AppIcon::AppWindow)
                                                                .size(px(13.0)),
                                                        )
                                                        .label("App")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.active_tab =
                                                                ActiveTab::MetricsAndRam;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    Button::new("prev-open-adv")
                                                        .custom(glass_btn)
                                                        .xsmall()
                                                        .icon(
                                                            Icon::new(AppIcon::Sliders)
                                                                .size(px(13.0)),
                                                        )
                                                        .label(if wcfg.compact_mode {
                                                            "Adv"
                                                        } else {
                                                            "Avanzado"
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.active_tab =
                                                                ActiveTab::AdvancedOptimizer;
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                ),
                        ),
                ),
        )
}

fn config_toggle_row(
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    checked: bool,
    pal: crate::ui::Palette,
    on_click: impl Fn(&bool, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .p_2p5()
        .rounded(px(9.0))
        .bg(pal.surface_elevated)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(div().text_xs().text_color(pal.text_muted).child(desc)),
        )
        .child(Switch::new(id).checked(checked).on_click(on_click))
}

fn metric_toggle_chip(
    id: &'static str,
    label: &'static str,
    icon: AppIcon,
    accent: gpui::Hsla,
    checked: bool,
    pal: crate::ui::Palette,
    on_click: impl Fn(&bool, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2p5()
        .py_1p5()
        .rounded(px(8.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(if checked {
            accent.opacity(0.6)
        } else {
            pal.border
        })
        .child(Icon::new(icon).size(px(14.0)).text_color(accent))
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(label),
        )
        .child(Switch::new(id).checked(checked).on_click(on_click))
}

#[allow(clippy::too_many_arguments)]
fn preview_card(
    title: &str,
    val: String,
    icon: AppIcon,
    accent: gpui::Hsla,
    history: Vec<f32>,
    spark: bool,
    compact: bool,
    card_w: gpui::Pixels,
    pal: crate::ui::Palette,
) -> impl IntoElement {
    let card_h = if compact {
        if spark { px(58.0) } else { px(34.0) }
    } else if spark {
        px(88.0)
    } else {
        px(54.0)
    };

    div()
        .flex()
        .flex_col()
        .w(card_w)
        .h(card_h)
        .overflow_hidden()
        .p(if compact { px(6.0) } else { px(8.0) })
        .gap(px(3.0))
        .rounded(px(10.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(accent.opacity(0.32))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(accent)
                        .child(val),
                ),
        )
        .when(spark, |d| {
            d.child(
                div()
                    .flex_1()
                    .min_h(px(16.0))
                    .w_full()
                    .overflow_hidden()
                    .child(minimalist_area_chart_fill(
                        history,
                        accent,
                        pal.border.opacity(0.2),
                        false,
                        1.5,
                    )),
            )
        })
}
