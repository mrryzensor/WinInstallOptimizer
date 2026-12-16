use crate::disk_cleaner;
use crate::icons::AppIcon;
use crate::models::{DiskCleanerSubTab, JunkCategoryId, format_bytes_human};
use crate::ui::app::WinOptApp;
use crate::ui::{
    Palette, cyber_btn_danger, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary,
    cyber_btn_warning, palette,
};
use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::{Icon, IconName, Sizable};

fn junk_icon(id: JunkCategoryId, pal: Palette) -> (AppIcon, Hsla) {
    match id {
        JunkCategoryId::UserTemp | JunkCategoryId::WindowsTemp => (AppIcon::Trash2, pal.accent_disk),
        JunkCategoryId::WindowsUpdateCache => (AppIcon::Package, pal.accent_cpu),
        JunkCategoryId::DirectXShaderCache => (AppIcon::Gpu, pal.accent_gpu),
        JunkCategoryId::CrashReportsWer => (AppIcon::Activity, pal.danger),
        JunkCategoryId::BrowserCaches | JunkCategoryId::ThumbnailsAndInetCache => {
            (AppIcon::Cloud, pal.accent_cpu)
        }
        JunkCategoryId::AgedPrefetchAndLogs => (AppIcon::Clock, pal.warning),
        JunkCategoryId::RecycleBin => (AppIcon::Trash2, pal.accent_ram),
    }
}

fn render_custom_scrollbar(handle: &ScrollHandle, pal: Palette) -> impl IntoElement {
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
                .bg(pal.accent_disk.opacity(0.85)),
        )
}

