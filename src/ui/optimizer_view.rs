use crate::icons::AppIcon;
use crate::models::ActiveTab;
use crate::ui::app::WinOptApp;
use crate::ui::charts::minimalist_area_chart;
use crate::ui::{cyber_btn_emerald, cyber_btn_glass, palette};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::progress::Progress;
use gpui_component::{Icon, Sizable};

pub fn render_metrics_and_ram_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let telem = app.telemetry.read().clone();
    let latest = telem.latest;

    let cpu_hist: Vec<f32> = telem.history.iter().map(|p| p.cpu_percent).collect();
    let gpu_hist: Vec<f32> = telem.history.iter().map(|p| p.gpu_percent).collect();
    let ram_hist: Vec<f32> = telem.history.iter().map(|p| p.ram_percent).collect();
    let disk_hist: Vec<f32> = telem.history.iter().map(|p| p.disk_percent).collect();

    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);

    div()
        .id("metrics-scroll")
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .gap_4()
        // Header + Quick Actions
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
                                .child("Monitor en Tiempo Real y Optimización de RAM"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Telemetría nativa de CPU, GPU, RAM y Disco en vivo junto con limpieza profunda de memoria con un clic."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("go-adv-opt")
                                .custom(glass_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Sliders).size(px(14.0)))
                                .label("Modo Avanzado")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_tab = ActiveTab::AdvancedOptimizer;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("optimize-ram-btn")
                                .custom(emerald_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Zap).size(px(15.0)))
                                .label(if app.is_cleaning_ram {
                                    "Optimizando RAM..."
                                } else {
                                    "Optimizar RAM (1 Clic)"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.run_ram_optimization(Some(window), cx);
                                })),
                        ),
                ),
        )
        // Hero RAM Optimizer Card
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(14.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.accent_ram.opacity(0.35))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(42.0))
                                        .rounded(px(10.0))
                                        .bg(pal.accent_ram.opacity(0.16))
                                        .child(
                                            Icon::new(AppIcon::Memory)
                                                .size(px(22.0))
                                                .text_color(pal.accent_ram),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(format!(
                                                    "Memoria RAM: {:.2} GB / {:.2} GB en uso ({:.0}%)",
                                                    latest.ram_used_gb,
                                                    latest.ram_total_gb,
                                                    latest.ram_percent
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.text_muted)
                                                .child(format!(
                                                    "Caché del sistema / Standby: {:.0} MB · Disponible: {:.2} GB",
                                                    latest.ram_standby_mb,
                                                    (latest.ram_total_gb - latest.ram_used_gb).max(0.0)
                                                )),
                                        ),
                                ),
                        )
                        .when_some(app.last_ram_clean.clone(), |d, res| {
                            let label = if res.freed_mb > 0 {
                                format!(
                                    "Liberados {} MB ({} -> {} MB) · {} procesos · Standby {}",
                                    res.freed_mb,
                                    res.before_used_mb,
                                    res.after_used_mb,
                                    res.trimmed_processes,
                                    if res.standby_purged {
                                        "purgado"
                                    } else {
                                        "recortado"
                                    }
                                )
                            } else {
                                format!(
                                    "Working sets recortados ({} -> {} MB, {} procesos) a las {}",
                                    res.before_used_mb,
                                    res.after_used_mb,
                                    res.trimmed_processes,
                                    res.timestamp
                                )
                            };
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_3()
                                    .py_1p5()
                                    .rounded(px(8.0))
                                    .bg(pal.success.opacity(0.14))
                                    .border_1()
                                    .border_color(pal.success.opacity(0.35))
                                    .text_xs()
                                    .text_color(pal.success)
                                    .child(Icon::new(AppIcon::Sparkles).size(px(14.0)))
                                    .child(label),
                            )
                        }),
                )
                .child(Progress::new().value(latest.ram_percent).bg(pal.accent_ram)),
        )
        // Responsive Futuristic Charts Grid
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(metric_chart_card(
                    "CPU",
                    telem.cpu_name.clone(),
                    format!("{:.1}%", latest.cpu_percent),
                    format!("{} hilos lógicos", telem.core_count),
                    AppIcon::Cpu,
                    pal.accent_cpu,
                    cpu_hist,
                    pal,
                ))
                .child(metric_chart_card(
                    "GPU",
                    telem.gpu_name.clone(),
                    format!("{:.1}%", latest.gpu_percent),
                    if latest.vram_total_gb > 0.1 {
                        format!(
                            "VRAM {:.2} / {:.2} GB",
                            latest.vram_used_gb, latest.vram_total_gb
                        )
                    } else {
                        "Motor 3D Activo".into()
                    },
                    AppIcon::Gpu,
                    pal.accent_gpu,
                    gpu_hist,
                    pal,
                ))
                .child(metric_chart_card(
                    "Memoria RAM",
                    format!("{:.1} GB Totales", latest.ram_total_gb),
                    format!("{:.1}%", latest.ram_percent),
                    format!(
                        "{:.2} GB usados · Standby {:.0} MB",
                        latest.ram_used_gb, latest.ram_standby_mb
                    ),
                    AppIcon::Memory,
                    pal.accent_ram,
                    ram_hist,
                    pal,
                ))
                .child(metric_chart_card(
                    "Disco",
                    "Actividad Física Total".into(),
                    format!("{:.1}%", latest.disk_percent),
                    format!(
                        "Lectura {:.1} MB/s · Escritura {:.1} MB/s",
                        latest.disk_read_mb_s, latest.disk_write_mb_s
                    ),
                    AppIcon::HardDrive,
                    pal.accent_disk,
                    disk_hist,
                    pal,
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn metric_chart_card(
    title: &str,
    subtitle: String,
    primary_value: String,
    footer: String,
    icon: AppIcon,
    accent: gpui::Hsla,
    history: Vec<f32>,
    pal: crate::ui::Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(300.0))
        .p_4()
        .gap_3()
        .rounded(px(14.0))
        .bg(pal.surface)
        .border_1()
        .border_color(accent.opacity(0.32))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(34.0))
                                .rounded(px(9.0))
                                .bg(accent.opacity(0.15))
                                .child(Icon::new(icon).size(px(18.0)).text_color(accent)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(title.to_string()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .truncate()
                                        .child(subtitle),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_xl()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(accent)
                        .child(primary_value),
                ),
        )
        .child(
            div()
                .rounded(px(10.0))
                .bg(pal.bg.opacity(0.55))
                .p_2()
                .child(minimalist_area_chart(
                    history,
                    accent,
                    pal.border.opacity(0.35),
                    px(135.0),
                    true,
                    2.2,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(pal.text_muted)
                .child(footer)
                .child("Últimos 60s"),
        )
}
