use crate::icons::AppIcon;
use crate::models::{OptimizationTargetKind, SystemSnapshot};
use crate::ui::app::WinOptApp;
use crate::ui::{cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary, cyber_btn_warning, palette};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName, Sizable};

pub fn render_advanced_optimizer_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let q = app.config.questionnaire.clone();
    let selected_actions = app.opt_actions.iter().filter(|a| a.selected).count();
    let has_original_baseline = app.snapshots.iter().any(|s| s.is_original_baseline);

    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let warning_btn = cyber_btn_warning(pal, cx);

    let mut snap_rows = Vec::with_capacity(app.snapshots.len());
    for (s_idx, snap) in app.snapshots.iter().enumerate() {
        snap_rows.push(render_snapshot_row(s_idx, snap, pal, cx));
    }

    div()
        .id("adv-opt-scroll")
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
                                .child("Optimizador Guiado de Sistema y Reversión"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Responde según el uso real de tu PC para optimizar servicios, tareas programadas e inicio. Se guarda copia exacta antes de aplicar."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(has_original_baseline, |d| {
                            d.child(
                                Button::new("revert-original")
                                    .custom(warning_btn)
                                    .small()
                                    .icon(Icon::new(AppIcon::RotateCcw).size(px(14.0)))
                                    .label("Revertir al estado original")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.revert_to_original_baseline(Some(window), cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("analyze-opt")
                                .custom(primary_btn)
                                .small()
                                .icon(Icon::new(AppIcon::Wrench).size(px(14.0)))
                                .label(if app.is_analyzing_opt {
                                    "Analizando..."
                                } else {
                                    "Analizar según respuestas"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.analyze_optimizations(cx);
                                })),
                        ),
                ),
        )
        // Questionnaire Grid
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2p5()
                .p_4()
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
                        .child(Icon::new(AppIcon::Sliders).size(px(16.0)).text_color(pal.accent_cpu))
                        .child("1. Perfil de uso de tu equipo"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2p5()
                        .child(question_card(
                            "q-vm",
                            "Máquinas Virtuales",
                            "Hyper-V, VMware, VirtualBox o WSL2",
                            AppIcon::Monitor,
                            q.uses_vms,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_vms = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-print",
                            "Impresoras / Escáneres",
                            "Mantener cola de impresión y escáner activos",
                            AppIcon::Printer,
                            q.uses_printers,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_printers = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-bt",
                            "Bluetooth",
                            "Auriculares, teclados o controles inalámbricos",
                            AppIcon::Bluetooth,
                            q.uses_bluetooth,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_bluetooth = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-xbox",
                            "Xbox / Game Bar",
                            "Servicios de Xbox Live, GameSave y overlays",
                            AppIcon::Gamepad,
                            q.uses_xbox_gaming,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_xbox_gaming = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-onedrive",
                            "OneDrive",
                            "Sincronización automática y tareas de OneDrive",
                            AppIcon::Cloud,
                            q.uses_onedrive,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_onedrive = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-rdp",
                            "Escritorio Remoto (RDP)",
                            "Conectarse remotamente a este PC por RDP",
                            AppIcon::Server,
                            q.uses_remote_desktop,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_remote_desktop = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-bio",
                            "Cámara / Biometría",
                            "Windows Hello (huella/rostro) y cámara",
                            AppIcon::Camera,
                            q.uses_biometrics_camera,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.uses_biometrics_camera = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-tel",
                            "Reducir Telemetría",
                            "Deshabilitar DiagTrack y tareas CEIP en segundo plano",
                            AppIcon::Activity,
                            q.reduce_telemetry,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.reduce_telemetry = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        ))
                        .child(question_card(
                            "q-start",
                            "Optimizar Inicio",
                            "Analizar apps de inicio (Run / StartupApproved)",
                            AppIcon::Rocket,
                            q.optimize_startup_apps,
                            pal,
                            cx.listener(|this, next, _, cx| {
                                this.config.questionnaire.optimize_startup_apps = *next;
                                this.config.save();
                                cx.notify();
                            }),
                        )),
                ),
        )
        // Optimization Plan Review
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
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
                                .gap_2()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(
                                    Icon::new(AppIcon::ShieldCheck)
                                        .size(px(16.0))
                                        .text_color(pal.accent_ram),
                                )
                                .child(format!(
                                    "2. Acciones propuestas ({} encontradas · {} seleccionadas)",
                                    app.opt_actions.len(),
                                    selected_actions
                                )),
                        )
                        .when(!app.opt_actions.is_empty(), |d| {
                            d.child(
                                Button::new("apply-opt-btn")
                                    .custom(emerald_btn)
                                    .small()
                                    .icon(Icon::new(AppIcon::CheckCheck).size(px(14.0)))
                                    .label(if app.is_applying_opt {
                                        "Aplicando y guardando respaldo..."
                                    } else {
                                        "Guardar respaldo y Aplicar"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.apply_selected_optimizations(Some(window), cx);
                                    })),
                            )
                        }),
                )
                .when(app.opt_actions.is_empty(), |d| {
                    d.child(
                        div()
                            .py_4()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child("Haz clic en \"Analizar según respuestas\" para inspeccionar tus servicios, tareas programadas e inicio actuales de Windows."),
                    )
                })
                .when(!app.opt_actions.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .max_h(px(300.0))
                            .id("opt-actions-list")
                            .overflow_y_scroll()
                            .children(app.opt_actions.iter().enumerate().map(|(i, act)| {
                                let kind_color = match act.kind {
                                    OptimizationTargetKind::Service => pal.accent_cpu,
                                    OptimizationTargetKind::ScheduledTask => pal.accent_gpu,
                                    OptimizationTargetKind::StartupRegistry => pal.accent_disk,
                                };
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .p_2()
                                    .rounded(px(8.0))
                                    .bg(pal.surface_elevated)
                                    .border_1()
                                    .border_color(pal.border.opacity(0.7))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                Checkbox::new(("opt-act", i))
                                                    .checked(act.selected)
                                                    .on_click(cx.listener(move |this, next, _, cx| {
                                                        if let Some(a) = this.opt_actions.get_mut(i) {
                                                            a.selected = *next;
                                                        }
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded(px(5.0))
                                                    .bg(kind_color.opacity(0.16))
                                                    .text_xs()
                                                    .text_color(kind_color)
                                                    .child(act.kind.label()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .truncate()
                                                            .child(format!("{} ({})", act.name, act.category)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(pal.text_muted)
                                                            .truncate()
                                                            .child(act.description.clone()),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_muted)
                                            .whitespace_nowrap()
                                            .child(format!(
                                                "{} -> {}",
                                                act.current_state, act.target_state
                                            )),
                                    )
                            })),
                    )
                }),
        )
        // Snapshots & Rollback Section
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2p5()
                .p_4()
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
                            Icon::new(AppIcon::RotateCcw)
                                .size(px(16.0))
                                .text_color(pal.warning),
                        )
                        .child("3. Puntos de Restauración (Reversión al Estado Original)"),
                )
                .when(snap_rows.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child("Aún no se han guardado respaldos. Al aplicar una optimización se guardará automáticamente el estado inicial del sistema."),
                    )
                })
                .children(snap_rows),
        )
        .when(!app.opt_logs.is_empty(), |d| {
            let recent: Vec<String> = app.opt_logs.iter().rev().take(6).cloned().collect();
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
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
                            .child("Últimos cambios aplicados / restaurados"),
                    )
                    .children(recent.into_iter().map(|l| {
                        div().text_xs().text_color(pal.text_muted).child(l)
                    })),
            )
        })
}

