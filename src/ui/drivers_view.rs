use crate::disk_cleaner;
use crate::icons::AppIcon;
use crate::models::format_bytes_human;
use crate::ui::app::WinOptApp;
use crate::ui::{Palette, cyber_btn_danger, cyber_btn_glass, palette};
use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::{Icon, IconName, Sizable};

/// Renders a futuristic PERFECT CIRCLE action button (`size x size`, `rounded_full`, double concentric glow ring)
/// with a centered Lucide SVG icon and clean label underneath.
#[allow(clippy::too_many_arguments)]
fn circular_orb_button(
    id: &'static str,
    diameter: f32,
    icon: AppIcon,
    icon_size: f32,
    label: &'static str,
    sublabel: &'static str,
    accent: Hsla,
    busy: bool,
    pal: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let inner_d = (diameter - 10.0).max(28.0);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_1p5()
        .flex_shrink_0()
        .child(
            div()
                .id(id)
                .w(px(diameter))
                .h(px(diameter))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(accent.opacity(if busy { 0.08 } else { 0.12 }))
                .border_2()
                .border_color(accent.opacity(if busy { 0.28 } else { 0.72 }))
                .hover(|s| s.bg(accent.opacity(0.24)).border_color(accent))
                .active(|s| s.bg(accent.opacity(0.36)))
                .on_click(on_click)
                .child(
                    div()
                        .w(px(inner_d))
                        .h(px(inner_d))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(accent.opacity(0.14))
                        .border_1()
                        .border_color(accent.opacity(0.38))
                        .child(
                            Icon::new(icon)
                                .size(px(icon_size))
                                .text_color(if busy { pal.text_muted } else { accent }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(pal.text)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(pal.text_muted)
                        .child(sublabel),
                ),
        )
}

/// Small perfect circular icon-only button for history item cards.
fn mini_circle_btn(
    id: (&'static str, usize),
    diameter: f32,
    icon: AppIcon,
    accent: Hsla,
    tooltip: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w(px(diameter))
        .h(px(diameter))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(accent.opacity(0.14))
        .border_1()
        .border_color(accent.opacity(0.58))
        .hover(|s| s.bg(accent.opacity(0.28)).border_color(accent))
        .active(|s| s.bg(accent.opacity(0.40)))
        .on_click(on_click)
        .child(Icon::new(icon).size(px(diameter * 0.44)).text_color(accent))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tooltip).build(window, cx)
        })
}

fn render_scrollbar(handle: &ScrollHandle, accent: Hsla, pal: Palette) -> impl IntoElement {
    let max_h = f32::from(handle.max_offset().height);
    let cur_y = (-f32::from(handle.offset().y)).clamp(0.0, max_h.max(0.0));
    let view_h = f32::from(handle.bounds().size.height).max(1.0);
    let total_h = (view_h + max_h).max(1.0);
    let thumb_ratio = (view_h / total_h).clamp(0.15, 1.0);
    let thumb_h = (view_h * thumb_ratio).max(24.0).min(view_h);
    let scroll_frac = if max_h > 0.5 { cur_y / max_h } else { 0.0 };
    let thumb_top = (scroll_frac * (view_h - thumb_h).max(0.0)).max(0.0);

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
                .bg(accent.opacity(0.85)),
        )
}

