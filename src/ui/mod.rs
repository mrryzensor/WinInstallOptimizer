pub mod advanced_optimizer_view;
pub mod app;
pub mod automation_view;
pub mod charts;
pub mod desktop_widget;
pub mod disk_cleaner_view;
pub mod drivers_view;
pub mod installer_view;
pub mod optimizer_view;
pub mod scripts_view;
pub mod settings_view;
pub mod user_files_view;
pub mod widgets_view;

use gpui::{App, Hsla, hsla, px};
use gpui_component::button::ButtonCustomVariant;
use gpui_component::{Theme, ThemeMode};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub border: Hsla,
    pub border_glow: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub accent_cpu: Hsla,
    pub accent_gpu: Hsla,
    pub accent_ram: Hsla,
    pub accent_disk: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: hsla(224.0 / 360.0, 0.36, 0.055, 1.0),
            surface: hsla(224.0 / 360.0, 0.30, 0.085, 1.0),
            surface_elevated: hsla(224.0 / 360.0, 0.28, 0.125, 1.0),
            border: hsla(215.0 / 360.0, 0.28, 0.20, 1.0),
            border_glow: hsla(195.0 / 360.0, 0.85, 0.55, 0.45),
            text: hsla(210.0 / 360.0, 0.30, 0.96, 1.0),
            text_muted: hsla(215.0 / 360.0, 0.20, 0.62, 1.0),
            accent_cpu: hsla(195.0 / 360.0, 0.96, 0.56, 1.0),
            accent_gpu: hsla(268.0 / 360.0, 0.90, 0.68, 1.0),
            accent_ram: hsla(158.0 / 360.0, 0.88, 0.48, 1.0),
            accent_disk: hsla(34.0 / 360.0, 0.95, 0.58, 1.0),
            success: hsla(154.0 / 360.0, 0.78, 0.48, 1.0),
            warning: hsla(38.0 / 360.0, 0.94, 0.58, 1.0),
            danger: hsla(352.0 / 360.0, 0.84, 0.60, 1.0),
        }
    } else {
        Palette {
            bg: hsla(216.0 / 360.0, 0.30, 0.965, 1.0),
            surface: hsla(0.0, 0.0, 1.0, 1.0),
            surface_elevated: hsla(216.0 / 360.0, 0.26, 0.94, 1.0),
            border: hsla(216.0 / 360.0, 0.20, 0.84, 1.0),
            border_glow: hsla(200.0 / 360.0, 0.85, 0.48, 0.40),
            text: hsla(224.0 / 360.0, 0.34, 0.11, 1.0),
            text_muted: hsla(218.0 / 360.0, 0.15, 0.44, 1.0),
            accent_cpu: hsla(198.0 / 360.0, 0.92, 0.44, 1.0),
            accent_gpu: hsla(266.0 / 360.0, 0.82, 0.54, 1.0),
            accent_ram: hsla(160.0 / 360.0, 0.82, 0.36, 1.0),
            accent_disk: hsla(32.0 / 360.0, 0.92, 0.46, 1.0),
            success: hsla(154.0 / 360.0, 0.74, 0.36, 1.0),
            warning: hsla(36.0 / 360.0, 0.92, 0.46, 1.0),
            danger: hsla(352.0 / 360.0, 0.76, 0.50, 1.0),
        }
    }
}

/// Applies custom cyber-obsidian / electric-cyan design tokens onto gpui-component's global Theme
/// so buttons, switches, checkboxes, inputs, and progress bars never use generic monochrome defaults.
pub fn apply_futuristic_theme(cx: &mut App, dark: bool) {
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);

    let pal = palette(dark);
    let theme = Theme::global_mut(cx);
    theme.radius = px(9.0);
    theme.radius_lg = px(14.0);
    theme.colors.background = pal.bg;
    theme.colors.foreground = pal.text;
    theme.colors.border = pal.border;
    theme.colors.primary = if dark {
        hsla(202.0 / 360.0, 0.92, 0.46, 1.0)
    } else {
        hsla(205.0 / 360.0, 0.90, 0.45, 1.0)
    };
    theme.colors.primary_hover = hsla(199.0 / 360.0, 0.94, 0.52, 1.0);
    theme.colors.primary_active = hsla(204.0 / 360.0, 0.90, 0.40, 1.0);
    theme.colors.primary_foreground = hsla(0.0, 0.0, 1.0, 1.0);
    theme.colors.secondary = pal.surface_elevated;
    theme.colors.secondary_hover = if dark {
        hsla(222.0 / 360.0, 0.30, 0.18, 1.0)
    } else {
        hsla(216.0 / 360.0, 0.24, 0.88, 1.0)
    };
    theme.colors.secondary_active = pal.surface;
    theme.colors.secondary_foreground = pal.text;
    theme.colors.accent = pal.accent_cpu.opacity(0.16);
    theme.colors.accent_foreground = pal.text;
    theme.colors.muted = pal.surface_elevated;
    theme.colors.muted_foreground = pal.text_muted;
    theme.colors.input = pal.border;
    theme.colors.ring = pal.accent_cpu;
    theme.colors.progress_bar = pal.accent_ram;
    theme.colors.switch = if dark {
        hsla(222.0 / 360.0, 0.25, 0.24, 1.0)
    } else {
        hsla(216.0 / 360.0, 0.18, 0.78, 1.0)
    };
    theme.colors.success = pal.success;
    theme.colors.warning = pal.warning;
    theme.colors.danger = pal.danger;
}

pub fn cyber_btn_primary(pal: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(hsla(202.0 / 360.0, 0.88, 0.44, 0.26))
        .foreground(pal.text)
        .border(pal.accent_cpu.opacity(0.65))
        .hover(hsla(200.0 / 360.0, 0.92, 0.50, 0.38))
        .active(hsla(202.0 / 360.0, 0.90, 0.40, 0.48))
}

pub fn cyber_btn_emerald(pal: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(pal.accent_ram.opacity(0.20))
        .foreground(pal.text)
        .border(pal.accent_ram.opacity(0.60))
        .hover(pal.accent_ram.opacity(0.32))
        .active(pal.accent_ram.opacity(0.42))
}

pub fn cyber_btn_glass(pal: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(pal.surface_elevated.opacity(0.85))
        .foreground(pal.text)
        .border(pal.border.opacity(0.95))
        .hover(pal.accent_cpu.opacity(0.14))
        .active(pal.accent_cpu.opacity(0.24))
}

pub fn cyber_btn_warning(pal: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(pal.warning.opacity(0.18))
        .foreground(pal.text)
        .border(pal.warning.opacity(0.55))
        .hover(pal.warning.opacity(0.30))
        .active(pal.warning.opacity(0.40))
}

pub fn cyber_btn_danger(pal: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(pal.danger.opacity(0.20))
        .foreground(pal.text)
        .border(pal.danger.opacity(0.60))
        .hover(pal.danger.opacity(0.32))
        .active(pal.danger.opacity(0.42))
}