fn question_card(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon: AppIcon,
    checked: bool,
    pal: crate::ui::Palette,
    on_click: impl Fn(&bool, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .flex_1()
        .min_w(px(240.0))
        .p_3()
        .rounded(px(10.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(if checked {
            pal.accent_cpu.opacity(0.6)
        } else {
            pal.border.opacity(0.8)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .flex_1()
                .min_w_0()
                .child(
                    Icon::new(icon)
                        .size(px(18.0))
                        .text_color(if checked { pal.accent_cpu } else { pal.text_muted }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(title),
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
        .child(Switch::new(id).checked(checked).on_click(on_click))
}

fn render_snapshot_row(
    idx: usize,
    snap: &SystemSnapshot,
    pal: crate::ui::Palette,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement + use<> {
    let snap_clone = snap.clone();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .p_2p5()
        .rounded(px(9.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(if snap.is_original_baseline {
            pal.warning.opacity(0.6)
        } else {
            pal.border
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(
                    Icon::new(if snap.is_original_baseline {
                        AppIcon::ShieldCheck
                    } else {
                        AppIcon::Clock
                    })
                    .size(px(16.0))
                    .text_color(if snap.is_original_baseline {
                        pal.warning
                    } else {
                        pal.text_muted
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(snap.label.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(format!(
                                    "{} · {} servicios · {} tareas · {} inicio",
                                    snap.created_at,
                                    snap.services.len(),
                                    snap.tasks.len(),
                                    snap.startup_entries.len()
                                )),
                        ),
                ),
        )
        .child(
            Button::new(("restore-snap", idx))
                .custom(cyber_btn_glass(pal, cx))
                .small()
                .icon(Icon::new(AppIcon::RotateCcw).size(px(14.0)))
                .label("Restaurar")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.restore_specific_snapshot(snap_clone.clone(), Some(window), cx);
                })),
        )
}