pub fn render_drivers_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let glass_btn = cyber_btn_glass(pal, cx);
    let danger_btn = cyber_btn_danger(pal, cx);

    let is_busy = app.drivers_is_busy;
    let status_msg = app.drivers_status_msg.clone();
    let backup_root = app
        .config
        .drivers
        .selected_backup_dir
        .clone()
        .unwrap_or_else(crate::drivers::default_driver_backup_root);
    let backup_root_open = backup_root.clone();
    let backup_root_str = backup_root.display().to_string();

    let query = app.drivers_search_input.read(cx).value().trim().to_lowercase();
    let all_drivers_count = app.installed_drivers.len();
    let filtered_drivers: Vec<_> = app
        .installed_drivers
        .iter()
        .filter(|d| {
            query.is_empty()
                || d.original_name.to_lowercase().contains(&query)
                || d.provider.to_lowercase().contains(&query)
                || d.class_name.to_lowercase().contains(&query)
                || d.published_name.to_lowercase().contains(&query)
                || d.version.to_lowercase().contains(&query)
        })
        .cloned()
        .collect();

    let history = app.config.drivers.history.clone();
    let logs = app.drivers_logs.clone();

    div()
        .id("drivers-root")
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .p_4()
        .gap_3()
        // 1. Header
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("Respaldo y Reinstalación Automática de Drivers"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(pal.accent_cpu.opacity(0.16))
                                        .border_1()
                                        .border_color(pal.accent_cpu.opacity(0.45))
                                        .text_xs()
                                        .text_color(pal.accent_cpu)
                                        .child(format!("{all_drivers_count} drivers · {} respaldos", history.len())),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Exporta controladores de terceros vía PnPUtil, conserva un historial persistente y reinstálalos en un clic tras formatear."),
                        ),
                )
                .when_some(status_msg, |d, msg| {
                    d.child(
                        div()
                            .max_w(px(380.0))
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(pal.surface)
                            .border_1()
                            .border_color(pal.accent_ram.opacity(0.45))
                            .text_xs()
                            .text_color(pal.accent_ram)
                            .truncate()
                            .child(msg),
                    )
                }),
        )
        // 2. Futuristic Circular Command Deck + Folder Selector
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_4()
                .px_5()
                .py_3()
                .rounded(px(16.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.accent_cpu.opacity(0.32))
                .flex_shrink_0()
                // Left: Selected Backup Path
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(240.0))
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(pal.text_muted)
                                .child(Icon::new(AppIcon::Package).size(px(13.0)).text_color(pal.accent_disk))
                                .child("CARPETA ACTIVA DE RESPALDO / RESTAURACIÓN"),
                        )
                        .child(
                            div()
                                .w_full()
                                .px_3()
                                .py_2()
                                .rounded(px(10.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.border)
                                .text_xs()
                                .text_color(pal.text)
                                .truncate()
                                .child(backup_root_str),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.text_muted)
                                .child("Elige tu carpeta destino para nuevos respaldos o importa un respaldo existente desde un USB / otro disco."),
                        ),
                )
                // Right: Perfect Circular Futuristic Orb Buttons
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap_4()
                        .flex_shrink_0()
                        .child(circular_orb_button(
                            "drv-orb-scan",
                            58.0,
                            AppIcon::RotateCcw,
                            21.0,
                            "Escanear",
                            "Drivers PC",
                            pal.accent_cpu,
                            is_busy,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.scan_installed_drivers(cx);
                            }),
                        ))
                        .child(circular_orb_button(
                            "drv-orb-folder",
                            58.0,
                            AppIcon::Package,
                            21.0,
                            "Carpeta",
                            "Elegir ruta",
                            pal.accent_disk,
                            false,
                            pal,
                            cx.listener(|this, _, window, cx| {
                                this.pick_driver_backup_folder(window, cx);
                            }),
                        ))
                        .child(circular_orb_button(
                            "drv-orb-backup",
                            74.0,
                            AppIcon::Download,
                            26.0,
                            "Respaldar",
                            "Exportar *",
                            pal.accent_ram,
                            is_busy,
                            pal,
                            cx.listener(|this, _, window, cx| {
                                this.start_driver_backup(window, cx);
                            }),
                        ))
                        .child(circular_orb_button(
                            "drv-orb-restore",
                            74.0,
                            AppIcon::Upload,
                            26.0,
                            "Reinstalar",
                            "Auto .inf",
                            pal.accent_gpu,
                            is_busy,
                            pal,
                            cx.listener(|this, _, window, cx| {
                                this.start_driver_restore_current(window, cx);
                            }),
                        ))
                        .child(circular_orb_button(
                            "drv-orb-open",
                            58.0,
                            AppIcon::AppWindow,
                            21.0,
                            "Abrir",
                            "Explorador",
                            pal.text_muted,
                            false,
                            pal,
                            move |_, _, _| {
                                let _ = std::fs::create_dir_all(&backup_root_open);
                                disk_cleaner::open_folder_in_explorer(&backup_root_open);
                            },
                        )),
                ),
        )
        // 3. Main Split: Left = Installed Drivers, Right = Backup History + Live Log
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .gap_3()
                // Left: Installed Drivers List
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(330.0))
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
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(pal.text_muted)
                                        .child(Icon::new(AppIcon::Cpu).size(px(13.0)).text_color(pal.accent_cpu))
                                        .child(format!(
                                            "CONTROLADORES INSTALADOS ({})",
                                            filtered_drivers.len()
                                        )),
                                )
                                .child(
                                    div()
                                        .w(px(210.0))
                                        .child(Input::new(&app.drivers_search_input).cleanable(true)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_1()
                                .min_h_0()
                                .min_w_0()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("drivers-list-scroll")
                                        .track_scroll(&app.drivers_list_scroll)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_h_0()
                                        .min_w_0()
                                        .overflow_y_scroll()
                                        .gap_1p5()
                                        .pr_1()
                                        .when(filtered_drivers.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .p_4()
                                                    .rounded(px(10.0))
                                                    .bg(pal.surface_elevated)
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child(if all_drivers_count == 0 {
                                                        "Pulsa el botón circular 'Escanear' para listar todos los controladores de terceros instalados en este equipo."
                                                    } else {
                                                        "No hay controladores que coincidan con tu búsqueda."
                                                    }),
                                            )
                                        })
                                        .children(filtered_drivers.into_iter().enumerate().map(
                                            |(idx, drv)| {
                                                let class_col = match drv.class_name.to_lowercase().as_str() {
                                                    c if c.contains("display") || c.contains("pantalla") => pal.accent_gpu,
                                                    c if c.contains("net") || c.contains("red") => pal.accent_cpu,
                                                    c if c.contains("media") || c.contains("sound") || c.contains("audio") => pal.accent_ram,
                                                    c if c.contains("usb") || c.contains("storage") || c.contains("hdc") => pal.accent_disk,
                                                    _ => pal.accent_cpu,
                                                };
                                                div()
                                                    .id(("drv-row", idx))
                                                    .w_full()
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.0))
                                                    .bg(pal.surface_elevated)
                                                    .border_1()
                                                    .border_color(pal.border.opacity(0.75))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .gap_0p5()
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .min_w_0()
                                                                    .child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .px_1p5()
                                                                            .py_0p5()
                                                                            .rounded(px(4.0))
                                                                            .bg(class_col.opacity(0.16))
                                                                            .text_size(px(9.5))
                                                                            .font_weight(gpui::FontWeight::BOLD)
                                                                            .text_color(class_col)
                                                                            .child(drv.class_name),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .text_xs()
                                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                            .truncate()
                                                                            .child(drv.original_name),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.5))
                                                                    .text_color(pal.text_muted)
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "{} · {}",
                                                                        if drv.provider.is_empty() {
                                                                            "Proveedor OEM"
                                                                        } else {
                                                                            &drv.provider
                                                                        },
                                                                        drv.published_name
                                                                    )),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .items_end()
                                                            .flex_shrink_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(pal.text)
                                                                    .child(if drv.version.is_empty() {
                                                                        "—".to_string()
                                                                    } else {
                                                                        drv.version
                                                                    }),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.0))
                                                                    .text_color(pal.text_muted)
                                                                    .child(drv.date),
                                                            ),
                                                    )
                                            },
                                        )),
                                )
                                .child(render_scrollbar(
                                    &app.drivers_list_scroll,
                                    pal.accent_cpu,
                                    pal,
                                )),
                        ),
                )
                // Right: Backup History + Live Log
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(360.0))
                        .min_w(px(280.0))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .gap_3()
                        // History Card
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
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
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.text_muted)
                                                .child(
                                                    Icon::new(AppIcon::Clock)
                                                        .size(px(13.0))
                                                        .text_color(pal.accent_ram),
                                                )
                                                .child(format!(
                                                    "HISTORIAL DE RESPALDOS ({})",
                                                    history.len()
                                                )),
                                        )
                                        .child(
                                            Button::new("import-drv-backup")
                                                .custom(glass_btn)
                                                .xsmall()
                                                .icon(IconName::FolderOpen)
                                                .label("Importar")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.import_driver_backup_to_history(
                                                        window, cx,
                                                    );
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("drivers-history-scroll")
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_y_scroll()
                                        .gap_2()
                                        .when(history.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .p_3()
                                                    .rounded(px(9.0))
                                                    .bg(pal.surface_elevated)
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child("No hay respaldos registrados todavía. Pulsa el botón circular 'Respaldar' para crear tu primera copia de seguridad de drivers."),
                                            )
                                        })
                                        .children(history.into_iter().enumerate().map(
                                            |(h_idx, rec)| {
                                                let dir_restore = rec.backup_dir.clone();
                                                let dir_open = rec.backup_dir.clone();
                                                let id_del = rec.id.clone();
                                                let dir_str = rec.backup_dir.display().to_string();
                                                let exists = rec.backup_dir.is_dir();

                                                div()
                                                    .id(("drv-hist-card", h_idx))
                                                    .w_full()
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1p5()
                                                    .p_2p5()
                                                    .rounded(px(10.0))
                                                    .bg(pal.surface_elevated)
                                                    .border_1()
                                                    .border_color(if exists {
                                                        pal.accent_ram.opacity(0.36)
                                                    } else {
                                                        pal.danger.opacity(0.36)
                                                    })
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_col()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .child(
                                                                        div()
                                                                            .text_xs()
                                                                            .font_weight(
                                                                                gpui::FontWeight::BOLD,
                                                                            )
                                                                            .truncate()
                                                                            .child(rec.label),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(10.5))
                                                                            .text_color(
                                                                                pal.accent_ram,
                                                                            )
                                                                            .child(format!(
                                                                                "{} · {} drivers · {}",
                                                                                rec.timestamp,
                                                                                rec.driver_count,
                                                                                format_bytes_human(
                                                                                    rec.total_size_bytes
                                                                                )
                                                                            )),
                                                                    ),
                                                            )
                                                            // Perfect mini circular action buttons
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .flex_shrink_0()
                                                                    .child(mini_circle_btn(
                                                                        ("hist-rest", h_idx),
                                                                        30.0,
                                                                        AppIcon::Upload,
                                                                        pal.accent_gpu,
                                                                        "Reinstalar desde este respaldo",
                                                                        cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  window,
                                                                                  cx| {
                                                                                this.start_driver_restore_dir(
                                                                                    dir_restore
                                                                                        .clone(),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        ),
                                                                    ))
                                                                    .child(mini_circle_btn(
                                                                        ("hist-open", h_idx),
                                                                        30.0,
                                                                        AppIcon::AppWindow,
                                                                        pal.accent_cpu,
                                                                        "Abrir carpeta",
                                                                        move |_, _, _| {
                                                                            disk_cleaner::open_folder_in_explorer(&dir_open);
                                                                        },
                                                                    ))
                                                                    .child(mini_circle_btn(
                                                                        ("hist-del", h_idx),
                                                                        30.0,
                                                                        AppIcon::Trash2,
                                                                        pal.danger,
                                                                        "Quitar del historial",
                                                                        cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  _,
                                                                                  cx| {
                                                                                this.remove_driver_history_entry(&id_del, cx);
                                                                            },
                                                                        ),
                                                                    )),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(10.0))
                                                            .text_color(if exists {
                                                                pal.text_muted
                                                            } else {
                                                                pal.danger
                                                            })
                                                            .truncate()
                                                            .child(if exists {
                                                                dir_str
                                                            } else {
                                                                format!("No encontrada: {dir_str}")
                                                            }),
                                                    )
                                            },
                                        )),
                                ),
                        )
                        // Compact Live Console Log
                        .when(!logs.is_empty(), |col| {
                            col.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .h(px(130.0))
                                    .flex_shrink_0()
                                    .p_2p5()
                                    .gap_1()
                                    .rounded(px(12.0))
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
                                                    .text_size(px(10.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(pal.text_muted)
                                                    .child("REGISTRO EN VIVO (PNPUTIL)"),
                                            )
                                            .child(
                                                Button::new("clear-drv-log")
                                                    .custom(danger_btn)
                                                    .xsmall()
                                                    .label("Limpiar")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.drivers_logs.clear();
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("drv-log-scroll")
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_y_scroll()
                                            .gap_0p5()
                                            .children(logs.into_iter().rev().take(25).map(|line| {
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(pal.text_muted)
                                                    .truncate()
                                                    .child(line)
                                            })),
                                    ),
                            )
                        }),
                ),
        )
}
