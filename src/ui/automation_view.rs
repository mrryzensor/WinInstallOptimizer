use crate::icons::AppIcon;
use crate::models::{
    AutomationActionKind, AutomationProfilePreset, AutomationTriggerKind,
};
use crate::ui::app::WinOptApp;
use crate::ui::{
    Palette, cyber_btn_danger, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary,
    cyber_btn_warning, palette,
};
use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName, Sizable};

fn trigger_visual(kind: AutomationTriggerKind, pal: Palette) -> (AppIcon, Hsla) {
    match kind {
        AutomationTriggerKind::RamUsageAbove => (AppIcon::Memory, pal.accent_ram),
        AutomationTriggerKind::StandbyRamAboveMb => (AppIcon::Sparkles, pal.accent_ram),
        AutomationTriggerKind::DiskCapacityAbove => (AppIcon::HardDrive, pal.accent_disk),
        AutomationTriggerKind::CpuUsageSustainedAbove => (AppIcon::Cpu, pal.accent_cpu),
        AutomationTriggerKind::GpuUsageAbove => (AppIcon::Gpu, pal.accent_gpu),
        AutomationTriggerKind::SystemIdleMinutes => (AppIcon::Clock, pal.accent_cpu),
        AutomationTriggerKind::PeriodicIntervalMinutes => (AppIcon::RotateCcw, pal.accent_gpu),
        AutomationTriggerKind::OnAppStartup => (AppIcon::Rocket, pal.success),
    }
}

