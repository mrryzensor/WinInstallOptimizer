use crate::icons::AppIcon;
use crate::installer;
use crate::models::{InstallerItem, InstallerStatus};
use crate::ui::app::WinOptApp;
use crate::ui::{
    cyber_btn_danger, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, palette,
};
use gpui::{
    Context, ImageSource, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::progress::Progress;
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName, Sizable};

pub fn render_installer_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let search_q = app.search_input.read(cx).value().to_string().to_lowercase();

    let total_selected = app.installers.iter().filter(|i| i.selected).count();
    let completed_count = app
        .installers
        .iter()
        .filter(|i| matches!(i.status, InstallerStatus::Completed { .. }))
        .count();
    let installing_count = app
        .installers
        .iter()
        .filter(|i| matches!(i.status, InstallerStatus::Installing))
        .count();

    let progress_pct = if total_selected > 0 && (app.is_installing || completed_count > 0) {
        (completed_count as f32 / total_selected as f32) * 100.0
    } else {
        0.0
    };

    let filtered_indices: Vec<usize> = app
        .installers
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            search_q.is_empty()
                || item.name.to_lowercase().contains(&search_q)
                || item.file_name.to_lowercase().contains(&search_q)
                || item.kind.label().to_lowercase().contains(&search_q)
        })
        .map(|(idx, _)| idx)
        .collect();

    let total_filtered = filtered_indices.len();
    let display_limit = app.visible_installer_limit.max(20);
    let has_more = total_filtered > display_limit;
    let remaining = total_filtered.saturating_sub(display_limit);

    let mut rows = Vec::with_capacity(display_limit.min(total_filtered));
    for idx in filtered_indices.into_iter().take(display_limit) {
        rows.push(render_installer_row(app, idx, pal, cx));
    }

    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);
    let danger_btn = cyber_btn_danger(pal, cx);

    div()
        .flex()
        .flex_col()
        .size_full()
        .p_5()
        .gap_4()
        .overflow_hidden()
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
                                .child("Instalador Desatendido"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Selecciona carpetas, personaliza comodines silenciosos, ordena la cola y ejecuta en paralelo cuando sea posible (MSI serializado automáticamente)."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("add-folders")
                                .custom(primary_btn)
                                .small()
                                .icon(IconName::FolderOpen)
                                .label("Agregar carpetas")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_installer_folders(cx);
                                })),
                        )
                        .child(
                            Button::new("rescan-folders")
                                .custom(glass_btn)
                                .small()
                                .icon(Icon::new(AppIcon::RotateCcw).size(px(14.0)))
                                .label(if app.is_scanning { "Escaneando..." } else { "Reescanear" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.rescan_installers(cx);
                                })),
                        ),
                ),
        )
        // Folder Chips & Scan Settings
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(12.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .when(app.config.installer.folders.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_muted)
                                            .child("Ninguna carpeta seleccionada todavía. Haz clic en \"Agregar carpetas\" para cargar tus instaladores (.exe, .msi, .msix, .bat, .ps1)."),
                                    )
                                })
                                .children(app.config.installer.folders.iter().enumerate().map(|(i, path)| {
                                    let p_str = path.to_string_lossy().to_string();
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(8.0))
                                        .bg(pal.surface_elevated)
                                        .border_1()
                                        .border_color(pal.border)
                                        .child(
                                            IconName::Folder,
                                        )
                                        .child(
                                            div().text_xs().max_w(px(280.0)).truncate().child(p_str),
                                        )
                                        .child(
                                            Button::new(("rm-folder", i))
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::Close)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.remove_installer_folder(i, cx);
                                                })),
                                        )
                                })),
                        )
                        .child(
                            Switch::new("recursive-scan")
                                .checked(app.config.installer.recursive_scan)
                                .label("Incluir subcarpetas")
                                .on_click(cx.listener(|this, next, _, cx| {
                                    this.config.installer.recursive_scan = *next;
                                    this.config.save();
                                    this.rescan_installers(cx);
                                    cx.notify();
                                })),
                        ),
                )
                // Execution Options Toolbar
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_3()
                        .pt_2()
                        .border_t_1()
                        .border_color(pal.border.opacity(0.6))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_4()
                                .flex_wrap()
                                .child(
                                    Switch::new("allow-parallel")
                                        .checked(app.config.installer.allow_parallel)
                                        .label("Instalación simultánea (no-MSI)")
                                        .on_click(cx.listener(|this, next, _, cx| {
                                            this.config.installer.allow_parallel = *next;
                                            this.config.save();
                                            cx.notify();
                                        })),
                                )
                                .when(app.config.installer.allow_parallel, |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child("Hilos:"),
                                            )
                                            .children([2usize, 3, 4, 6].into_iter().map(|n| {
                                                let active = app.config.installer.max_parallel == n;
                                                let btn = Button::new(("max-par", n))
                                                    .xsmall()
                                                    .label(format!("{n}"));
                                                let btn = if active {
                                                    btn.custom(primary_btn)
                                                } else {
                                                    btn.custom(glass_btn)
                                                };
                                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.config.installer.max_parallel = n;
                                                    this.config.save();
                                                    cx.notify();
                                                }))
                                            })),
                                    )
                                })
                                .child(
                                    Switch::new("auto-browser")
                                        .checked(app.config.installer.auto_complete_on_browser)
                                        .label("Completar si abre navegador")
                                        .on_click(cx.listener(|this, next, _, cx| {
                                            this.config.installer.auto_complete_on_browser = *next;
                                            this.config.save();
                                            cx.notify();
                                        })),
                                )
                                .when(app.config.installer.auto_complete_on_browser, |d| {
                                    d.child(
                                        Switch::new("close-browser")
                                            .checked(app.config.installer.close_spawned_browser)
                                            .label("Cerrar pestaña abierta")
                                            .on_click(cx.listener(|this, next, _, cx| {
                                                this.config.installer.close_spawned_browser = *next;
                                                this.config.save();
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(app.is_installing, |d| {
                                    d.child(
                                        Button::new("cancel-installs")
                                            .custom(danger_btn)
                                            .small()
                                            .icon(IconName::CircleX)
                                            .label("Cancelar cola")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.cancel_installation(cx);
                                            })),
                                    )
                                })
                                .when(!app.is_installing, |d| {
                                    d.child(
                                        Button::new("start-installs")
                                            .custom(emerald_btn)
                                            .small()
                                            .icon(Icon::new(AppIcon::Rocket).size(px(14.0)))
                                            .label(format!("Instalar ({total_selected})"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.start_installation(window, cx);
                                            })),
                                    )
                                }),
                        ),
                ),
        )
        // Search, selection controls & progress bar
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
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .w(px(220.0))
                                .child(Input::new(&app.search_input).cleanable(true)),
                        )
                        .child(
                            Button::new("select-all")
                                .custom(glass_btn)
                                .small()
                                .icon(Icon::new(AppIcon::CheckCheck).size(px(14.0)))
                                .label("Todos")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    for it in &mut this.installers {
                                        it.selected = true;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("select-none")
                                .custom(glass_btn)
                                .small()
                                .label("Ninguno")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    for it in &mut this.installers {
                                        it.selected = false;
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w(px(280.0))
                        .when(app.is_installing || completed_count > 0, |d| {
                            d.child(Progress::new().value(progress_pct).bg(pal.accent_ram))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .whitespace_nowrap()
                                        .child(format!(
                                            "{completed_count}/{total_selected} ({installing_count} activos)"
                                        )),
                                )
                        }),
                ),
        )
        // Installer Queue List
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(180.0))
                .rounded(px(12.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .overflow_hidden()
                .child(
                    div()
                        .id("installer-list-scroll")
                        .track_scroll(&app.installer_scroll_handle)
                        .on_scroll_wheel(cx.listener(|this, _, _, cx| {
                            if this.check_scroll_load_more() {
                                cx.notify();
                            }
                        }))
                        .flex()
                        .flex_col()
                        .size_full()
                        .overflow_y_scroll()
                        .p_2()
                        .gap_1p5()
                        .when(rows.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .py_12()
                                    .gap_2()
                                    .text_color(pal.text_muted)
                                    .child(Icon::new(AppIcon::Package).size(px(32.0)))
                                    .child(
                                        div()
                                            .text_sm()
                                            .child("No hay instaladores en la vista actual."),
                                    ),
                            )
                        })
                        .children(rows)
                        .when(has_more, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .py_2()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child(format!(
                                        "Mostrando {} de {} aplicaciones · Desplázate para cargar {remaining} más…",
                                        display_limit.min(total_filtered),
                                        total_filtered
                                    )),
                            )
                        }),
                ),
        )
        // Compact Activity Log
        .when(!app.installer_logs.is_empty(), |d| {
            let recent: Vec<String> = app.installer_logs.iter().rev().take(4).cloned().collect();
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2p5()
                    .rounded(px(10.0))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(pal.text_muted)
                            .child(IconName::SquareTerminal)
                            .child("Registro de instalación"),
                    )
                    .children(recent.into_iter().map(|line| {
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .truncate()
                            .child(line)
                    })),
            )
        })
}

