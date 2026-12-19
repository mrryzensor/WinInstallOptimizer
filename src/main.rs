#![windows_subsystem = "windows"]

mod ai;
mod automation;
mod disk_cleaner;
mod drivers;
mod icons;
mod installer;
mod metrics;
mod models;
mod optimizer;
mod scripts;
mod ui;
mod user_files;
mod win32;

use crate::icons::AppAssets;
use crate::models::{AppConfig, SystemTelemetry};
use crate::ui::app::WinOptApp;
use gpui::{
    AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gpui_component::Root;
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn main() {
    // 1. Ensure elevated administrator privileges before acquiring the single-instance lock
    if !win32::ensure_elevated_or_relaunch() {
        return;
    }

    // 2. Enforce single instance across the system; bring existing window to front if already open
    let focus_requested = Arc::new(AtomicBool::new(false));
    let Some(_instance_guard) = win32::acquire_single_instance(focus_requested.clone()) else {
        return;
    };

    // 3. Start high-speed native Win32 telemetry sampler thread
    let telemetry = Arc::new(RwLock::new(SystemTelemetry::default()));
    let stop_telemetry = Arc::new(AtomicBool::new(false));
    metrics::start_telemetry_sampler(telemetry.clone(), stop_telemetry.clone());

    let config = AppConfig::load();

    Application::new().with_assets(AppAssets).run(move |cx| {
        gpui_component::init(cx);

        let (win_w, win_h) = if let Some(disp) = cx.displays().first() {
            let s = disp.bounds().size;
            let w = (f32::from(s.width) * 0.88).clamp(640.0, 1180.0);
            let h = ((f32::from(s.height) - 48.0) * 0.90).clamp(480.0, 760.0);
            (w, h)
        } else {
            (980.0, 640.0)
        };

        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("WinInstallOptimizer".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(620.0), px(460.0))),
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            let view = cx.new(|cx| {
                WinOptApp::new(config, telemetry, focus_requested, window, cx)
            });
            let any_view: gpui::AnyView = view.into();
            cx.new(|cx| Root::new(any_view, window, cx))
        })
        .expect("No se pudo abrir la ventana principal");

        win32::apply_app_window_icon_async();
    });

    stop_telemetry.store(true, Ordering::SeqCst);
}