pub fn render_automation_view(
    app: &mut WinOptApp,
    _window: &mut Window,
    cx: &mut Context<WinOptApp>,
) -> impl IntoElement {
    let pal = palette(app.config.dark_mode);
    let primary_btn = cyber_btn_primary(pal, cx);
    let emerald_btn = cyber_btn_emerald(pal, cx);
    let glass_btn = cyber_btn_glass(pal, cx);
    let warn_btn = cyber_btn_warning(pal, cx);
    let danger_btn = cyber_btn_danger(pal, cx);

    let telem = app.telemetry.read().latest;
    let engine_on = app.config.automation.engine_enabled;
    let active_profile = app.config.automation.active_profile;
    let startup_on = app.config.automation.run_on_windows_startup;
    let pause_gpu = app.config.automation.pause_disk_clean_on_high_gpu;
    let notify_on = app.config.automation.notify_on_trigger;
    let builder_open = app.show_automation_builder;

    let idle_str = if telem.idle_seconds >= 60 {
        format!(
            "Inactivo {}m {:02}s",
            telem.idle_seconds / 60,
            telem.idle_seconds % 60
        )
    } else if telem.idle_seconds >= 5 {
        format!("Inactivo {}s", telem.idle_seconds)
    } else {
        "Usuario activo".to_string()
    };

    let disk_cap_str = if telem.sys_disk_total_gb > 0.0 {
        format!(
            "{:.1}% ({:.0}/{:.0} GB)",
            telem.sys_disk_used_percent, telem.sys_disk_used_gb, telem.sys_disk_total_gb
        )
    } else {
        "Calculando...".to_string()
    };

    let profiles = [
        (
            AutomationProfilePreset::Balanced,
            AppIcon::ShieldCheck,
            pal.accent_ram,
        ),
        (
            AutomationProfilePreset::Gaming,
            AppIcon::Gamepad,
            pal.accent_gpu,
        ),
        (
            AutomationProfilePreset::Workstation,
            AppIcon::Cpu,
            pal.accent_cpu,
        ),
        (
            AutomationProfilePreset::StorageGuard,
            AppIcon::HardDrive,
            pal.accent_disk,
        ),
    ];

    let rules_snapshot = app.config.automation.rules.clone();
    let history_snapshot = app.config.automation.history.clone();
    let saved_scripts = app.config.saved_scripts.clone();
    let enabled_rules_count = rules_snapshot.iter().filter(|r| r.enabled).count();

    // Custom scrollbar metrics for the rules list
    let max_h = f32::from(app.automation_scroll_handle.max_offset().height);
    let cur_y = (-f32::from(app.automation_scroll_handle.offset().y)).clamp(0.0, max_h.max(0.0));
    let view_h = f32::from(app.automation_scroll_handle.bounds().size.height).max(1.0);
    let total_h = (view_h + max_h).max(1.0);
    let thumb_ratio = (view_h / total_h).clamp(0.15, 1.0);
    let thumb_h = (view_h * thumb_ratio).max(24.0).min(view_h);
    let scroll_frac = if max_h > 0.5 { cur_y / max_h } else { 0.0 };
    let thumb_top = (scroll_frac * (view_h - thumb_h).max(0.0)).max(0.0);

    div()
        .id("automation-root")
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .p_4()
        .gap_3()
        // 1. Header + Master Switches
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
                                        .child("Programador de Tareas Especiales por Eventos"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(if engine_on {
                                            pal.accent_ram.opacity(0.16)
                                        } else {
                                            pal.warning.opacity(0.16)
                                        })
                                        .border_1()
                                        .border_color(if engine_on {
                                            pal.accent_ram.opacity(0.45)
                                        } else {
                                            pal.warning.opacity(0.45)
                                        })
                                        .text_xs()
                                        .text_color(if engine_on {
                                            pal.accent_ram
                                        } else {
                                            pal.warning
                                        })
                                        .child(if engine_on {
                                            format!("VIGILANDO · {} reglas activas", enabled_rules_count)
                                        } else {
                                            "MOTOR EN PAUSA".to_string()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child("Dispara optimizadores nativos automáticamente según umbrales de RAM, capacidad de Disco C:, carga CPU/GPU o inactividad."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            Switch::new("auto-master-sw")
                                .checked(engine_on)
                                .label("Motor Activo")
                                .on_click(cx.listener(|this, next, _, cx| {
                                    this.config.automation.engine_enabled = *next;
                                    this.config.save();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("toggle-rule-builder")
                                .custom(if builder_open { warn_btn } else { primary_btn })
                                .small()
                                .icon(if builder_open {
                                    IconName::Close
                                } else {
                                    IconName::Plus
                                })
                                .label(if builder_open {
                                    "Cerrar creador"
                                } else {
                                    "Nueva Regla"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_automation_builder = !this.show_automation_builder;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // 2. Live Sensors & Global Options Bar
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(11.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(sensor_pill(
                            AppIcon::Memory,
                            pal.accent_ram,
                            format!(
                                "RAM {:.0}% · Standby {:.0} MB",
                                telem.ram_percent, telem.ram_standby_mb
                            ),
                            pal,
                        ))
                        .child(sensor_pill(
                            AppIcon::HardDrive,
                            pal.accent_disk,
                            format!("Disco C: {disk_cap_str}"),
                            pal,
                        ))
                        .child(sensor_pill(
                            AppIcon::Cpu,
                            pal.accent_cpu,
                            format!(
                                "CPU {:.0}% · GPU {:.0}%",
                                telem.cpu_percent, telem.gpu_percent
                            ),
                            pal,
                        ))
                        .child(sensor_pill(
                            AppIcon::Clock,
                            pal.accent_gpu,
                            idle_str,
                            pal,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            Switch::new("auto-win-boot")
                                .checked(startup_on)
                                .label("Iniciar con Windows")
                                .on_click(cx.listener(|this, next, window, cx| {
                                    this.set_automation_windows_startup(*next, window, cx);
                                })),
                        )
                        .child(
                            Switch::new("auto-gpu-guard")
                                .checked(pause_gpu)
                                .label("Proteger FPS (GPU)")
                                .on_click(cx.listener(|this, next, _, cx| {
                                    this.config.automation.pause_disk_clean_on_high_gpu = *next;
                                    this.config.save();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Switch::new("auto-toast")
                                .checked(notify_on)
                                .label("Avisos")
                                .on_click(cx.listener(|this, next, _, cx| {
                                    this.config.automation.notify_on_trigger = *next;
                                    this.config.save();
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // 3. Quick Profile Cards Row
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .flex_shrink_0()
                .children(profiles.into_iter().enumerate().map(
                    |(p_idx, (preset, icon, accent))| {
                        let is_active = active_profile == preset;
                        div()
                            .id(("auto-prof-card", p_idx))
                            .flex()
                            .flex_1()
                            .min_w(px(170.0))
                            .items_center()
                            .gap_2p5()
                            .px_3()
                            .py_2()
                            .rounded(px(11.0))
                            .cursor_pointer()
                            .bg(if is_active {
                                accent.opacity(0.14)
                            } else {
                                pal.surface
                            })
                            .border_1()
                            .border_color(if is_active {
                                accent.opacity(0.65)
                            } else {
                                pal.border
                            })
                            .hover(|s| s.border_color(accent.opacity(0.55)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_automation_profile(preset, window, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(30.0))
                                    .rounded(px(8.0))
                                    .flex_shrink_0()
                                    .bg(accent.opacity(0.18))
                                    .child(Icon::new(icon).size(px(15.0)).text_color(accent)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .truncate()
                                                    .child(preset.label()),
                                            )
                                            .when(is_active, |d| {
                                                d.child(
                                                    div()
                                                        .px_1p5()
                                                        .rounded(px(4.0))
                                                        .bg(accent.opacity(0.22))
                                                        .text_size(px(9.5))
                                                        .text_color(accent)
                                                        .child("ACTIVO"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(pal.text_muted)
                                            .line_clamp(2)
                                            .child(preset.subtitle()),
                                    ),
                            )
                    },
                )),
        )
        // 4. Optional Inline Custom Rule Builder
        .when(builder_open, |root| {
            let draft_trigger = app.draft_rule_trigger;
            let draft_action = app.draft_rule_action;
            let draft_thresh = app.draft_rule_threshold;
            let draft_cd = app.draft_rule_cooldown;
            let draft_script_id = app.draft_rule_script_id.clone();

            root.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .p_3()
                    .rounded(px(12.0))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.accent_cpu.opacity(0.55))
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(pal.accent_cpu)
                                    .child(Icon::new(AppIcon::Zap).size(px(14.0)))
                                    .child("CREAR NUEVA REGLA AUTOMÁTICA POR EVENTO"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(250.0))
                                            .child(Input::new(&app.automation_rule_name_input).cleanable(true)),
                                    )
                                    .child(
                                        Button::new("create-auto-rule-btn")
                                            .custom(emerald_btn)
                                            .small()
                                            .icon(IconName::Check)
                                            .label("Guardar Regla")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.create_custom_automation_rule(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    // Trigger selection chips + Threshold stepper
                    .child(
                        div()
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
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(pal.text_muted)
                                            .mr_1()
                                            .child("1. Evento:"),
                                    )
                                    .children(AutomationTriggerKind::ALL.into_iter().enumerate().map(
                                        |(t_idx, tk)| {
                                            let sel = draft_trigger == tk;
                                            let b = Button::new(("draft-trig", t_idx))
                                                .xsmall()
                                                .label(tk.label());
                                            let b = if sel {
                                                b.custom(primary_btn)
                                            } else {
                                                b.custom(glass_btn)
                                            };
                                            b.on_click(cx.listener(move |this, _, _, cx| {
                                                this.draft_rule_trigger = tk;
                                                this.draft_rule_threshold = tk.default_threshold();
                                                cx.notify();
                                            }))
                                        },
                                    )),
                            )
                            .when(draft_trigger != AutomationTriggerKind::OnAppStartup, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(pal.text_muted)
                                                .child("Umbral:"),
                                        )
                                        .child(
                                            Button::new("draft-th-dec")
                                                .custom(glass_btn)
                                                .xsmall()
                                                .label("−")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let (min_v, _, step) =
                                                        this.draft_rule_trigger.step_bounds();
                                                    this.draft_rule_threshold = this
                                                        .draft_rule_threshold
                                                        .saturating_sub(step)
                                                        .max(min_v);
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(6.0))
                                                .bg(pal.surface_elevated)
                                                .border_1()
                                                .border_color(pal.accent_cpu.opacity(0.4))
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.accent_cpu)
                                                .child(format!(
                                                    "{} {}",
                                                    draft_thresh,
                                                    draft_trigger.unit()
                                                )),
                                        )
                                        .child(
                                            Button::new("draft-th-inc")
                                                .custom(glass_btn)
                                                .xsmall()
                                                .label("+")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let (_, max_v, step) =
                                                        this.draft_rule_trigger.step_bounds();
                                                    this.draft_rule_threshold =
                                                        (this.draft_rule_threshold + step)
                                                            .min(max_v);
                                                    cx.notify();
                                                })),
                                        ),
                                )
                            }),
                    )
                    // Action selection chips + Cooldown selector
                    .child(
                        div()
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
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(pal.text_muted)
                                            .mr_1()
                                            .child("2. Acción:"),
                                    )
                                    .children(AutomationActionKind::ALL.into_iter().enumerate().map(
                                        |(a_idx, ak)| {
                                            let sel = draft_action == ak;
                                            let b = Button::new(("draft-act", a_idx))
                                                .xsmall()
                                                .label(ak.label());
                                            let b = if sel {
                                                b.custom(emerald_btn)
                                            } else {
                                                b.custom(glass_btn)
                                            };
                                            b.on_click(cx.listener(move |this, _, _, cx| {
                                                this.draft_rule_action = ak;
                                                cx.notify();
                                            }))
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(pal.text_muted)
                                            .child("Espera:"),
                                    )
                                    .children([1u32, 5, 15, 30, 60].into_iter().map(|cd| {
                                        let sel = draft_cd == cd;
                                        let b = Button::new(("draft-cd", cd as usize))
                                            .xsmall()
                                            .label(format!("{cd}m"));
                                        let b = if sel {
                                            b.custom(primary_btn)
                                        } else {
                                            b.custom(glass_btn)
                                        };
                                        b.on_click(cx.listener(move |this, _, _, cx| {
                                            this.draft_rule_cooldown = cd;
                                            cx.notify();
                                        }))
                                    })),
                            ),
                    )
                    // Saved script selector if RunSavedScript is active
                    .when(draft_action == AutomationActionKind::RunSavedScript, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(pal.accent_ram)
                                        .child("Script guardado a disparar:"),
                                )
                                .when(saved_scripts.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.warning)
                                            .child("Aún no tienes scripts guardados en la pestaña Scripts IA."),
                                    )
                                })
                                .children(saved_scripts.iter().enumerate().map(|(s_idx, sc)| {
                                    let sid = sc.id.clone();
                                    let is_sel = draft_script_id.as_deref() == Some(sc.id.as_str())
                                        || (draft_script_id.is_none() && s_idx == 0);
                                    let b = Button::new(("pick-auto-script", s_idx))
                                        .xsmall()
                                        .label(sc.title.clone());
                                    let b = if is_sel {
                                        b.custom(primary_btn)
                                    } else {
                                        b.custom(glass_btn)
                                    };
                                    b.on_click(cx.listener(move |this, _, _, cx| {
                                        this.draft_rule_script_id = Some(sid.clone());
                                        cx.notify();
                                    }))
                                })),
                        )
                    }),
            )
        })
        // 5. Main Split Area: Left = Active Rules (with visible scrollbar), Right = Live Event History
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .gap_3()
                // Left: Configured Rules List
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
                                        .child(Icon::new(AppIcon::Workflow).size(px(13.0)))
                                        .child(format!(
                                            "REGLAS Y EVENTOS ({}) · PERFIL: {}",
                                            rules_snapshot.len(),
                                            active_profile.label().to_uppercase()
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(pal.text_muted)
                                        .child("Ajusta X% / MB / min con − y +"),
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
                                        .id("automation-rules-scroll")
                                        .track_scroll(&app.automation_scroll_handle)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_h_0()
                                        .min_w_0()
                                        .overflow_y_scroll()
                                        .gap_2()
                                        .pr_1()
                                        .children(rules_snapshot.into_iter().enumerate().map(
                                            |(r_idx, rule)| {
                                                let (icon, accent) =
                                                    trigger_visual(rule.trigger, pal);
                                                let running = app
                                                    .automation_runtime
                                                    .is_rule_running(&rule.id);
                                                let cd_rem = app
                                                    .automation_runtime
                                                    .remaining_cooldown_secs(&rule);
                                                let rule_id_step_dec = rule.id.clone();
                                                let rule_id_step_inc = rule.id.clone();
                                                let rule_id_cd = rule.id.clone();
                                                let rule_id_test = rule.id.clone();
                                                let rule_id_toggle = rule.id.clone();
                                                let rule_id_del = rule.id.clone();

                                                let status_badge = if running {
                                                    ("EJECUTANDO...", pal.accent_cpu)
                                                } else if !rule.enabled || !engine_on {
                                                    ("PAUSADA", pal.text_muted)
                                                } else if cd_rem > 0 {
                                                    ("EN ENFRIAMIENTO", pal.warning)
                                                } else {
                                                    ("VIGILANDO", pal.accent_ram)
                                                };

                                                div()
                                                    .id(("auto-rule-item", r_idx))
                                                    .w_full()
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_2()
                                                    .p_3()
                                                    .rounded(px(11.0))
                                                    .bg(pal.surface_elevated)
                                                    .border_1()
                                                    .border_color(if rule.enabled && engine_on {
                                                        accent.opacity(0.42)
                                                    } else {
                                                        pal.border.opacity(0.75)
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
                                                                    .flex_1()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .min_w_0()
                                                                    .child(
                                                                        div()
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .size(px(28.0))
                                                                            .rounded(px(7.0))
                                                                            .flex_shrink_0()
                                                                            .bg(accent.opacity(0.18))
                                                                            .child(
                                                                                Icon::new(icon)
                                                                                    .size(px(14.0))
                                                                                    .text_color(
                                                                                        accent,
                                                                                    ),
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
                                                                                rule.name.clone(),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .px_1p5()
                                                                            .py_0p5()
                                                                            .rounded(px(4.0))
                                                                            .bg(status_badge
                                                                                .1
                                                                                .opacity(0.16))
                                                                            .text_size(px(9.5))
                                                                            .text_color(
                                                                                status_badge.1,
                                                                            )
                                                                            .child(if cd_rem > 0
                                                                                && rule.enabled
                                                                                && engine_on
                                                                            {
                                                                                format!(
                                                                                    "ESPERA {}m {:02}s",
                                                                                    cd_rem / 60,
                                                                                    cd_rem % 60
                                                                                )
                                                                            } else {
                                                                                status_badge
                                                                                    .0
                                                                                    .to_string()
                                                                            }),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_shrink_0()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .child(
                                                                        Button::new((
                                                                            "test-rule",
                                                                            r_idx,
                                                                        ))
                                                                        .custom(glass_btn)
                                                                        .xsmall()
                                                                        .icon(
                                                                            Icon::new(
                                                                                AppIcon::Play,
                                                                            )
                                                                            .size(px(11.0)),
                                                                        )
                                                                        .label(if running {
                                                                            "..."
                                                                        } else {
                                                                            "Probar"
                                                                        })
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  _,
                                                                                  cx| {
                                                                                this.test_automation_rule_now(
                                                                                    &rule_id_test,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )),
                                                                    )
                                                                    .child(
                                                                        Switch::new((
                                                                            "sw-rule", r_idx,
                                                                        ))
                                                                        .checked(rule.enabled)
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  next,
                                                                                  _,
                                                                                  cx| {
                                                                                this.toggle_automation_rule(
                                                                                    &rule_id_toggle,
                                                                                    *next,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )),
                                                                    )
                                                                    .child(
                                                                        Button::new((
                                                                            "del-rule", r_idx,
                                                                        ))
                                                                        .custom(danger_btn)
                                                                        .xsmall()
                                                                        .icon(
                                                                            Icon::new(
                                                                                AppIcon::Trash2,
                                                                            )
                                                                            .size(px(12.0)),
                                                                        )
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  _,
                                                                                  cx| {
                                                                                this.delete_automation_rule(
                                                                                    &rule_id_del,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )),
                                                                    ),
                                                            ),
                                                    )
                                                    // Condition + Inline threshold & cooldown controls
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_3()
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
                                                                            .text_color(pal.text)
                                                                            .truncate()
                                                                            .child(
                                                                                rule.trigger
                                                                                    .format_condition(
                                                                                        rule.threshold,
                                                                                    ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(11.0))
                                                                            .text_color(
                                                                                pal.text_muted,
                                                                            )
                                                                            .truncate()
                                                                            .child(format!(
                                                                                "Acción: {}",
                                                                                rule.action.label()
                                                                            )),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_shrink_0()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .when(
                                                                        rule.trigger
                                                                            != AutomationTriggerKind::OnAppStartup,
                                                                        |d| {
                                                                            d.child(
                                                                                Button::new((
                                                                                    "r-dec", r_idx,
                                                                                ))
                                                                                .custom(glass_btn)
                                                                                .xsmall()
                                                                                .label("−")
                                                                                .on_click(
                                                                                    cx.listener(
                                                                                        move |this,
                                                                                              _,
                                                                                              _,
                                                                                              cx| {
                                                                                            this.adjust_rule_threshold(
                                                                                                &rule_id_step_dec,
                                                                                                false,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    ),
                                                                                ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .px_2()
                                                                                    .py_0p5()
                                                                                    .rounded(px(5.0))
                                                                                    .bg(pal.surface)
                                                                                    .border_1()
                                                                                    .border_color(
                                                                                        accent.opacity(
                                                                                            0.45,
                                                                                        ),
                                                                                    )
                                                                                    .text_xs()
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(
                                                                                        accent,
                                                                                    )
                                                                                    .child(format!(
                                                                                        "{} {}",
                                                                                        rule.threshold,
                                                                                        rule.trigger
                                                                                            .unit()
                                                                                    )),
                                                                            )
                                                                            .child(
                                                                                Button::new((
                                                                                    "r-inc", r_idx,
                                                                                ))
                                                                                .custom(glass_btn)
                                                                                .xsmall()
                                                                                .label("+")
                                                                                .on_click(
                                                                                    cx.listener(
                                                                                        move |this,
                                                                                              _,
                                                                                              _,
                                                                                              cx| {
                                                                                            this.adjust_rule_threshold(
                                                                                                &rule_id_step_inc,
                                                                                                true,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    ),
                                                                                ),
                                                                            )
                                                                        },
                                                                    )
                                                                    .child(
                                                                        Button::new((
                                                                            "r-cd", r_idx,
                                                                        ))
                                                                        .custom(glass_btn)
                                                                        .xsmall()
                                                                        .label(format!(
                                                                            "Espera {}m",
                                                                            rule.cooldown_minutes
                                                                        ))
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  _,
                                                                                  cx| {
                                                                                this.cycle_rule_cooldown(
                                                                                    &rule_id_cd,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )),
                                                                    ),
                                                            ),
                                                    )
                                                    .when_some(
                                                        rule.last_result_summary.as_ref(),
                                                        |d, summary| {
                                                            let ts = rule
                                                                .last_triggered_display
                                                                .clone()
                                                                .unwrap_or_default();
                                                            d.child(
                                                                div()
                                                                    .px_2()
                                                                    .py_1()
                                                                    .rounded(px(6.0))
                                                                    .bg(pal.surface.opacity(0.85))
                                                                    .text_size(px(10.5))
                                                                    .text_color(pal.accent_ram)
                                                                    .child(format!(
                                                                        "Último disparo ({ts}) · {summary} · Total: {}",
                                                                        rule.trigger_count
                                                                    )),
                                                            )
                                                        },
                                                    )
                                            },
                                        )),
                                )
                                // Visible Custom Scrollbar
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
                                ),
                        ),
                )
                // Right: Live Triggered Events Log
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(290.0))
                        .min_w(px(240.0))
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
                                        .child(Icon::new(AppIcon::Activity).size(px(13.0)))
                                        .child("BITÁCORA DE EVENTOS"),
                                )
                                .when(!history_snapshot.is_empty(), |d| {
                                    d.child(
                                        Button::new("clear-auto-hist")
                                            .custom(glass_btn)
                                            .xsmall()
                                            .label("Limpiar")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.config.automation.history.clear();
                                                this.config.save();
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("automation-history-scroll")
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .gap_2()
                                .when(history_snapshot.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .p_3()
                                            .rounded(px(9.0))
                                            .bg(pal.surface_elevated)
                                            .text_xs()
                                            .text_color(pal.text_muted)
                                            .child("Aún no se han disparado eventos en esta sesión. El motor evalúa las métricas cada 2 segundos o puedes pulsar 'Probar' en cualquier regla."),
                                    )
                                })
                                .children(history_snapshot.into_iter().enumerate().map(
                                    |(h_idx, entry)| {
                                        let col = if entry.success {
                                            pal.accent_ram
                                        } else {
                                            pal.danger
                                        };
                                        div()
                                            .id(("auto-hist-row", h_idx))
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
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .truncate()
                                                            .child(entry.rule_name),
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
                                                    .text_color(pal.accent_cpu)
                                                    .child(entry.trigger_detail),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(col)
                                                    .child(entry.action_summary),
                                            )
                                    },
                                )),
                        ),
                ),
        )
}

fn sensor_pill(icon: AppIcon, accent: Hsla, text: String, pal: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded(px(6.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(accent.opacity(0.32))
        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
        .child(div().text_xs().text_color(pal.text).child(text))
}