fn render_installer_row(
    app: &WinOptApp,
    idx: usize,
    pal: crate::ui::Palette,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement + use<> {
    let item: &InstallerItem = &app.installers[idx];
    let item_id = item.id.clone();
    let is_editing = app.editing_args_id.as_deref() == Some(&item.id);
    let size_mb = item.size_bytes as f64 / (1024.0 * 1024.0);
    let glass_btn = cyber_btn_glass(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let primary_btn = cyber_btn_primary(pal, cx);

    let (status_color, status_icon, status_note) = match &item.status {
        InstallerStatus::Pending => (pal.text_muted, IconName::Dash, None),
        InstallerStatus::Queued => (pal.accent_cpu, IconName::Loader, None),
        InstallerStatus::Installing => (pal.warning, IconName::LoaderCircle, None),
        InstallerStatus::Completed { note } => (pal.success, IconName::CircleCheck, note.clone()),
        InstallerStatus::Failed { reason, .. } => {
            (pal.danger, IconName::CircleX, Some(reason.clone()))
        }
        InstallerStatus::Skipped => (pal.text_muted, IconName::TriangleAlert, None),
    };

    let item_icon_el = if let Some(ref render_img) = item.icon {
        img(ImageSource::Render(render_img.clone()))
            .size(px(28.0))
            .rounded(px(6.0))
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(6.0))
            .bg(pal.surface_elevated)
            .child(
                Icon::new(AppIcon::Package)
                    .size(px(16.0))
                    .text_color(pal.accent_cpu),
            )
            .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2p5()
        .rounded(px(10.0))
        .bg(if item.selected {
            pal.surface_elevated
        } else {
            pal.surface
        })
        .border_1()
        .border_color(if matches!(item.status, InstallerStatus::Installing) {
            pal.warning
        } else {
            pal.border.opacity(0.75)
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                // Left: Checkbox + Order + Icon + Name
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .flex_1()
                        .min_w_0()
                        .child(
                            Checkbox::new(("sel-inst", idx))
                                .checked(item.selected)
                                .on_click(cx.listener(move |this, next, _, cx| {
                                    if let Some(it) = this.installers.get_mut(idx) {
                                        it.selected = *next;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded(px(6.0))
                                .bg(pal.bg)
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(format!("#{}", idx + 1)),
                        )
                        .child(item_icon_el)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .truncate()
                                                .child(item.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(5.0))
                                                .bg(if item.is_msi_exclusive {
                                                    pal.accent_disk.opacity(0.16)
                                                } else {
                                                    pal.accent_cpu.opacity(0.16)
                                                })
                                                .text_xs()
                                                .text_color(if item.is_msi_exclusive {
                                                    pal.accent_disk
                                                } else {
                                                    pal.accent_cpu
                                                })
                                                .child(if item.is_msi_exclusive {
                                                    format!("{} · Secuencial", item.kind.label())
                                                } else {
                                                    item.kind.label().to_string()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .child(format!(
                                            "{} · {:.1} MB · Args: {}",
                                            item.file_name,
                                            size_mb,
                                            if item.silent_args.is_empty() {
                                                "(sin comodín)"
                                            } else {
                                                &item.silent_args
                                            }
                                        )),
                                ),
                        ),
                )
                // Right: Status + Controls
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py_1()
                                .rounded(px(6.0))
                                .bg(status_color.opacity(0.14))
                                .text_xs()
                                .text_color(status_color)
                                .child(Icon::new(status_icon).size(px(13.0)))
                                .child(item.status.label())
                                .when_some(status_note, |d, note| {
                                    d.child(format!(" · {note}"))
                                }),
                        )
                        .when(matches!(item.status, InstallerStatus::Installing), |d| {
                            let id_for_force = item_id.clone();
                            d.child(
                                Button::new(("force-done", idx))
                                    .custom(emerald_btn)
                                    .xsmall()
                                    .icon(IconName::Check)
                                    .label("Completar")
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        if let Some(ctrl) = &this.queue_control {
                                            ctrl.force_complete_ids
                                                .lock()
                                                .insert(id_for_force.clone());
                                        }
                                    })),
                            )
                        })
                        .child(
                            Button::new(("edit-args", idx))
                                .custom(if is_editing { primary_btn } else { glass_btn })
                                .xsmall()
                                .icon(IconName::Settings2)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_edit_installer_args(idx, window, cx);
                                })),
                        )
                        .child(
                            Button::new(("move-up", idx))
                                .custom(glass_btn)
                                .xsmall()
                                .icon(IconName::ArrowUp)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_installer(idx, -1, cx);
                                })),
                        )
                        .child(
                            Button::new(("move-down", idx))
                                .custom(glass_btn)
                                .xsmall()
                                .icon(IconName::ArrowDown)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_installer(idx, 1, cx);
                                })),
                        ),
                ),
        )
        // Expandable Silent Switch Editor + Presets
        .when(is_editing, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(pal.border.opacity(0.6))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .child(Input::new(&app.args_input)),
                            )
                            .child(
                                Button::new(("save-args", idx))
                                    .custom(emerald_btn)
                                    .small()
                                    .icon(IconName::Check)
                                    .label("Guardar comodín")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.save_edited_installer_args(idx, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child("Comodines rápidos:"),
                            )
                            .children(installer::silent_presets().iter().enumerate().map(
                                |(p_idx, (label, args_str))| {
                                    let args_owned = (*args_str).to_string();
                                    Button::new(("preset", idx * 32 + p_idx))
                                        .custom(glass_btn)
                                        .xsmall()
                                        .label(*label)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.apply_silent_preset(
                                                idx,
                                                &args_owned,
                                                window,
                                                cx,
                                            );
                                        }))
                                },
                            )),
                    ),
            )
        })
}
