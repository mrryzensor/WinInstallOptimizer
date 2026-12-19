use crate::disk_cleaner;
use crate::icons::AppIcon;
use crate::models::format_bytes_human;
use crate::ui::app::WinOptApp;
use crate::ui::{
    Palette, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, cyber_btn_warning, palette,
};
use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName, Sizable};

fn folder_visual(name: &str, pal: Palette) -> (AppIcon, Hsla) {
    match name.to_lowercase().as_str() {
        "desktop" => (AppIcon::Monitor, pal.accent_cpu),
        "documents" => (AppIcon::Package, pal.accent_gpu),
        "downloads" => (AppIcon::Download, pal.accent_ram),
        "pictures" => (AppIcon::Camera, pal.accent_disk),
        "videos" => (AppIcon::Play, pal.accent_gpu),
        "music" => (AppIcon::Activity, pal.accent_ram),
        "saved games" => (AppIcon::Gamepad, pal.accent_cpu),
        "favorites" | "links" => (AppIcon::Link2, pal.accent_disk),
        _ => (AppIcon::Layers, pal.accent_cpu),
    }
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

pub fn render_user_files_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);
    let warn_btn = cyber_btn_warning(pal, cx);

    let is_busy = app.user_files_is_busy;
    let status_msg = app.user_files_status_msg.clone();
    let dest_opt = app.config.user_files.destination_root.clone();
    let dest_str = dest_opt
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Sin seleccionar — pulsa 'Elegir Destino'".to_string());
    let create_junction = app.config.user_files.create_junction_on_move;

    let users = app.windows_users.clone();
    let selected_users_set: std::collections::HashSet<String> = users
        .iter()
        .filter(|u| u.selected)
        .map(|u| u.username.to_lowercase())
        .collect();
    let selected_users_count = selected_users_set.len();

    let all_folders = app.user_folders.clone();
    let visible_indices: Vec<usize> = all_folders
        .iter()
        .enumerate()
        .filter(|(_, f)| selected_users_set.contains(&f.username.to_lowercase()))
        .map(|(idx, _)| idx)
        .collect();

    let selected_count = visible_indices
        .iter()
        .filter(|&&i| all_folders[i].selected)
        .count();
    let selected_bytes: u64 = visible_indices
        .iter()
        .filter(|&&i| all_folders[i].selected)
        .map(|&i| all_folders[i].size_bytes)
        .sum();
    let total_bytes: u64 = all_folders.iter().map(|f| f.size_bytes).sum();
    let history = app.config.user_files.history.clone();

    div()
        .id("user-files-root")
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
                                        .child("Respaldo y Migración Vinculada de Usuarios"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(pal.accent_gpu.opacity(0.16))
                                        .border_1()
                                        .border_color(pal.accent_gpu.opacity(0.45))
                                        .text_xs()
                                        .text_color(pal.accent_gpu)
                                        .child(format!(
                                            "{} usuarios · {} carpetas · {}",
                                            users.len(),
                                            all_folders.len(),
                                            format_bytes_human(total_bytes)
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Escanea todos los usuarios del equipo, elige qué perfiles y carpetas respaldar o mover, y vincúlalos automáticamente (Shell + NTFS Junction)."),
                        ),
                )
                .when_some(status_msg, |d, msg| {
                    d.child(
                        div()
                            .max_w(px(360.0))
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(pal.surface)
                            .border_1()
                            .border_color(pal.accent_cpu.opacity(0.45))
                            .text_xs()
                            .text_color(pal.accent_cpu)
                            .truncate()
                            .child(msg),
                    )
                }),
        )
        // 2. Futuristic Destination, Users Selector & Actions Deck
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2p5()
                .p_3()
                .rounded(px(14.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.accent_gpu.opacity(0.32))
                .flex_shrink_0()
                // Row A: Destination + Junction toggle
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(260.0))
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(32.0))
                                        .rounded_full()
                                        .flex_shrink_0()
                                        .bg(pal.accent_gpu.opacity(0.16))
                                        .border_1()
                                        .border_color(pal.accent_gpu.opacity(0.5))
                                        .child(
                                            Icon::new(AppIcon::FolderSync)
                                                .size(px(15.0))
                                                .text_color(pal.accent_gpu),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.text_muted)
                                                .child("DESTINO DE RESPALDO / NUEVA UBICACIÓN (SUBCARPETA POR USUARIO)"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if dest_opt.is_some() {
                                                    pal.text
                                                } else {
                                                    pal.warning
                                                })
                                                .truncate()
                                                .child(dest_str),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Switch::new("uf-junction-sw")
                                        .checked(create_junction)
                                        .label("Vincular Junction (mklink /J)")
                                        .on_click(cx.listener(|this, next, _, cx| {
                                            this.config.user_files.create_junction_on_move = *next;
                                            this.config.save();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("uf-pick-dest")
                                        .custom(glass_btn)
                                        .small()
                                        .icon(IconName::FolderOpen)
                                        .label("Elegir Destino")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.pick_user_files_dest(window, cx);
                                        })),
                                ),
                        ),
                )
                // Row B: Windows Users Selection Chips
                .when(!users.is_empty(), |deck| {
                    deck.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_2()
                            .rounded(px(10.0))
                            .bg(pal.surface_elevated)
                            .border_1()
                            .border_color(pal.border.opacity(0.8))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(pal.text_muted)
                                    .child(format!(
                                        "USUARIOS ({selected_users_count}/{}):",
                                        users.len()
                                    )),
                            )
                            .children(users.iter().enumerate().map(|(u_idx, u)| {
                                let is_sel = u.selected;
                                let u_name = u.username.clone();
                                let u_bytes: u64 = all_folders
                                    .iter()
                                    .filter(|f| f.username.eq_ignore_ascii_case(&u_name))
                                    .map(|f| f.size_bytes)
                                    .sum();
                                let accent = if u.is_current_user {
                                    pal.accent_cpu
                                } else {
                                    pal.accent_gpu
                                };
                                div()
                                    .id(("uf-user-pill", u_idx))
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(if is_sel {
                                        accent.opacity(0.18)
                                    } else {
                                        pal.surface
                                    })
                                    .border_1()
                                    .border_color(if is_sel {
                                        accent.opacity(0.70)
                                    } else {
                                        pal.border
                                    })
                                    .hover(|s| s.border_color(accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_windows_user_selection(u_idx, cx);
                                    }))
                                    .child(
                                        Checkbox::new(("chk-win-user", u_idx))
                                            .checked(is_sel)
                                            .on_click(cx.listener(move |this, next, _, cx| {
                                                if let Some(user) = this.windows_users.get_mut(u_idx)
                                                {
                                                    user.selected = *next;
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(if is_sel {
                                                pal.text
                                            } else {
                                                pal.text_muted
                                            })
                                            .child(if u.is_current_user {
                                                format!("{} (Actual)", u.username)
                                            } else {
                                                u.username.clone()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(accent)
                                            .child(format_bytes_human(u_bytes)),
                                    )
                            }))
                            .child(
                                Button::new("uf-users-all")
                                    .custom(glass_btn)
                                    .xsmall()
                                    .label("Todos")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        for u in &mut this.windows_users {
                                            u.selected = true;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                })
                // Row C: Action Buttons
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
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
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(pal.accent_cpu)
                                        .child(format!(
                                            "Seleccionadas: {selected_count} ({})",
                                            format_bytes_human(selected_bytes)
                                        )),
                                )
                                .child(
                                    Button::new("uf-sel-all")
                                        .custom(glass_btn)
                                        .xsmall()
                                        .label("Todas carpetas")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let active_users: std::collections::HashSet<String> =
                                                this.windows_users
                                                    .iter()
                                                    .filter(|u| u.selected)
                                                    .map(|u| u.username.to_lowercase())
                                                    .collect();
                                            for f in &mut this.user_folders {
                                                if active_users.contains(&f.username.to_lowercase())
                                                {
                                                    f.selected = true;
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("uf-sel-none")
                                        .custom(glass_btn)
                                        .xsmall()
                                        .label("Ninguna")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let active_users: std::collections::HashSet<String> =
                                                this.windows_users
                                                    .iter()
                                                    .filter(|u| u.selected)
                                                    .map(|u| u.username.to_lowercase())
                                                    .collect();
                                            for f in &mut this.user_folders {
                                                if active_users.contains(&f.username.to_lowercase())
                                                {
                                                    f.selected = false;
                                                }
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("uf-scan-btn")
                                        .custom(primary_btn)
                                        .small()
                                        .icon(Icon::new(AppIcon::RotateCcw).size(px(14.0)))
                                        .label(if is_busy {
                                            "Procesando..."
                                        } else {
                                            "Escanear Usuarios"
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.scan_user_folders(cx);
                                        })),
                                )
                                .child(
                                    Button::new("uf-backup-btn")
                                        .custom(emerald_btn)
                                        .small()
                                        .icon(Icon::new(AppIcon::Download).size(px(14.0)))
                                        .label("Respaldar (Copiar)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.start_user_files_backup(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("uf-move-btn")
                                        .custom(warn_btn)
                                        .small()
                                        .icon(Icon::new(AppIcon::Link2).size(px(14.0)))
                                        .label("Mover y Vincular")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.start_user_files_move_and_link(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        // 3. Main Split: Left = Folders of Selected Users, Right = History Panel
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .gap_3()
                // Left: Folders List
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(340.0))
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
                                            Icon::new(AppIcon::FolderSync)
                                                .size(px(13.0))
                                                .text_color(pal.accent_gpu),
                                        )
                                        .child(format!(
                                            "CARPETAS DE USUARIOS SELECCIONADOS ({})",
                                            visible_indices.len()
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(pal.text_muted)
                                        .child("Shell Windows + Carpetas personalizadas"),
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
                                        .id("user-folders-scroll")
                                        .track_scroll(&app.user_files_scroll)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_h_0()
                                        .min_w_0()
                                        .overflow_y_scroll()
                                        .gap_2()
                                        .pr_1()
                                        .when(visible_indices.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .p_4()
                                                    .rounded(px(10.0))
                                                    .bg(pal.surface_elevated)
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child(if all_folders.is_empty() {
                                                        "Pulsa 'Escanear Usuarios' para detectar todos los perfiles de Windows y calcular el tamaño de sus carpetas."
                                                    } else {
                                                        "Activa al menos un usuario en la barra superior para ver y elegir sus carpetas."
                                                    }),
                                            )
                                        })
                                        .children(visible_indices.into_iter().map(|idx| {
                                            let folder = all_folders[idx].clone();
                                            let (icon, accent) =
                                                folder_visual(&folder.name, pal);
                                            let user_badge_col = if folder.is_current_user {
                                                pal.accent_cpu
                                            } else {
                                                pal.accent_gpu
                                            };
                                            let is_redir = folder.is_redirected();
                                            let open_path = folder.current_path.clone();
                                            let restore_folder = folder.clone();
                                            let cur_path_str =
                                                folder.current_path.display().to_string();

                                            div()
                                                .id(("uf-row", idx))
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
                                                .border_color(if folder.selected {
                                                    accent.opacity(0.55)
                                                } else if is_redir {
                                                    pal.accent_ram.opacity(0.40)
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
                                                            Checkbox::new(("chk-uf", idx))
                                                                .checked(folder.selected)
                                                                .on_click(cx.listener(
                                                                    move |this, next, _, cx| {
                                                                        if let Some(f) = this
                                                                            .user_folders
                                                                            .get_mut(idx)
                                                                        {
                                                                            f.selected = *next;
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .size(px(34.0))
                                                                .rounded(px(9.0))
                                                                .flex_shrink_0()
                                                                .bg(accent.opacity(0.18))
                                                                .child(
                                                                    Icon::new(icon)
                                                                        .size(px(16.0))
                                                                        .text_color(accent),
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
                                                                                .bg(user_badge_col
                                                                                    .opacity(0.18))
                                                                                .text_size(px(9.5))
                                                                                .font_weight(
                                                                                    gpui::FontWeight::BOLD,
                                                                                )
                                                                                .text_color(
                                                                                    user_badge_col,
                                                                                )
                                                                                .child(
                                                                                    folder.username,
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .text_xs()
                                                                                .font_weight(
                                                                                    gpui::FontWeight::BOLD,
                                                                                )
                                                                                .truncate()
                                                                                .child(
                                                                                    folder.label,
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .px_1p5()
                                                                                .py_0p5()
                                                                                .rounded(px(4.0))
                                                                                .bg(if folder
                                                                                    .is_known_shell
                                                                                {
                                                                                    pal.accent_cpu
                                                                                        .opacity(
                                                                                            0.15,
                                                                                        )
                                                                                } else {
                                                                                    pal.border
                                                                                        .opacity(
                                                                                            0.45,
                                                                                        )
                                                                                })
                                                                                .text_size(px(9.5))
                                                                                .text_color(
                                                                                    if folder
                                                                                        .is_known_shell
                                                                                    {
                                                                                        pal.accent_cpu
                                                                                    } else {
                                                                                        pal.text_muted
                                                                                    },
                                                                                )
                                                                                .child(if folder
                                                                                    .is_known_shell
                                                                                {
                                                                                    "SHELL"
                                                                                } else {
                                                                                    "PERFIL"
                                                                                }),
                                                                        )
                                                                        .when(is_redir, |d| {
                                                                            d.child(
                                                                                div()
                                                                                    .flex_shrink_0()
                                                                                    .px_1p5()
                                                                                    .py_0p5()
                                                                                    .rounded(px(
                                                                                        4.0,
                                                                                    ))
                                                                                    .bg(pal
                                                                                        .accent_ram
                                                                                        .opacity(
                                                                                            0.18,
                                                                                        ))
                                                                                    .text_size(px(
                                                                                        9.5,
                                                                                    ))
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(
                                                                                        pal.accent_ram,
                                                                                    )
                                                                                    .child(
                                                                                        if folder
                                                                                            .is_junction
                                                                                        {
                                                                                            "JUNCTION"
                                                                                        } else {
                                                                                            "VINCULADA"
                                                                                        },
                                                                                    ),
                                                                            )
                                                                        }),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(px(10.5))
                                                                        .text_color(pal.text_muted)
                                                                        .truncate()
                                                                        .child(cur_path_str),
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
                                                                .flex()
                                                                .flex_col()
                                                                .items_end()
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            gpui::FontWeight::BOLD,
                                                                        )
                                                                        .text_color(accent)
                                                                        .child(format_bytes_human(
                                                                            folder.size_bytes,
                                                                        )),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(px(10.0))
                                                                        .text_color(pal.text_muted)
                                                                        .child(format!(
                                                                            "{} arch.",
                                                                            folder.file_count
                                                                        )),
                                                                ),
                                                        )
                                                        .when(is_redir, |d| {
                                                            d.child(
                                                                Button::new(("uf-rest", idx))
                                                                    .custom(warn_btn)
                                                                    .xsmall()
                                                                    .label("Restaurar")
                                                                    .on_click(cx.listener(
                                                                        move |this,
                                                                              _,
                                                                              window,
                                                                              cx| {
                                                                            this.restore_user_folder(
                                                                                restore_folder
                                                                                    .clone(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    )),
                                                            )
                                                        })
                                                        .child(
                                                            Button::new(("uf-open", idx))
                                                                .custom(glass_btn)
                                                                .xsmall()
                                                                .icon(IconName::FolderOpen)
                                                                .label("Ver")
                                                                .on_click(move |_, _, _| {
                                                                    disk_cleaner::open_folder_in_explorer(&open_path);
                                                                }),
                                                        ),
                                                )
                                        })),
                                )
                                .child(render_scrollbar(
                                    &app.user_files_scroll,
                                    pal.accent_gpu,
                                    pal,
                                )),
                        ),
                )
                // Right: History Panel
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(320.0))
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
                                                .text_color(pal.accent_cpu),
                                        )
                                        .child("HISTORIAL DE OPERACIONES"),
                                )
                                .when(!history.is_empty(), |d| {
                                    d.child(
                                        Button::new("clear-uf-hist")
                                            .custom(glass_btn)
                                            .xsmall()
                                            .label("Limpiar")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.config.user_files.history.clear();
                                                this.config.save();
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("uf-history-scroll")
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
                                            .child("Aquí quedará registrado cada respaldo, movimiento vinculado y restauración por usuario."),
                                    )
                                })
                                .children(history.into_iter().enumerate().map(
                                    |(h_idx, entry)| {
                                        let col = if entry.success {
                                            pal.accent_ram
                                        } else {
                                            pal.danger
                                        };
                                        div()
                                            .id(("uf-hist-item", h_idx))
                                            .w_full()
                                            .flex_shrink_0()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .p_2p5()
                                            .rounded(px(9.0))
                                            .bg(pal.surface_elevated)
                                            .border_1()
                                            .border_color(col.opacity(0.32))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .truncate()
                                                            .child(format!(
                                                                "{} · {}",
                                                                entry.action, entry.folder_name
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_size(px(10.0))
                                                            .text_color(pal.text_muted)
                                                            .child(entry.timestamp),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(col)
                                                    .child(entry.summary),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(pal.text_muted)
                                                    .truncate()
                                                    .child(format!("→ {}", entry.target_path)),
                                            )
                                    },
                                )),
                        ),
                ),
        )
}