pub fn render_disk_cleaner_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);
    let danger_btn = cyber_btn_danger(pal, cx);

    let sub_tab = app.disk_sub_tab;
    let is_busy = app.disk_is_busy;
    let status_msg = app.disk_status_msg.clone();
    let drives = app.disk_volumes.clone();
    let target_root = app.disk_scan_root.clone();

    div()
        .id("disk-cleaner-root")
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .p_4()
        .gap_3()
        // 1. Header + Mounted Drives Capacity Cards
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
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("Centro de Limpieza de Disco y Analizador de Espacio"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Elimina temporales y caché, localiza archivos gigantes, detecta duplicados exactos y libera gigabytes del sistema."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when_some(status_msg, |d, msg| {
                            d.child(
                                div()
                                    .max_w(px(360.0))
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(7.0))
                                    .bg(pal.surface)
                                    .border_1()
                                    .border_color(pal.accent_disk.opacity(0.45))
                                    .text_xs()
                                    .text_color(pal.accent_disk)
                                    .truncate()
                                    .child(msg),
                            )
                        })
                        .when(is_busy, |d| {
                            d.child(
                                Button::new("cancel-disk-op")
                                    .custom(danger_btn)
                                    .small()
                                    .icon(IconName::Close)
                                    .label("Detener")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_disk_cleaner_op(cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("refresh-drives-btn")
                                .custom(glass_btn)
                                .small()
                                .icon(Icon::new(AppIcon::RotateCcw).size(px(13.0)))
                                .label("Unidades")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_disk_volumes(cx);
                                })),
                        ),
                ),
        )
        // Mounted Drives Strip
        .when(!drives.is_empty(), |root| {
            root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .flex_shrink_0()
                    .children(drives.into_iter().enumerate().map(|(d_idx, vol)| {
                        let vol_path = std::path::PathBuf::from(&vol.root);
                        let is_sel = target_root == vol_path;
                        let bar_col = if vol.used_percent >= 88.0 {
                            pal.danger
                        } else if vol.used_percent >= 75.0 {
                            pal.accent_disk
                        } else {
                            pal.accent_ram
                        };
                        let pct_clamped = (vol.used_percent / 100.0).clamp(0.02, 1.0);

                        div()
                            .id(("drive-vol-card", d_idx))
                            .flex()
                            .flex_1()
                            .min_w(px(180.0))
                            .flex_col()
                            .gap_1p5()
                            .px_3()
                            .py_2()
                            .rounded(px(11.0))
                            .cursor_pointer()
                            .bg(if is_sel {
                                pal.accent_disk.opacity(0.12)
                            } else {
                                pal.surface
                            })
                            .border_1()
                            .border_color(if is_sel {
                                pal.accent_disk.opacity(0.60)
                            } else {
                                pal.border
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.disk_scan_root = vol_path.clone();
                                cx.notify();
                            }))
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
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                Icon::new(AppIcon::HardDrive)
                                                    .size(px(14.0))
                                                    .text_color(bar_col),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .child(format!("Unidad {}", vol.root)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(bar_col)
                                            .child(format!(
                                                "{:.1}% · Libre {}",
                                                vol.used_percent,
                                                format_bytes_human(vol.free_bytes)
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(5.0))
                                    .rounded_full()
                                    .bg(pal.surface_elevated)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(pct_clamped))
                                            .rounded_full()
                                            .bg(bar_col),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(pal.text_muted)
                                    .child(format!(
                                        "{} usados de {}",
                                        format_bytes_human(vol.used_bytes),
                                        format_bytes_human(vol.total_bytes)
                                    )),
                            )
                    })),
            )
        })
        // 2. Sub-Tab Navigation Bar
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .children(
                    [
                        (DiskCleanerSubTab::QuickJunk, AppIcon::Trash2),
                        (DiskCleanerSubTab::LargeFiles, AppIcon::HardDrive),
                        (DiskCleanerSubTab::Duplicates, AppIcon::Layers),
                        (DiskCleanerSubTab::SystemTools, AppIcon::Wrench),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(idx, (tab, icon))| {
                        let active = sub_tab == tab;
                        let b = Button::new(("disk-subtab", idx))
                            .small()
                            .icon(Icon::new(icon).size(px(14.0)))
                            .label(tab.label());
                        let b = if active {
                            b.custom(primary_btn)
                        } else {
                            b.custom(glass_btn)
                        };
                        b.on_click(cx.listener(move |this, _, _, cx| {
                            this.set_disk_sub_tab(tab, cx);
                        }))
                    }),
                ),
        )
        // 3. Active Sub-Tab Body
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(match sub_tab {
                    DiskCleanerSubTab::QuickJunk => {
                        render_junk_subtab(app, pal, primary_btn, emerald_btn, glass_btn, cx)
                            .into_any_element()
                    }
                    DiskCleanerSubTab::LargeFiles => render_large_files_subtab(
                        app,
                        pal,
                        primary_btn,
                        glass_btn,
                        danger_btn,
                        cx,
                    )
                    .into_any_element(),
                    DiskCleanerSubTab::Duplicates => render_duplicates_subtab(
                        app,
                        pal,
                        primary_btn,
                        emerald_btn,
                        glass_btn,
                        danger_btn,
                        cx,
                    )
                    .into_any_element(),
                    DiskCleanerSubTab::SystemTools => {
                        render_system_tools_subtab(app, pal, primary_btn, glass_btn, cx)
                            .into_any_element()
                    }
                }),
        )
}

