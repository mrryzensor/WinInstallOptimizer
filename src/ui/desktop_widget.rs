use crate::icons::AppIcon;
use crate::models::{RamCleanResult, SystemTelemetry, WidgetConfig};
use crate::optimizer;
use crate::ui::charts::minimalist_area_chart_fill;
use crate::ui::{cyber_btn_emerald, cyber_btn_glass, palette};
use crate::win32;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    Styled, Window, WindowControlArea, div, prelude::FluentBuilder as _, px, size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable};
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetCommand {
    OpenMainApp,
    OpenAdvancedOptimizer,
    CloseWidget,
    ToggleAlwaysOnTop(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResizeAxis {
    Right,
    Bottom,
    Corner,
}

#[derive(Default)]
pub struct WidgetBridge {
    pub config: WidgetConfig,
    pub dark_mode: bool,
    pub last_ram_clean: Option<RamCleanResult>,
    pub is_cleaning: bool,
    pub pending_command: Option<WidgetCommand>,
}

/// Computes the default pixel dimensions for the floating desktop widget when mode or enabled
/// metrics change. Once opened, the user can also resize the widget freely to any dimensions.
pub fn compute_widget_size(cfg: &WidgetConfig, has_ram_banner: bool) -> (f32, f32) {
    let enabled_count = [cfg.show_cpu, cfg.show_gpu, cfg.show_ram, cfg.show_disk]
        .into_iter()
        .filter(|&v| v)
        .count();

    let extra_banner = if has_ram_banner { 28.0 } else { 0.0 };

    if cfg.compact_mode {
        let width = 304.0;
        let rows = ((enabled_count.max(1) + 1) / 2) as f32;
        let row_h = if cfg.show_sparklines { 64.0 } else { 40.0 };
        let height = 84.0 + rows * row_h + (rows - 1.0).max(0.0) * 6.0 + extra_banner;
        (width, height)
    } else {
        let width = 376.0;
        let rows = ((enabled_count.max(1) + 1) / 2) as f32;
        let row_h = if cfg.show_sparklines { 100.0 } else { 64.0 };
        let height = 100.0 + rows * row_h + (rows - 1.0).max(0.0) * 8.0 + extra_banner;
        (width, height)
    }
}

pub struct DesktopWidgetView {
    telemetry: Arc<RwLock<SystemTelemetry>>,
    bridge: Arc<RwLock<WidgetBridge>>,
    last_preset_key: (bool, bool, usize, bool),
    last_topmost: Option<bool>,
    resize_axis: Option<ResizeAxis>,
}

impl DesktopWidgetView {
    pub fn new(
        telemetry: Arc<RwLock<SystemTelemetry>>,
        bridge: Arc<RwLock<WidgetBridge>>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(850))
                    .await;
                let ok = this.update(cx, |_, cx| {
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            telemetry,
            bridge,
            last_preset_key: (false, false, 0, false),
            last_topmost: None,
            resize_axis: None,
        }
    }

    fn trigger_ram_clean(&mut self, cx: &mut Context<Self>) {
        if self.bridge.read().is_cleaning {
            return;
        }
        self.bridge.write().is_cleaning = true;
        cx.notify();

        let bridge = self.bridge.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { optimizer::optimize_ram_now() })
                .await;
            {
                let mut g = bridge.write();
                g.last_ram_clean = Some(result);
                g.is_cleaning = false;
            }
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

impl Render for DesktopWidgetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(cx.theme().font_size);

        let bridge_snap = self.bridge.read();
        let cfg = bridge_snap.config.clone();
        let dark = bridge_snap.dark_mode;
        let is_cleaning = bridge_snap.is_cleaning;
        let last_clean = bridge_snap.last_ram_clean.clone();
        drop(bridge_snap);

        let enabled_count = [cfg.show_cpu, cfg.show_gpu, cfg.show_ram, cfg.show_disk]
            .into_iter()
            .filter(|&v| v)
            .count();

        // Only auto-resize when mode/metrics preset changes so manual user resize is preserved
        let preset_key = (
            cfg.compact_mode,
            cfg.show_sparklines,
            enabled_count,
            last_clean.is_some(),
        );
        if self.last_preset_key != preset_key {
            self.last_preset_key = preset_key;
            let (target_w, target_h) = compute_widget_size(&cfg, last_clean.is_some());
            window.resize(size(px(target_w), px(target_h)));
            win32::configure_widget_window("WinInstallOptimizer Widget", cfg.always_on_top, true);
        } else if self.last_topmost != Some(cfg.always_on_top) {
            self.last_topmost = Some(cfg.always_on_top);
            win32::configure_widget_window("WinInstallOptimizer Widget", cfg.always_on_top, true);
        }

        let pal = palette(dark);
        let telem = self.telemetry.read().clone();
        let latest = telem.latest;
        let opacity = cfg.opacity.clamp(0.75, 1.0);

        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width).max(220.0);
        let vp_h = f32::from(vp.height).max(110.0);

        // Adaptive columns & proportional chart height based on current widget window size
        let cols = if vp_w >= 480.0 && enabled_count >= 3 {
            4usize
        } else if vp_w >= 250.0 && enabled_count >= 2 {
            2usize
        } else {
            1usize
        };
        let rows_count = ((enabled_count.max(1) + cols - 1) / cols).max(1);
        let chrome_h = if last_clean.is_some() { 104.0 } else { 78.0 };
        let row_h = ((vp_h - chrome_h) / rows_count as f32).max(34.0);
        let show_sub = !cfg.compact_mode && row_h >= 68.0;

        let cpu_hist: Vec<f32> = telem.history.iter().map(|p| p.cpu_percent).collect();
        let gpu_hist: Vec<f32> = telem.history.iter().map(|p| p.gpu_percent).collect();
        let ram_hist: Vec<f32> = telem.history.iter().map(|p| p.ram_percent).collect();
        let disk_hist: Vec<f32> = telem.history.iter().map(|p| p.disk_percent).collect();

        let mut cards: Vec<AnyElement> = Vec::new();
        if cfg.show_cpu {
            cards.push(
                widget_metric_card(
                    "CPU",
                    format!("{:.0}%", latest.cpu_percent),
                    format!("{} hilos", telem.core_count),
                    AppIcon::Cpu,
                    pal.accent_cpu,
                    cpu_hist,
                    cfg.show_sparklines,
                    show_sub,
                    pal,
                )
                .into_any_element(),
            );
        }
        if cfg.show_gpu {
            cards.push(
                widget_metric_card(
                    "GPU",
                    format!("{:.0}%", latest.gpu_percent),
                    if latest.vram_total_gb > 0.1 {
                        format!("{:.1}/{:.1} GB", latest.vram_used_gb, latest.vram_total_gb)
                    } else {
                        "Motor 3D".into()
                    },
                    AppIcon::Gpu,
                    pal.accent_gpu,
                    gpu_hist,
                    cfg.show_sparklines,
                    show_sub,
                    pal,
                )
                .into_any_element(),
            );
        }
        if cfg.show_ram {
            cards.push(
                widget_metric_card(
                    "RAM",
                    format!("{:.0}%", latest.ram_percent),
                    format!("{:.1}/{:.1} GB", latest.ram_used_gb, latest.ram_total_gb),
                    AppIcon::Memory,
                    pal.accent_ram,
                    ram_hist,
                    cfg.show_sparklines,
                    show_sub,
                    pal,
                )
                .into_any_element(),
            );
        }
        if cfg.show_disk {
            cards.push(
                widget_metric_card(
                    "Disco",
                    format!("{:.0}%", latest.disk_percent),
                    format!(
                        "R {:.1} · W {:.1} MB/s",
                        latest.disk_read_mb_s, latest.disk_write_mb_s
                    ),
                    AppIcon::HardDrive,
                    pal.accent_disk,
                    disk_hist,
                    cfg.show_sparklines,
                    show_sub,
                    pal,
                )
                .into_any_element(),
            );
        }

        let mut grid_rows: Vec<AnyElement> = Vec::new();
        while !cards.is_empty() {
            let take_n = cols.min(cards.len());
            let row_items: Vec<AnyElement> = cards.drain(..take_n).collect();
            grid_rows.push(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(34.0))
                    .gap(if cfg.compact_mode { px(6.0) } else { px(8.0) })
                    .children(row_items)
                    .into_any_element(),
            );
        }

        let pad = if cfg.compact_mode { px(8.0) } else { px(11.0) };
        let ram_btn_style = cyber_btn_emerald(pal, cx);
        let glass_btn_style = cyber_btn_glass(pal, cx);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(14.0))
            .overflow_hidden()
            .bg(pal.surface.opacity(opacity))
            .border_1()
            .border_color(pal.border_glow)
            .font_family(cx.theme().font_family.clone())
            .text_color(pal.text)
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, _cx| {
                let Some(axis) = this.resize_axis else {
                    return;
                };
                let cur = window.viewport_size();
                let new_w = match axis {
                    ResizeAxis::Right | ResizeAxis::Corner => {
                        px((f32::from(ev.position.x) + 4.0).clamp(220.0, 920.0))
                    }
                    ResizeAxis::Bottom => cur.width,
                };
                let new_h = match axis {
                    ResizeAxis::Bottom | ResizeAxis::Corner => {
                        px((f32::from(ev.position.y) + 4.0).clamp(112.0, 720.0))
                    }
                    ResizeAxis::Right => cur.height,
                };
                window.resize(size(new_w, new_h));
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.resize_axis = None;
                }),
            )
            // Content Column
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(pad)
                    .gap(if cfg.compact_mode { px(5.0) } else { px(8.0) })
                    // Draggable futuristic HUD header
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
                                    .flex_1()
                                    .window_control_area(WindowControlArea::Drag)
                                    .cursor_grab()
                                    .child(
                                        Icon::new(AppIcon::Activity)
                                            .size(px(14.0))
                                            .text_color(pal.accent_cpu),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(if cfg.compact_mode {
                                                "HUD"
                                            } else {
                                                "SYSTEM HUD"
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    // Direct Always-On-Top toggle
                                    .child({
                                        let next_pin = !cfg.always_on_top;
                                        let pin_style = if cfg.always_on_top {
                                            cyber_btn_emerald(pal, cx)
                                        } else {
                                            glass_btn_style
                                        };
                                        Button::new("widget-pin-toggle")
                                            .custom(pin_style)
                                            .xsmall()
                                            .icon(Icon::new(AppIcon::Pin).size(px(12.0)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                {
                                                    let mut g = this.bridge.write();
                                                    g.config.always_on_top = next_pin;
                                                    g.pending_command = Some(
                                                        WidgetCommand::ToggleAlwaysOnTop(next_pin),
                                                    );
                                                }
                                                win32::configure_widget_window(
                                                    "WinInstallOptimizer Widget",
                                                    next_pin,
                                                    true,
                                                );
                                                cx.notify();
                                            }))
                                    })
                                    .child(
                                        Button::new("widget-close")
                                            .custom(glass_btn_style)
                                            .xsmall()
                                            .icon(IconName::Close)
                                            .on_click(cx.listener(|this, _, window, _cx| {
                                                this.bridge.write().pending_command =
                                                    Some(WidgetCommand::CloseWidget);
                                                window.remove_window();
                                            })),
                                    ),
                            ),
                    )
                    // Responsive Proportional Metrics Rows
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .gap(if cfg.compact_mode { px(6.0) } else { px(8.0) })
                            .children(grid_rows),
                    )
                    // Last RAM clean badge
                    .when_some(last_clean, |d, res| {
                        let msg = if res.freed_mb >= 0 {
                            format!("RAM liberada: {} MB ({})", res.freed_mb, res.timestamp)
                        } else {
                            format!(
                                "RAM optimizada ({} procs · {})",
                                res.trimmed_processes, res.timestamp
                            )
                        };
                        d.child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded(px(6.0))
                                .bg(pal.success.opacity(0.16))
                                .border_1()
                                .border_color(pal.success.opacity(0.4))
                                .text_xs()
                                .text_color(pal.success)
                                .truncate()
                                .child(msg),
                        )
                    })
                    // Action Buttons + Resize Corner Grip
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("widget-ram-opt")
                                    .custom(ram_btn_style)
                                    .xsmall()
                                    .flex_1()
                                    .icon(Icon::new(AppIcon::Zap).size(px(13.0)))
                                    .label(if is_cleaning {
                                        "..."
                                    } else if vp_w < 320.0 {
                                        "RAM"
                                    } else {
                                        "Optimizar RAM"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_ram_clean(cx);
                                    })),
                            )
                            .child(
                                Button::new("widget-open-app")
                                    .custom(glass_btn_style)
                                    .xsmall()
                                    .icon(Icon::new(AppIcon::AppWindow).size(px(13.0)))
                                    .label("App")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.bridge.write().pending_command =
                                            Some(WidgetCommand::OpenMainApp);
                                    })),
                            )
                            .child(
                                Button::new("widget-open-adv")
                                    .custom(glass_btn_style)
                                    .xsmall()
                                    .icon(Icon::new(AppIcon::Sliders).size(px(13.0)))
                                    .label(if vp_w < 320.0 { "Adv" } else { "Avanzado" })
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.bridge.write().pending_command =
                                            Some(WidgetCommand::OpenAdvancedOptimizer);
                                    })),
                            )
                            .child(
                                div()
                                    .id("widget-resize-corner")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(18.0))
                                    .cursor_nwse_resize()
                                    .text_color(pal.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, _| {
                                            this.resize_axis = Some(ResizeAxis::Corner);
                                        }),
                                    )
                                    .child(Icon::new(IconName::ResizeCorner).size(px(12.0))),
                            ),
                    ),
            )
            // Invisible Right & Bottom edge resize strips for smooth window resizing
            .child(
                div()
                    .id("widget-resize-right")
                    .absolute()
                    .top(px(28.0))
                    .right_0()
                    .bottom(px(18.0))
                    .w(px(5.0))
                    .cursor_ew_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| {
                            this.resize_axis = Some(ResizeAxis::Right);
                        }),
                    ),
            )
            .child(
                div()
                    .id("widget-resize-bottom")
                    .absolute()
                    .left(px(12.0))
                    .right(px(18.0))
                    .bottom_0()
                    .h(px(5.0))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| {
                            this.resize_axis = Some(ResizeAxis::Bottom);
                        }),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn widget_metric_card(
    title: &str,
    value: String,
    subtitle: String,
    icon: AppIcon,
    accent: gpui::Hsla,
    history: Vec<f32>,
    show_sparkline: bool,
    show_sub: bool,
    pal: crate::ui::Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(80.0))
        .h_full()
        .overflow_hidden()
        .p(px(7.0))
        .gap(px(3.0))
        .rounded(px(10.0))
        .bg(pal.surface_elevated.opacity(0.9))
        .border_1()
        .border_color(accent.opacity(0.35))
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
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(pal.text_muted)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(5.0))
                        .bg(accent.opacity(0.16))
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(accent)
                        .child(value),
                ),
        )
        .when(show_sub, |d| {
            d.child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(pal.text_muted)
                    .truncate()
                    .child(subtitle),
            )
        })
        .when(show_sparkline, |d| {
            d.child(
                div()
                    .flex_1()
                    .min_h(px(14.0))
                    .w_full()
                    .overflow_hidden()
                    .child(minimalist_area_chart_fill(
                        history,
                        accent,
                        pal.border.opacity(0.25),
                        false,
                        1.6,
                    )),
            )
        })
}