fn render_junk_subtab(
    app: &mut WinOptApp,
    pal: Palette,
    primary_btn: gpui_component::button::ButtonCustomVariant,
    emerald_btn: gpui_component::button::ButtonCustomVariant,
    glass_btn: gpui_component::button::ButtonCustomVariant,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let items = app.disk_junk_items.clone();
    let selected_bytes: u64 = items
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.size_bytes)
        .sum();
    let selected_files: usize = items
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.file_count)
        .sum();
    let any_scanned = items.iter().any(|i| i.scanned);
    let is_busy = app.disk_is_busy;

    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .gap_2p5()
        .p_3()
        .rounded(px(14.0))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.border)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .px_3()
                                .py_1p5()
                                .rounded(px(9.0))
                                .bg(pal.accent_disk.opacity(0.14))
                                .border_1()
                                .border_color(pal.accent_disk.opacity(0.45))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(pal.accent_disk)
                                        .child(if any_scanned {
                                            format!(
                                                "Recuperable seleccionado: {} ({} archivos)",
                                                format_bytes_human(selected_bytes),
                                                selected_files
                                            )
                                        } else {
                                            "Pulsa 'Analizar Basura' para calcular el espacio recuperable"
                                                .to_string()
                                        }),
                                ),
                        )
                        .child(
                            Button::new("junk-sel-safe")
                                .custom(glass_btn)
                                .xsmall()
                                .label("Selección segura")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    for it in &mut this.disk_junk_items {
                                        it.selected = it.id.default_selected();
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("junk-sel-all")
                                .custom(glass_btn)
                                .xsmall()
                                .label("Marcar todo")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    for it in &mut this.disk_junk_items {
                                        it.selected = true;
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("scan-junk-btn")
                                .custom(primary_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Activity).size(px(14.0)))
                                .label(if is_busy {
                                    "Procesando..."
                                } else {
                                    "Analizar Basura"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_disk_junk_scan(cx);
                                })),
                        )
                        .child(
                            Button::new("clean-junk-btn")
                                .custom(emerald_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Sparkles).size(px(14.0)))
                                .label("Limpiar Seleccionados")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_disk_junk_clean(cx);
                                })),
                        ),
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
                        .id("junk-categories-scroll")
                        .track_scroll(&app.disk_junk_scroll)
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .gap_2()
                        .pr_1()
                        .children(items.into_iter().enumerate().map(|(idx, item)| {
                            let (icon, accent) = junk_icon(item.id, pal);
                            div()
                                .id(("junk-cat-row", idx))
                                .w_full()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .p_3()
                                .rounded(px(10.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(if item.selected {
                                    accent.opacity(0.42)
                                } else {
                                    pal.border.opacity(0.75)
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            Checkbox::new(("chk-junk", idx))
                                                .checked(item.selected)
                                                .on_click(cx.listener(move |this, next, _, cx| {
                                                    if let Some(it) =
                                                        this.disk_junk_items.get_mut(idx)
                                                    {
                                                        it.selected = *next;
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .size(px(30.0))
                                                .rounded(px(8.0))
                                                .flex_shrink_0()
                                                .bg(accent.opacity(0.18))
                                                .child(
                                                    Icon::new(icon).size(px(15.0)).text_color(accent),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .truncate()
                                                        .child(item.id.title()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(pal.text_muted)
                                                        .truncate()
                                                        .child(item.id.description()),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.text_muted)
                                                .child(if item.scanned {
                                                    format!("{} arch.", item.file_count)
                                                } else {
                                                    "Sin escanear".to_string()
                                                }),
                                        )
                                        .child(
                                            div()
                                                .px_2p5()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(pal.surface)
                                                .border_1()
                                                .border_color(if item.size_bytes > 0 {
                                                    accent.opacity(0.5)
                                                } else {
                                                    pal.border
                                                })
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(if item.size_bytes > 0 {
                                                    accent
                                                } else {
                                                    pal.text_muted
                                                })
                                                .child(if item.scanned {
                                                    format_bytes_human(item.size_bytes)
                                                } else {
                                                    "—".to_string()
                                                }),
                                        ),
                                )
                        })),
                )
                .child(render_custom_scrollbar(&app.disk_junk_scroll, pal)),
        )
}

fn render_large_files_subtab(
    app: &mut WinOptApp,
    pal: Palette,
    primary_btn: gpui_component::button::ButtonCustomVariant,
    glass_btn: gpui_component::button::ButtonCustomVariant,
    danger_btn: gpui_component::button::ButtonCustomVariant,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let min_mb = app.disk_large_min_mb;
    let root_disp = app.disk_scan_root.display().to_string();
    let total_count = app.disk_large_files.len();
    let limit = app.disk_visible_large_limit.min(total_count);
    let visible_slice: Vec<_> = app
        .disk_large_files
        .iter()
        .take(limit)
        .cloned()
        .enumerate()
        .collect();
    let max_file_size = app
        .disk_large_files
        .first()
        .map(|f| f.size_bytes.max(1))
        .unwrap_or(1);

    let selected_count = app.disk_large_files.iter().filter(|f| f.selected).count();
    let selected_bytes: u64 = app
        .disk_large_files
        .iter()
        .filter(|f| f.selected)
        .map(|f| f.size_bytes)
        .sum();

    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .gap_2p5()
        .p_3()
        .rounded(px(14.0))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.border)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2p5()
                                .py_1()
                                .rounded(px(7.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.border)
                                .text_xs()
                                .text_color(pal.text)
                                .child(format!("Ruta: {root_disp}")),
                        )
                        .child(
                            Button::new("pick-large-dir")
                                .custom(glass_btn)
                                .xsmall()
                                .icon(IconName::FolderOpen)
                                .label("Elegir carpeta")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_disk_scan_folder(false, cx);
                                })),
                        )
                        .children([50u64, 100, 250, 500, 1024].into_iter().map(|mb| {
                            let sel = min_mb == mb;
                            let lbl = if mb >= 1024 {
                                format!("≥ {} GB", mb / 1024)
                            } else {
                                format!("≥ {mb} MB")
                            };
                            let b = Button::new(("lf-min", mb as usize)).xsmall().label(lbl);
                            let b = if sel {
                                b.custom(primary_btn)
                            } else {
                                b.custom(glass_btn)
                            };
                            b.on_click(cx.listener(move |this, _, _, cx| {
                                this.disk_large_min_mb = mb;
                                cx.notify();
                            }))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(selected_count > 0, |d| {
                            d.child(
                                Button::new("del-large-sel")
                                    .custom(danger_btn)
                                    .small()
                                    .icon(Icon::new(AppIcon::Trash2).size(px(13.0)))
                                    .label(format!(
                                        "Eliminar {selected_count} ({})",
                                        format_bytes_human(selected_bytes)
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.delete_selected_large_files(window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("run-large-scan")
                                .custom(primary_btn)
                                .small()
                                .icon(Icon::new(AppIcon::HardDrive).size(px(14.0)))
                                .label("Buscar Archivos Grandes")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_disk_large_files_scan(cx);
                                })),
                        ),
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
                        .id("large-files-scroll")
                        .track_scroll(&app.disk_large_scroll)
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .gap_1p5()
                        .pr_1()
                        .when(total_count == 0, |d| {
                            d.child(
                                div()
                                    .p_4()
                                    .rounded(px(10.0))
                                    .bg(pal.surface_elevated)
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child("Selecciona una unidad arriba (o una carpeta específica), elige el tamaño mínimo y pulsa 'Buscar Archivos Grandes'."),
                            )
                        })
                        .children(visible_slice.into_iter().map(|(idx, entry)| {
                            let ratio =
                                ((entry.size_bytes as f64 / max_file_size as f64) as f32).clamp(0.04, 1.0);
                            let path_reveal = entry.path.clone();
                            let parent_str = entry
                                .path
                                .parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default();

                            div()
                                .id(("lf-row", idx))
                                .w_full()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .px_3()
                                .py_2()
                                .rounded(px(9.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(if entry.selected {
                                    pal.danger.opacity(0.55)
                                } else {
                                    pal.border.opacity(0.75)
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            Checkbox::new(("chk-lf", idx))
                                                .checked(entry.selected)
                                                .on_click(cx.listener(move |this, next, _, cx| {
                                                    if let Some(f) =
                                                        this.disk_large_files.get_mut(idx)
                                                    {
                                                        f.selected = *next;
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(5.0))
                                                .bg(pal.accent_disk.opacity(0.16))
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.accent_disk)
                                                .child(entry.ext),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .truncate()
                                                        .child(entry.name),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .text_color(pal.text_muted)
                                                        .truncate()
                                                        .child(format!(
                                                            "{parent_str} · {}",
                                                            entry.modified_display
                                                        )),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .w(px(70.0))
                                                .h(px(5.0))
                                                .rounded_full()
                                                .bg(pal.surface)
                                                .overflow_hidden()
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(gpui::relative(ratio))
                                                        .rounded_full()
                                                        .bg(pal.accent_disk),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .w(px(74.0))
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.accent_disk)
                                                .child(format_bytes_human(entry.size_bytes)),
                                        )
                                        .child(
                                            Button::new(("rev-lf", idx))
                                                .custom(glass_btn)
                                                .xsmall()
                                                .icon(IconName::FolderOpen)
                                                .label("Ver")
                                                .on_click(move |_, _, _| {
                                                    disk_cleaner::reveal_in_explorer(&path_reveal);
                                                }),
                                        ),
                                )
                        })),
                )
                .child(render_custom_scrollbar(&app.disk_large_scroll, pal)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_duplicates_subtab(
    app: &mut WinOptApp,
    pal: Palette,
    primary_btn: gpui_component::button::ButtonCustomVariant,
    emerald_btn: gpui_component::button::ButtonCustomVariant,
    glass_btn: gpui_component::button::ButtonCustomVariant,
    danger_btn: gpui_component::button::ButtonCustomVariant,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let min_mb = app.disk_dup_min_mb;
    let groups = app.disk_duplicates.clone();
    let scope_label = if app.disk_dup_custom_roots.is_empty() {
        "Perfil de Usuario (Descargas, Documentos, Imágenes, Videos, Escritorio)".to_string()
    } else {
        app.disk_dup_custom_roots
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("; ")
    };

    let mut sel_copies = 0usize;
    let mut sel_bytes = 0u64;
    for g in &groups {
        for it in &g.items {
            if it.selected {
                sel_copies += 1;
                sel_bytes += g.size_bytes;
            }
        }
    }

    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .gap_2p5()
        .p_3()
        .rounded(px(14.0))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.border)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .max_w(px(290.0))
                                .px_2p5()
                                .py_1()
                                .rounded(px(7.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.border)
                                .text_xs()
                                .truncate()
                                .child(scope_label),
                        )
                        .child(
                            Button::new("dup-user-scope")
                                .custom(if app.disk_dup_custom_roots.is_empty() {
                                    primary_btn
                                } else {
                                    glass_btn
                                })
                                .xsmall()
                                .label("Carpetas Usuario")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.disk_dup_custom_roots.clear();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("dup-pick-dir")
                                .custom(glass_btn)
                                .xsmall()
                                .icon(IconName::FolderOpen)
                                .label("Elegir carpeta")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_disk_scan_folder(true, cx);
                                })),
                        )
                        .children([1u64, 5, 10, 50].into_iter().map(|mb| {
                            let sel = min_mb == mb;
                            let b = Button::new(("dup-min", mb as usize))
                                .xsmall()
                                .label(format!("≥ {mb} MB"));
                            let b = if sel {
                                b.custom(primary_btn)
                            } else {
                                b.custom(glass_btn)
                            };
                            b.on_click(cx.listener(move |this, _, _, cx| {
                                this.disk_dup_min_mb = mb;
                                cx.notify();
                            }))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(!groups.is_empty(), |d| {
                            d.child(
                                Button::new("auto-mark-dups")
                                    .custom(emerald_btn)
                                    .xsmall()
                                    .label("Marcar copias")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        for g in &mut this.disk_duplicates {
                                            for (idx, it) in g.items.iter_mut().enumerate() {
                                                it.selected = idx > 0;
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                        })
                        .when(sel_copies > 0, |d| {
                            d.child(
                                Button::new("del-dups-btn")
                                    .custom(danger_btn)
                                    .small()
                                    .icon(Icon::new(AppIcon::Trash2).size(px(13.0)))
                                    .label(format!(
                                        "Eliminar {sel_copies} ({})",
                                        format_bytes_human(sel_bytes)
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.delete_selected_duplicates(window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("scan-dups-btn")
                                .custom(primary_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Layers).size(px(14.0)))
                                .label("Buscar Duplicados")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_disk_duplicates_scan(cx);
                                })),
                        ),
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
                        .id("duplicates-scroll")
                        .track_scroll(&app.disk_dup_scroll)
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .gap_2()
                        .pr_1()
                        .when(groups.is_empty(), |d| {
                            d.child(
                                div()
                                    .p_4()
                                    .rounded(px(10.0))
                                    .bg(pal.surface_elevated)
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child("El motor en 3 fases (Tamaño -> Huella rápida 16 KB -> Hash 128-bit completo) detecta copias 100% idénticas conservando siempre el archivo original."),
                            )
                        })
                        .children(groups.into_iter().enumerate().map(|(g_idx, grp)| {
                            let wasted =
                                grp.size_bytes.saturating_mul((grp.items.len() - 1) as u64);
                            div()
                                .id(("dup-grp", g_idx))
                                .w_full()
                                .flex_shrink_0()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .p_3()
                                .rounded(px(11.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.accent_gpu.opacity(0.38))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .truncate()
                                                .child(format!(
                                                    "{} ({} copias idénticas · {} c/u · #{})",
                                                    grp.file_name,
                                                    grp.items.len(),
                                                    format_bytes_human(grp.size_bytes),
                                                    &grp.hash_hex[..8.min(grp.hash_hex.len())]
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(5.0))
                                                .bg(pal.accent_ram.opacity(0.16))
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.accent_ram)
                                                .child(format!(
                                                    "Recuperable: {}",
                                                    format_bytes_human(wasted)
                                                )),
                                        ),
                                )
                                .children(grp.items.into_iter().enumerate().map(|(i_idx, item)| {
                                    let p_rev = item.path.clone();
                                    let p_str = item.path.display().to_string();
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(7.0))
                                        .bg(pal.surface)
                                        .child(
                                            div()
                                                .flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Checkbox::new((
                                                        "chk-dup",
                                                        g_idx * 1000 + i_idx,
                                                    ))
                                                    .checked(item.selected)
                                                    .on_click(cx.listener(
                                                        move |this, next, _, cx| {
                                                            if let Some(g) = this
                                                                .disk_duplicates
                                                                .get_mut(g_idx)
                                                                && let Some(it) =
                                                                    g.items.get_mut(i_idx)
                                                            {
                                                                it.selected = *next;
                                                            }
                                                            cx.notify();
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded(px(4.0))
                                                        .bg(if item.is_original {
                                                            pal.accent_ram.opacity(0.16)
                                                        } else {
                                                            pal.warning.opacity(0.16)
                                                        })
                                                        .text_size(px(9.5))
                                                        .text_color(if item.is_original {
                                                            pal.accent_ram
                                                        } else {
                                                            pal.warning
                                                        })
                                                        .child(if item.is_original {
                                                            "ORIGINAL"
                                                        } else {
                                                            "COPIA"
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(11.0))
                                                        .text_color(pal.text)
                                                        .truncate()
                                                        .child(p_str),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .text_color(pal.text_muted)
                                                        .child(item.modified_display),
                                                )
                                                .child(
                                                    Button::new((
                                                        "rev-dup",
                                                        g_idx * 1000 + i_idx,
                                                    ))
                                                    .custom(glass_btn)
                                                    .xsmall()
                                                    .label("Ver")
                                                    .on_click(move |_, _, _| {
                                                        disk_cleaner::reveal_in_explorer(&p_rev);
                                                    }),
                                                ),
                                        )
                                }))
                        })),
                )
                .child(render_custom_scrollbar(&app.disk_dup_scroll, pal)),
        )
}

fn render_system_tools_subtab(
    app: &mut WinOptApp,
    pal: Palette,
    primary_btn: gpui_component::button::ButtonCustomVariant,
    glass_btn: gpui_component::button::ButtonCustomVariant,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let hiber_bytes = app.disk_hiberfil_bytes;
    let hotspots = app.disk_hotspots.clone();
    let max_hot = hotspots
        .first()
        .map(|h| h.size_bytes.max(1))
        .unwrap_or(1);

    div()
        .flex()
        .size_full()
        .min_h_0()
        .min_w_0()
        .gap_3()
        // Left: System Space Reclamation Actions
        .child(
            div()
                .id("sys-space-tools-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(320.0))
                .h_full()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .gap_2p5()
                .rounded(px(14.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(pal.text_muted)
                        .child("HERRAMIENTAS AVANZADAS DE RECUPERACIÓN DE ESPACIO (ADMIN)"),
                )
                // Tool 1: Hibernation file
                .child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(11.0))
                        .bg(pal.surface_elevated)
                        .border_1()
                        .border_color(pal.border)
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("Archivo de Hibernación (C:\\hiberfil.sys)"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(5.0))
                                        .bg(pal.accent_disk.opacity(0.16))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(pal.accent_disk)
                                        .child(if hiber_bytes > 0 {
                                            format!("Ocupa {}", format_bytes_human(hiber_bytes))
                                        } else {
                                            "0 B (Inactivo)".to_string()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.text_muted)
                                .child("En PCs con 32–64 GB de RAM, hiberfil.sys consume entre 12 y 26 GB. Puedes reducirlo a la mitad conservando Inicio Rápido o desactivarlo por completo."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    Button::new("tool-hiber-red")
                                        .custom(primary_btn)
                                        .xsmall()
                                        .label("Reducir 50% (Inicio Rápido)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_disk_space_tool("hiber_reduced", cx);
                                        })),
                                )
                                .child(
                                    Button::new("tool-hiber-off")
                                        .custom(glass_btn)
                                        .xsmall()
                                        .label("Desactivar y liberar 100%")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_disk_space_tool("hiber_off", cx);
                                        })),
                                )
                                .child(
                                    Button::new("tool-hiber-on")
                                        .custom(glass_btn)
                                        .xsmall()
                                        .label("Restaurar")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_disk_space_tool("hiber_on", cx);
                                        })),
                                ),
                        ),
                )
                // Tool 2: WinSxS Component Store
                .child(space_tool_card(
                    "tool-winsxs",
                    "Limpiar Almacén de Actualizaciones Antiguas (WinSxS)",
                    "Ejecuta DISM /StartComponentCleanup para purgar versiones sustituidas de parches de Windows.",
                    "Optimizar WinSxS",
                    primary_btn,
                    pal,
                    cx.listener(|this, _, _, cx| {
                        this.run_disk_space_tool("winsxs", cx);
                    }),
                ))
                // Tool 3: CompactOS
                .child(space_tool_card(
                    "tool-compactos",
                    "Compresión Transparente del Sistema (CompactOS)",
                    "Comprime binarios de solo lectura de Windows recuperando ~2 a 4 GB sin impacto en NVMe/SSD modernos.",
                    "Aplicar CompactOS",
                    glass_btn,
                    pal,
                    cx.listener(|this, _, _, cx| {
                        this.run_disk_space_tool("compact_os", cx);
                    }),
                ))
                // Tool 4: Empty Recycle Bin
                .child(space_tool_card(
                    "tool-recycle",
                    "Vaciar Papelera de Reciclaje en Todas las Unidades",
                    "Libera inmediatamente el espacio retenido en $Recycle.Bin sin cuadros de diálogo.",
                    "Vaciar Papelera",
                    glass_btn,
                    pal,
                    cx.listener(|this, _, _, cx| {
                        this.run_disk_space_tool("recycle", cx);
                    }),
                )),
        )
        // Right: User & Dev Folder Space Hotspots
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(330.0))
                .min_w(px(260.0))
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
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(pal.text_muted)
                                .child("MAPA DE CARPETAS PESADAS"),
                        )
                        .child(
                            Button::new("scan-hotspots-btn")
                                .custom(primary_btn)
                                .xsmall()
                                .icon(Icon::new(AppIcon::RotateCcw).size(px(11.0)))
                                .label("Analizar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.scan_disk_hotspots(cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .id("hotspots-scroll")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .gap_2()
                        .when(hotspots.is_empty(), |d| {
                            d.child(
                                div()
                                    .p_3()
                                    .rounded(px(9.0))
                                    .bg(pal.surface_elevated)
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child("Pulsa 'Analizar' para calcular qué carpetas del usuario y cachés de desarrollo (Downloads, Temp, .cargo, npm, Docker, AppData) ocupan más espacio."),
                            )
                        })
                        .children(hotspots.into_iter().enumerate().map(|(h_idx, hs)| {
                            let ratio =
                                ((hs.size_bytes as f64 / max_hot as f64) as f32).clamp(0.05, 1.0);
                            let p_open = hs.path.clone();
                            div()
                                .id(("hotspot-row", h_idx))
                                .w_full()
                                .flex_shrink_0()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .p_2p5()
                                .rounded(px(9.0))
                                .bg(pal.surface_elevated)
                                .border_1()
                                .border_color(pal.border)
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .truncate()
                                                .child(hs.label),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(pal.accent_disk)
                                                        .child(format_bytes_human(hs.size_bytes)),
                                                )
                                                .child(
                                                    Button::new(("open-hs", h_idx))
                                                        .custom(glass_btn)
                                                        .xsmall()
                                                        .label("Abrir")
                                                        .on_click(move |_, _, _| {
                                                            disk_cleaner::open_folder_in_explorer(
                                                                &p_open,
                                                            );
                                                        }),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded_full()
                                        .bg(pal.surface)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(ratio))
                                                .rounded_full()
                                                .bg(pal.accent_disk),
                                        ),
                                )
                        })),
                ),
        )
}

fn space_tool_card(
    btn_id: &'static str,
    title: &'static str,
    desc: &'static str,
    action_label: &'static str,
    variant: gpui_component::button::ButtonCustomVariant,
    pal: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let _ = cyber_btn_warning; // keep import clean if unused
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .p_3()
        .rounded(px(11.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(pal.border)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(pal.text_muted)
                        .child(desc),
                ),
        )
        .child(
            div().flex_shrink_0().child(
                Button::new(btn_id)
                    .custom(variant)
                    .small()
                    .label(action_label)
                    .on_click(on_click),
            ),
        )
}
