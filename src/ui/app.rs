use crate::ai::{self, AiStreamEvent};
use crate::automation::{self, AutomationCompletion, AutomationRuntime};
use crate::disk_cleaner::{self, DiskCleanerEvent};
use crate::drivers::{self, DriverEvent};
use crate::icons::AppIcon;
use crate::installer::{self, InstallerEvent, QueueControl, ScanEvent};
use crate::models::{
    ActiveTab, AppConfig, AutomationActionKind, AutomationEventLog, AutomationProfilePreset,
    AutomationRule, AutomationTriggerKind, DiskCleanerSubTab, DriverItemInfo, DriveVolumeInfo,
    DuplicateGroup, FolderHotspot, InstallerItem, InstallerStatus, JunkCategoryItem,
    LargeFileEntry, OptimizationAction, RamCleanResult, SavedScript, ScriptLanguage,
    SystemSnapshot, SystemTelemetry, UserFolderInfo, WindowsUserProfile, format_bytes_human,
};
use crate::optimizer;
use crate::scripts::{self, ScriptRunEvent};
use crate::ui::advanced_optimizer_view::render_advanced_optimizer_view;
use crate::ui::automation_view::render_automation_view;
use crate::ui::charts::minimalist_area_chart;
use crate::ui::desktop_widget::{
    DesktopWidgetView, WidgetBridge, WidgetCommand, compute_widget_size,
};
use crate::ui::disk_cleaner_view::render_disk_cleaner_view;
use crate::ui::drivers_view::render_drivers_view;
use crate::ui::installer_view::render_installer_view;
use crate::ui::optimizer_view::render_metrics_and_ram_view;
use crate::ui::scripts_view::render_script_generator_view;
use crate::ui::settings_view::render_settings_view;
use crate::ui::user_files_view::render_user_files_view;
use crate::user_files::{self, UserFilesEvent};
use crate::ui::widgets_view::render_widgets_view;
use crate::ui::{
    Palette, apply_futuristic_theme, cyber_btn_emerald, cyber_btn_glass, cyber_btn_primary,
    palette,
};
use crate::win32;
use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::InputState;
use gpui_component::notification::Notification;
use gpui_component::{Icon, IconName, Root, Sizable, TitleBar, WindowExt};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct AttachedScriptImage {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub gpui_image: std::sync::Arc<gpui::Image>,
}

pub struct WinOptApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub telemetry: Arc<RwLock<SystemTelemetry>>,
    pub last_ram_clean: Option<RamCleanResult>,
    pub is_cleaning_ram: bool,
    pub installers: Vec<InstallerItem>,
    pub visible_installer_limit: usize,
    pub installer_scroll_handle: ScrollHandle,
    pub examples_scroll_handle: ScrollHandle,
    pub script_attached_image: Option<AttachedScriptImage>,
    pub script_image_preview_open: bool,
    pub is_scanning: bool,
    pub scan_rx: Option<Receiver<ScanEvent>>,
    pub scan_prev_selection: HashMap<String, (bool, usize)>,
    pub is_installing: bool,
    pub queue_control: Option<QueueControl>,
    pub installer_rx: Option<Receiver<InstallerEvent>>,
    pub installer_logs: Vec<String>,
    pub search_input: Entity<InputState>,
    pub editing_args_id: Option<String>,
    pub args_input: Entity<InputState>,
    pub opt_actions: Vec<OptimizationAction>,
    pub snapshots: Vec<SystemSnapshot>,
    pub opt_logs: Vec<String>,
    pub is_analyzing_opt: bool,
    pub is_applying_opt: bool,
    pub widget_window: Option<WindowHandle<DesktopWidgetView>>,
    pub widget_bridge: Arc<RwLock<WidgetBridge>>,
    pub script_language: ScriptLanguage,
    pub script_prompt_input: Entity<InputState>,
    pub script_search_input: Entity<InputState>,
    pub script_code_input: Entity<InputState>,
    pub is_generating_script: bool,
    pub ai_stream_rx: Option<Receiver<AiStreamEvent>>,
    pub ai_stream_buffer: String,
    pub ai_status_message: Option<String>,
    pub is_running_script: bool,
    pub script_run_rx: Option<Receiver<ScriptRunEvent>>,
    pub script_cancel_flag: Option<Arc<AtomicBool>>,
    pub script_output_logs: Vec<String>,
    pub ai_key_inputs: Vec<Entity<InputState>>,
    pub ai_extra_key_inputs: Vec<Entity<InputState>>,
    pub fetching_models_idx: Option<usize>,
    pub automation_runtime: AutomationRuntime,
    pub automation_tx: mpsc::Sender<AutomationCompletion>,
    pub automation_rx: Receiver<AutomationCompletion>,
    pub automation_scroll_handle: ScrollHandle,
    pub show_automation_builder: bool,
    pub automation_rule_name_input: Entity<InputState>,
    pub draft_rule_trigger: AutomationTriggerKind,
    pub draft_rule_threshold: u32,
    pub draft_rule_action: AutomationActionKind,
    pub draft_rule_cooldown: u32,
    pub draft_rule_script_id: Option<String>,
    pub disk_sub_tab: DiskCleanerSubTab,
    pub disk_volumes: Vec<DriveVolumeInfo>,
    pub disk_scan_root: std::path::PathBuf,
    pub disk_junk_items: Vec<JunkCategoryItem>,
    pub disk_large_files: Vec<LargeFileEntry>,
    pub disk_visible_large_limit: usize,
    pub disk_large_min_mb: u64,
    pub disk_duplicates: Vec<DuplicateGroup>,
    pub disk_dup_min_mb: u64,
    pub disk_dup_custom_roots: Vec<std::path::PathBuf>,
    pub disk_hotspots: Vec<FolderHotspot>,
    pub disk_hiberfil_bytes: u64,
    pub disk_is_busy: bool,
    pub disk_status_msg: Option<String>,
    pub disk_cancel_flag: Option<Arc<AtomicBool>>,
    pub disk_tx: mpsc::Sender<DiskCleanerEvent>,
    pub disk_rx: Receiver<DiskCleanerEvent>,
    pub disk_junk_scroll: ScrollHandle,
    pub disk_large_scroll: ScrollHandle,
    pub disk_dup_scroll: ScrollHandle,
    pub disk_initial_scanned: bool,
    pub installed_drivers: Vec<DriverItemInfo>,
    pub drivers_is_busy: bool,
    pub drivers_status_msg: Option<String>,
    pub drivers_logs: Vec<String>,
    pub drivers_tx: mpsc::Sender<DriverEvent>,
    pub drivers_rx: Receiver<DriverEvent>,
    pub drivers_list_scroll: ScrollHandle,
    pub drivers_search_input: Entity<InputState>,
    pub drivers_initial_scanned: bool,
    pub windows_users: Vec<WindowsUserProfile>,
    pub user_folders: Vec<UserFolderInfo>,
    pub user_files_is_busy: bool,
    pub user_files_status_msg: Option<String>,
    pub user_files_tx: mpsc::Sender<UserFilesEvent>,
    pub user_files_rx: Receiver<UserFilesEvent>,
    pub user_files_scroll: ScrollHandle,
    pub user_files_initial_scanned: bool,
    pub sidebar_nav_scroll: ScrollHandle,
    pub sidebar_dragging_scroll: bool,
    focus_requested: Arc<AtomicBool>,
}

impl WinOptApp {
    pub fn new(
        config: AppConfig,
        telemetry: Arc<RwLock<SystemTelemetry>>,
        focus_requested: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        apply_futuristic_theme(cx, config.dark_mode);

        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar instalador..."));
        let args_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Comodín silencioso (ej. /S)"));
        let ai_extra_key_inputs: Vec<Entity<InputState>> = config
            .ai
            .providers
            .iter()
            .map(|_| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(true)
                        .placeholder("Agregar otra API Key de respaldo...")
                })
            })
            .collect();

        let script_prompt_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Describe el script que necesitas (ej. Limpiar caché DNS y reiniciar adaptador Wi-Fi)...")
        });
        let script_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Buscar script...")
        });

        let automation_rule_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Nombre de la regla (ej. Limpiar RAM al 82%)...")
        });
        let (automation_tx, automation_rx) = mpsc::channel();
        let (disk_tx, disk_rx) = mpsc::channel();
        let (drivers_tx, drivers_rx) = mpsc::channel();
        let (user_files_tx, user_files_rx) = mpsc::channel();
        let drivers_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filtrar driver o proveedor...")
        });
        let disk_volumes = disk_cleaner::list_drive_volumes();
        let default_disk_root = disk_volumes
            .first()
            .map(|v| std::path::PathBuf::from(&v.root))
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\"));

        let script_code_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder("# El script generado o de ejemplo aparecerá aquí en tiempo real...")
        });
        let ai_key_inputs: Vec<Entity<InputState>> = config
            .ai
            .providers
            .iter()
            .map(|p| {
                let initial = p.api_key.clone();
                cx.new(|cx| {
                    let mut st = InputState::new(window, cx)
                        .masked(true)
                        .placeholder("Pega tu API Key aquí...");
                    if !initial.is_empty() {
                        st.set_value(initial, window, cx);
                    }
                    st
                })
            })
            .collect();
        let main_win_handle = window.window_handle();

        let bridge = Arc::new(RwLock::new(WidgetBridge {
            config: config.widget.clone(),
            dark_mode: config.dark_mode,
            last_ram_clean: None,
            is_cleaning: false,
            pending_command: None,
        }));

        let snapshots = optimizer::load_snapshots();

        cx.subscribe_in(
            &script_prompt_input,
            window,
            |this, state, ev: &gpui_component::input::InputEvent, window, cx| {
                if matches!(ev, gpui_component::input::InputEvent::Change) {
                    let raw = state.read(cx).value().trim().trim_matches('"').to_string();
                    let p = std::path::Path::new(&raw);
                    if !raw.is_empty()
                        && p.is_file()
                        && matches!(
                            p.extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.to_lowercase())
                                .as_deref(),
                            Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
                        )
                    {
                        this.attach_script_image_from_path(p, window, cx);
                        state.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                }
            },
        )
        .detach();

        let mut app = Self {
            config: config.clone(),
            active_tab: ActiveTab::Installer,
            telemetry,
            last_ram_clean: None,
            is_cleaning_ram: false,
            installers: Vec::new(),
            visible_installer_limit: 20,
            installer_scroll_handle: ScrollHandle::new(),
            examples_scroll_handle: ScrollHandle::new(),
            script_attached_image: None,
            script_image_preview_open: false,
            is_scanning: false,
            scan_rx: None,
            scan_prev_selection: HashMap::new(),
            is_installing: false,
            queue_control: None,
            installer_rx: None,
            installer_logs: Vec::new(),
            search_input,
            editing_args_id: None,
            args_input,
            opt_actions: Vec::new(),
            snapshots,
            opt_logs: Vec::new(),
            is_analyzing_opt: false,
            is_applying_opt: false,
            widget_window: None,
            widget_bridge: bridge,
            script_language: ScriptLanguage::PowerShell,
            script_prompt_input,
            script_search_input,
            script_code_input,
            is_generating_script: false,
            ai_stream_rx: None,
            ai_stream_buffer: String::new(),
            ai_status_message: None,
            is_running_script: false,
            script_run_rx: None,
            script_cancel_flag: None,
            script_output_logs: Vec::new(),
            ai_key_inputs,
            ai_extra_key_inputs,
            fetching_models_idx: None,
            automation_runtime: AutomationRuntime::new(),
            automation_tx,
            automation_rx,
            automation_scroll_handle: ScrollHandle::new(),
            show_automation_builder: false,
            automation_rule_name_input,
            draft_rule_trigger: AutomationTriggerKind::RamUsageAbove,
            draft_rule_threshold: 80,
            draft_rule_action: AutomationActionKind::OptimizeRam,
            draft_rule_cooldown: 5,
            draft_rule_script_id: None,
            disk_sub_tab: DiskCleanerSubTab::QuickJunk,
            disk_volumes,
            disk_scan_root: default_disk_root,
            disk_junk_items: JunkCategoryItem::default_list(),
            disk_large_files: Vec::new(),
            disk_visible_large_limit: 40,
            disk_large_min_mb: 100,
            disk_duplicates: Vec::new(),
            disk_dup_min_mb: 5,
            disk_dup_custom_roots: Vec::new(),
            disk_hotspots: Vec::new(),
            disk_hiberfil_bytes: 0,
            disk_is_busy: false,
            disk_status_msg: None,
            disk_cancel_flag: None,
            disk_tx,
            disk_rx,
            disk_junk_scroll: ScrollHandle::new(),
            disk_large_scroll: ScrollHandle::new(),
            disk_dup_scroll: ScrollHandle::new(),
            disk_initial_scanned: false,
            installed_drivers: Vec::new(),
            drivers_is_busy: false,
            drivers_status_msg: None,
            drivers_logs: Vec::new(),
            drivers_tx,
            drivers_rx,
            drivers_list_scroll: ScrollHandle::new(),
            drivers_search_input,
            drivers_initial_scanned: false,
            windows_users: Vec::new(),
            user_folders: Vec::new(),
            user_files_is_busy: false,
            user_files_status_msg: None,
            user_files_tx,
            user_files_rx,
            user_files_scroll: ScrollHandle::new(),
            user_files_initial_scanned: false,
            sidebar_nav_scroll: ScrollHandle::new(),
            sidebar_dragging_scroll: false,
            focus_requested,
        };

        if !config.installer.folders.is_empty() {
            app.rescan_installers(cx);
        }
        if config.widget.enabled {
            app.open_widget_window(cx);
        }

        // Periodic UI sync loop (streaming scan batches, HUD metrics, installer events, widget IPC)
        cx.spawn(async move |this, cx| {
            let mut last_hud_tick = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;

                let ok = this.update(cx, |this, cx| {
                    let mut should_notify = false;

                    if this.focus_requested.swap(false, Ordering::SeqCst) {
                        win32::focus_window_by_title("WinInstallOptimizer");
                    }

                    // Drain streaming installer scan batches (N by N) without blocking UI
                    let mut scan_batches = Vec::new();
                    let mut scan_done = false;
                    if let Some(ref rx) = this.scan_rx {
                        // Cap per-tick batches so UI stays ultra-responsive
                        for _ in 0..4 {
                            match rx.try_recv() {
                                Ok(ScanEvent::Batch(chunk)) => scan_batches.push(chunk),
                                Ok(ScanEvent::Finished) => {
                                    scan_done = true;
                                    break;
                                }
                                Err(_) => break,
                            }
                        }
                    }
                    if !scan_batches.is_empty() {
                        should_notify = true;
                        for mut chunk in scan_batches {
                            for item in &mut chunk {
                                if let Some(&(sel, ord)) = this.scan_prev_selection.get(&item.id) {
                                    item.selected = sel;
                                    item.order = ord;
                                }
                            }
                            this.installers.extend(chunk);
                        }
                        this.installers.sort_by_key(|i| i.order);
                    }
                    if scan_done {
                        this.is_scanning = false;
                        this.scan_rx = None;
                        this.scan_prev_selection.clear();
                        for (idx, it) in this.installers.iter_mut().enumerate() {
                            it.order = idx;
                        }
                        should_notify = true;
                    }

                    // Handle commands sent from floating desktop widget
                    let cmd = this.widget_bridge.write().pending_command.take();
                    if let Some(cmd) = cmd {
                        match cmd {
                            WidgetCommand::OpenMainApp => {
                                win32::focus_window_by_title("WinInstallOptimizer");
                            }
                            WidgetCommand::OpenAdvancedOptimizer => {
                                this.active_tab = ActiveTab::AdvancedOptimizer;
                                win32::focus_window_by_title("WinInstallOptimizer");
                                should_notify = true;
                            }
                            WidgetCommand::CloseWidget => {
                                this.config.widget.enabled = false;
                                this.config.save();
                                this.widget_window = None;
                                should_notify = true;
                            }
                            WidgetCommand::ToggleAlwaysOnTop(val) => {
                                this.config.widget.always_on_top = val;
                                this.config.save();
                                should_notify = true;
                            }
                        }
                    }

                    // Sync RAM result if widget performed a cleanup
                    let bridge_clean = this.widget_bridge.read().last_ram_clean.clone();
                    if let Some(res) = bridge_clean {
                        let changed = this
                            .last_ram_clean
                            .as_ref()
                            .map(|prev| prev.timestamp != res.timestamp)
                            .unwrap_or(true);
                        if changed {
                            this.last_ram_clean = Some(res);
                            should_notify = true;
                        }
                    }

                    // Drain installer execution events
                    let mut drained = Vec::new();
                    if let Some(ref rx) = this.installer_rx {
                        while let Ok(ev) = rx.try_recv() {
                            drained.push(ev);
                        }
                    }
                    if !drained.is_empty() {
                        should_notify = true;
                        for ev in drained {
                            match ev {
                                InstallerEvent::StatusChanged {
                                    id,
                                    status,
                                    duration_secs,
                                } => {
                                    if let Some(item) =
                                        this.installers.iter_mut().find(|i| i.id == id)
                                    {
                                        item.status = status;
                                        item.duration_secs = duration_secs;
                                    }
                                }
                                InstallerEvent::Log(line) => {
                                    this.installer_logs.push(line);
                                    if this.installer_logs.len() > 100 {
                                        this.installer_logs.remove(0);
                                    }
                                }
                                InstallerEvent::QueueFinished => {
                                    this.is_installing = false;
                                    this.queue_control = None;
                                    this.installer_rx = None;
                                }
                            }
                        }
                    }

                    // Always keep the futuristic HUD metrics strip live across all tabs (~900ms)
                    if last_hud_tick.elapsed() >= Duration::from_millis(900) {
                        last_hud_tick = Instant::now();
                        should_notify = true;
                    }

                    // Auto-expand installer list when scrolling near bottom (or dragging scrollbar)
                    if this.active_tab == ActiveTab::Installer && this.check_scroll_load_more() {
                        should_notify = true;
                    }

                    // Drain AI script generation stream (real-time visualization)
                    let mut ai_events = Vec::new();
                    if let Some(ref rx) = this.ai_stream_rx {
                        while let Ok(ev) = rx.try_recv() {
                            ai_events.push(ev);
                        }
                    }
                    let mut stream_text_updated = false;
                    if !ai_events.is_empty() {
                        should_notify = true;
                        for ev in ai_events {
                            match ev {
                                AiStreamEvent::Reset => {
                                    this.ai_stream_buffer.clear();
                                    stream_text_updated = true;
                                }
                                AiStreamEvent::Status(msg) => {
                                    this.ai_status_message = Some(msg);
                                }
                                AiStreamEvent::Chunk(chunk) => {
                                    this.ai_stream_buffer.push_str(&chunk);
                                    stream_text_updated = true;
                                }
                                AiStreamEvent::Done { provider, model } => {
                                    this.is_generating_script = false;
                                    this.ai_stream_rx = None;
                                    let code = ai::strip_markdown_code_fences(&this.ai_stream_buffer);
                                    this.ai_stream_buffer = code.clone();
                                    stream_text_updated = true;
                                    if !code.is_empty() {
                                        let prompt = this
                                            .script_prompt_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        let title = if prompt.is_empty() {
                                            "Script generado con IA".to_string()
                                        } else {
                                            let mut t: String = prompt.chars().take(42).collect();
                                            if prompt.chars().count() > 42 {
                                                t.push('…');
                                            }
                                            t
                                        };
                                        let id = format!(
                                            "{}",
                                            std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .unwrap_or_default()
                                                .as_millis()
                                        );
                                        this.config.saved_scripts.insert(
                                            0,
                                            SavedScript {
                                                id,
                                                title,
                                                prompt,
                                                language: this.script_language,
                                                code,
                                                provider: provider.clone(),
                                                model: model.clone(),
                                            },
                                        );
                                        this.config.save();
                                    }
                                    this.ai_status_message = Some(format!(
                                        "Generado con {provider} ({model})"
                                    ));
                                }
                                AiStreamEvent::Error(err) => {
                                    this.is_generating_script = false;
                                    this.ai_stream_rx = None;
                                    this.ai_status_message = Some(err);
                                }
                            }
                        }
                    }

                    // Drain live script execution output
                    let mut run_events = Vec::new();
                    if let Some(ref rx) = this.script_run_rx {
                        while let Ok(ev) = rx.try_recv() {
                            run_events.push(ev);
                        }
                    }
                    if !run_events.is_empty() {
                        should_notify = true;
                        for ev in run_events {
                            match ev {
                                ScriptRunEvent::Output(line) => {
                                    this.script_output_logs.push(line);
                                    if this.script_output_logs.len() > 300 {
                                        this.script_output_logs.remove(0);
                                    }
                                }
                                ScriptRunEvent::Finished(code) => {
                                    this.is_running_script = false;
                                    this.script_run_rx = None;
                                    this.script_cancel_flag = None;
                                    this.script_output_logs.push(format!(
                                        "[Finalizado con código de salida {code}]"
                                    ));
                                }
                                ScriptRunEvent::Error(err) => {
                                    this.is_running_script = false;
                                    this.script_run_rx = None;
                                    this.script_cancel_flag = None;
                                    this.script_output_logs.push(format!("[ERR] {err}"));
                                }
                            }
                        }
                    }

                    let code_snapshot = if stream_text_updated {
                        Some((this.script_code_input.clone(), this.ai_stream_buffer.clone()))
                    } else {
                        None
                    };

                    // Evaluate event-driven automation rules against real-time system metrics
                    let latest_metrics = this.telemetry.read().latest;
                    this.automation_runtime.evaluate_tick(
                        &this.config.automation,
                        &latest_metrics,
                        &this.config.saved_scripts,
                        &this.automation_tx,
                    );

                    // Drain completed automation actions
                    let mut auto_toasts: Vec<(bool, String)> = Vec::new();
                    while let Ok(done) = this.automation_rx.try_recv() {
                        should_notify = true;
                        this.automation_runtime.mark_finished(&done.rule_id);
                        if let Some(ram_res) = done.ram_result {
                            this.last_ram_clean = Some(ram_res);
                        }
                        if let Some(rule) = this
                            .config
                            .automation
                            .rules
                            .iter_mut()
                            .find(|r| r.id == done.rule_id)
                        {
                            rule.trigger_count += 1;
                            rule.last_triggered_display = Some(done.timestamp.clone());
                            rule.last_result_summary = Some(done.action_summary.clone());
                        }
                        if this.config.automation.notify_on_trigger {
                            auto_toasts.push((
                                done.success,
                                format!("[Auto] {}: {}", done.rule_name, done.action_summary),
                            ));
                        }
                        automation::push_history_log(
                            &mut this.config.automation,
                            AutomationEventLog {
                                timestamp: done.timestamp,
                                rule_name: done.rule_name,
                                trigger_detail: done.trigger_detail,
                                action_summary: done.action_summary,
                                success: done.success,
                            },
                        );
                        this.config.save();
                    }

                    // Auto-expand large files list when scrolling near bottom
                    if this.active_tab == ActiveTab::DiskCleaner
                        && this.disk_sub_tab == DiskCleanerSubTab::LargeFiles
                        && this.check_large_files_scroll_more()
                    {
                        should_notify = true;
                    }

                    // Drain Disk Cleaner background events
                    while let Ok(dev) = this.disk_rx.try_recv() {
                        should_notify = true;
                        match dev {
                            DiskCleanerEvent::Progress(msg) => {
                                this.disk_status_msg = Some(msg);
                            }
                            DiskCleanerEvent::JunkScanDone(results) => {
                                this.disk_is_busy = false;
                                this.disk_cancel_flag = None;
                                let mut total_b = 0u64;
                                for (id, cnt, sz) in results {
                                    total_b += sz;
                                    if let Some(it) =
                                        this.disk_junk_items.iter_mut().find(|i| i.id == id)
                                    {
                                        it.scanned = true;
                                        it.file_count = cnt;
                                        it.size_bytes = sz;
                                    }
                                }
                                this.disk_status_msg = Some(format!(
                                    "Análisis completado: {} detectados en total",
                                    format_bytes_human(total_b)
                                ));
                            }
                            DiskCleanerEvent::JunkCleanDone {
                                deleted_files,
                                freed_bytes,
                                per_category_cleared,
                            } => {
                                this.disk_is_busy = false;
                                this.disk_cancel_flag = None;
                                for cid in per_category_cleared {
                                    if let Some(it) =
                                        this.disk_junk_items.iter_mut().find(|i| i.id == cid)
                                    {
                                        it.file_count = 0;
                                        it.size_bytes = 0;
                                        it.scanned = true;
                                    }
                                }
                                this.disk_volumes = disk_cleaner::list_drive_volumes();
                                let msg = format!(
                                    "Limpieza completada: {} liberados ({deleted_files} archivos eliminados)",
                                    format_bytes_human(freed_bytes)
                                );
                                this.disk_status_msg = Some(msg.clone());
                                auto_toasts.push((true, msg));
                            }
                            DiskCleanerEvent::LargeFilesDone(files) => {
                                this.disk_is_busy = false;
                                this.disk_cancel_flag = None;
                                let count = files.len();
                                let sum: u64 = files.iter().map(|f| f.size_bytes).sum();
                                this.disk_large_files = files;
                                this.disk_visible_large_limit = 40;
                                this.disk_status_msg = Some(format!(
                                    "{count} archivos grandes encontrados ({})",
                                    format_bytes_human(sum)
                                ));
                            }
                            DiskCleanerEvent::DuplicatesDone(groups) => {
                                this.disk_is_busy = false;
                                this.disk_cancel_flag = None;
                                let wasted: u64 = groups
                                    .iter()
                                    .map(|g| {
                                        g.size_bytes.saturating_mul((g.items.len() - 1) as u64)
                                    })
                                    .sum();
                                let g_cnt = groups.len();
                                this.disk_duplicates = groups;
                                this.disk_status_msg = Some(format!(
                                    "{g_cnt} grupos duplicados · {} recuperables",
                                    format_bytes_human(wasted)
                                ));
                            }
                            DiskCleanerEvent::HotspotsDone {
                                hotspots,
                                hiberfil_bytes,
                            } => {
                                this.disk_hotspots = hotspots;
                                this.disk_hiberfil_bytes = hiberfil_bytes;
                            }
                            DiskCleanerEvent::ToolFinished { success, message } => {
                                this.disk_is_busy = false;
                                this.disk_volumes = disk_cleaner::list_drive_volumes();
                                this.disk_status_msg = Some(message.clone());
                                auto_toasts.push((success, message));
                                disk_cleaner::start_hotspots_scan(this.disk_tx.clone());
                            }
                        }
                    }

                    // Drain Driver Backup & Restore background events
                    while let Ok(dev) = this.drivers_rx.try_recv() {
                        should_notify = true;
                        match dev {
                            DriverEvent::Progress(msg) => {
                                this.drivers_status_msg = Some(msg);
                            }
                            DriverEvent::Log(line) => {
                                this.drivers_logs.push(line);
                                if this.drivers_logs.len() > 200 {
                                    this.drivers_logs.remove(0);
                                }
                            }
                            DriverEvent::InstalledLoaded(list) => {
                                this.drivers_is_busy = false;
                                let cnt = list.len();
                                this.installed_drivers = list;
                                this.drivers_status_msg = Some(format!(
                                    "{cnt} controladores de terceros detectados"
                                ));
                            }
                            DriverEvent::BackupDone(rec) => {
                                this.drivers_is_busy = false;
                                let msg = format!(
                                    "Respaldo completado: {} drivers ({}) en {}",
                                    rec.driver_count,
                                    format_bytes_human(rec.total_size_bytes),
                                    rec.label
                                );
                                this.config.drivers.history.insert(0, rec);
                                this.config.save();
                                this.drivers_status_msg = Some(msg.clone());
                                auto_toasts.push((true, msg));
                            }
                            DriverEvent::RestoreDone { summary, .. } => {
                                this.drivers_is_busy = false;
                                this.drivers_status_msg = Some(summary.clone());
                                auto_toasts.push((true, summary));
                            }
                            DriverEvent::Error(err) => {
                                this.drivers_is_busy = false;
                                this.drivers_status_msg = Some(err.clone());
                                auto_toasts.push((false, err));
                            }
                        }
                    }

                    // Drain User Files Backup / Move & Link background events
                    while let Ok(ev) = this.user_files_rx.try_recv() {
                        should_notify = true;
                        match ev {
                            UserFilesEvent::Progress(msg) => {
                                this.user_files_status_msg = Some(msg);
                            }
                            UserFilesEvent::Log(line) => {
                                this.user_files_status_msg = Some(line);
                            }
                            UserFilesEvent::FoldersScanned { users, folders } => {
                                this.user_files_is_busy = false;
                                let u_cnt = users.len();
                                let f_cnt = folders.len();
                                this.windows_users = users;
                                this.user_folders = folders;
                                this.user_files_status_msg = Some(format!(
                                    "{u_cnt} usuarios · {f_cnt} carpetas escaneadas"
                                ));
                            }
                            UserFilesEvent::ActionFinished {
                                history_entries,
                                summary,
                            } => {
                                this.user_files_is_busy = false;
                                for entry in history_entries.into_iter().rev() {
                                    this.config.user_files.history.insert(0, entry);
                                }
                                if this.config.user_files.history.len() > 60 {
                                    this.config.user_files.history.truncate(60);
                                }
                                this.config.save();
                                this.user_files_status_msg = Some(summary.clone());
                                auto_toasts.push((true, summary));
                                // Refresh folder links/sizes automatically after move/restore
                                user_files::start_scan_all_users_and_folders(
                                    this.user_files_tx.clone(),
                                );
                            }
                            UserFilesEvent::Error(err) => {
                                this.user_files_is_busy = false;
                                this.user_files_status_msg = Some(err.clone());
                                auto_toasts.push((false, err));
                            }
                        }
                    }

                    if should_notify {
                        cx.notify();
                    }
                    (code_snapshot, auto_toasts)
                });

                match ok {
                    Ok((code_snap, auto_toasts)) => {
                        if code_snap.is_some() || !auto_toasts.is_empty() {
                            let _ = main_win_handle.update(cx, |_, window, cx| {
                                if let Some((code_entity, text)) = code_snap {
                                    code_entity.update(cx, |state, cx| {
                                        state.set_value(text, window, cx);
                                    });
                                }
                                for (success, msg) in auto_toasts {
                                    if success {
                                        window.push_notification(Notification::success(msg), cx);
                                    } else {
                                        window.push_notification(Notification::warning(msg), cx);
                                    }
                                }
                            });
                        }
                    }
                    Err(_) => break,
                }
            }
        })
        .detach();

        app
    }

    pub fn toggle_theme(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.config.dark_mode = !self.config.dark_mode;
        self.config.save();
        apply_futuristic_theme(cx, self.config.dark_mode);
        self.widget_bridge.write().dark_mode = self.config.dark_mode;
        if let Some(ref handle) = self.widget_window {
            let _ = handle.update(cx, |_, _, cx| cx.notify());
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.config.sidebar_collapsed = !self.config.sidebar_collapsed;
        self.config.save();
        cx.notify();
    }

    pub fn scroll_sidebar_to_pointer_y(&mut self, pointer_y: f32) {
        let bounds = self.sidebar_nav_scroll.bounds();
        let top_y = f32::from(bounds.origin.y);
        let view_h = f32::from(bounds.size.height).max(1.0);
        let max_h = f32::from(self.sidebar_nav_scroll.max_offset().height);
        if max_h <= 0.5 {
            return;
        }
        let total_h = (view_h + max_h).max(1.0);
        let thumb_ratio = (view_h / total_h).clamp(0.15, 1.0);
        let thumb_h = (view_h * thumb_ratio).max(24.0).min(view_h);
        let usable = (view_h - thumb_h).max(1.0);
        let rel = (pointer_y - top_y - thumb_h * 0.5).clamp(0.0, usable);
        let target_y = (rel / usable) * max_h;
        self.sidebar_nav_scroll
            .set_offset(gpui::point(px(0.0), px(-target_y)));
    }

    pub fn apply_automation_profile(
        &mut self,
        preset: AutomationProfilePreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.automation.active_profile = preset;
        self.config.automation.rules = preset.preset_rules();
        self.config.save();
        window.push_notification(
            Notification::success(format!("Perfil activado: {}", preset.label())),
            cx,
        );
        cx.notify();
    }

    pub fn toggle_automation_rule(&mut self, rule_id: &str, enabled: bool, cx: &mut Context<Self>) {
        if let Some(r) = self
            .config
            .automation
            .rules
            .iter_mut()
            .find(|r| r.id == rule_id)
        {
            r.enabled = enabled;
            self.config.automation.active_profile = AutomationProfilePreset::Custom;
            self.config.save();
        }
        cx.notify();
    }

    pub fn adjust_rule_threshold(&mut self, rule_id: &str, increase: bool, cx: &mut Context<Self>) {
        if let Some(r) = self
            .config
            .automation
            .rules
            .iter_mut()
            .find(|r| r.id == rule_id)
        {
            let (min_v, max_v, step) = r.trigger.step_bounds();
            r.threshold = if increase {
                (r.threshold + step).min(max_v)
            } else {
                r.threshold.saturating_sub(step).max(min_v)
            };
            self.config.automation.active_profile = AutomationProfilePreset::Custom;
            self.config.save();
        }
        cx.notify();
    }

    pub fn cycle_rule_cooldown(&mut self, rule_id: &str, cx: &mut Context<Self>) {
        const STEPS: [u32; 6] = [1, 3, 5, 15, 30, 60];
        if let Some(r) = self
            .config
            .automation
            .rules
            .iter_mut()
            .find(|r| r.id == rule_id)
        {
            let next = STEPS
                .iter()
                .copied()
                .find(|&s| s > r.cooldown_minutes)
                .unwrap_or(STEPS[0]);
            r.cooldown_minutes = next;
            self.config.automation.active_profile = AutomationProfilePreset::Custom;
            self.config.save();
        }
        cx.notify();
    }

    pub fn delete_automation_rule(&mut self, rule_id: &str, cx: &mut Context<Self>) {
        self.config.automation.rules.retain(|r| r.id != rule_id);
        self.config.automation.active_profile = AutomationProfilePreset::Custom;
        self.config.save();
        cx.notify();
    }

    pub fn test_automation_rule_now(&mut self, rule_id: &str, cx: &mut Context<Self>) {
        if let Some(rule) = self
            .config
            .automation
            .rules
            .iter()
            .find(|r| r.id == rule_id)
            .cloned()
        {
            self.automation_runtime.trigger_rule_now(
                &rule,
                &self.config.saved_scripts,
                &self.automation_tx,
            );
            cx.notify();
        }
    }

    pub fn create_custom_automation_rule(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw_name = self
            .automation_rule_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let name = if raw_name.is_empty() {
            format!(
                "{} -> {}",
                self.draft_rule_trigger.label(),
                self.draft_rule_action.label()
            )
        } else {
            raw_name
        };

        let id = format!(
            "custom-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );
        let script_id = if self.draft_rule_action == AutomationActionKind::RunSavedScript {
            self.draft_rule_script_id
                .clone()
                .or_else(|| self.config.saved_scripts.first().map(|s| s.id.clone()))
        } else {
            None
        };

        self.config.automation.rules.insert(
            0,
            AutomationRule {
                id,
                name,
                enabled: true,
                trigger: self.draft_rule_trigger,
                threshold: self.draft_rule_threshold,
                action: self.draft_rule_action,
                saved_script_id: script_id,
                cooldown_minutes: self.draft_rule_cooldown.max(1),
                trigger_count: 0,
                last_triggered_display: None,
                last_result_summary: None,
            },
        );
        self.config.automation.active_profile = AutomationProfilePreset::Custom;
        self.config.save();
        self.show_automation_builder = false;
        self.automation_rule_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        window.push_notification(
            Notification::success("Nueva regla automática creada y activada."),
            cx,
        );
        cx.notify();
    }

    pub fn set_automation_windows_startup(
        &mut self,
        enable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match automation::configure_windows_startup_task(enable) {
            Ok(msg) => {
                self.config.automation.run_on_windows_startup = enable;
                self.config.save();
                window.push_notification(Notification::success(msg), cx);
            }
            Err(err) => {
                window.push_notification(Notification::error(err), cx);
            }
        }
        cx.notify();
    }

    pub fn open_disk_cleaner_tab(&mut self, cx: &mut Context<Self>) {
        self.active_tab = ActiveTab::DiskCleaner;
        self.disk_volumes = disk_cleaner::list_drive_volumes();
        if !self.disk_initial_scanned {
            self.disk_initial_scanned = true;
            self.start_disk_junk_scan(cx);
            disk_cleaner::start_hotspots_scan(self.disk_tx.clone());
        }
        cx.notify();
    }

    pub fn set_disk_sub_tab(&mut self, tab: DiskCleanerSubTab, cx: &mut Context<Self>) {
        self.disk_sub_tab = tab;
        if tab == DiskCleanerSubTab::SystemTools && self.disk_hotspots.is_empty() {
            disk_cleaner::start_hotspots_scan(self.disk_tx.clone());
        }
        cx.notify();
    }

    pub fn refresh_disk_volumes(&mut self, cx: &mut Context<Self>) {
        self.disk_volumes = disk_cleaner::list_drive_volumes();
        cx.notify();
    }

    pub fn cancel_disk_cleaner_op(&mut self, cx: &mut Context<Self>) {
        if let Some(ref flag) = self.disk_cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
        self.disk_is_busy = false;
        self.disk_status_msg = Some("Operación detenida por el usuario".into());
        cx.notify();
    }

    pub fn start_disk_junk_scan(&mut self, cx: &mut Context<Self>) {
        if self.disk_is_busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.disk_is_busy = true;
        self.disk_cancel_flag = Some(cancel.clone());
        self.disk_status_msg = Some("Analizando temporales y cachés...".into());
        disk_cleaner::start_junk_scan(cancel, self.disk_tx.clone());
        cx.notify();
    }

    pub fn start_disk_junk_clean(&mut self, cx: &mut Context<Self>) {
        if self.disk_is_busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.disk_is_busy = true;
        self.disk_cancel_flag = Some(cancel.clone());
        self.disk_status_msg = Some("Eliminando archivos basura seleccionados...".into());
        disk_cleaner::start_junk_clean(
            self.disk_junk_items.clone(),
            cancel,
            self.disk_tx.clone(),
        );
        cx.notify();
    }

    pub fn pick_disk_scan_folder(&mut self, for_duplicates: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;
            if !picked.is_empty() {
                let _ = this.update(cx, |this, cx| {
                    if for_duplicates {
                        this.disk_dup_custom_roots = picked;
                    } else if let Some(first) = picked.into_iter().next() {
                        this.disk_scan_root = first;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn start_disk_large_files_scan(&mut self, cx: &mut Context<Self>) {
        if self.disk_is_busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.disk_is_busy = true;
        self.disk_cancel_flag = Some(cancel.clone());
        self.disk_large_files.clear();
        self.disk_status_msg = Some(format!(
            "Buscando archivos ≥ {} MB en {}...",
            self.disk_large_min_mb,
            self.disk_scan_root.display()
        ));
        disk_cleaner::start_large_files_scan(
            self.disk_scan_root.clone(),
            self.disk_large_min_mb,
            cancel,
            self.disk_tx.clone(),
        );
        cx.notify();
    }

    pub fn check_large_files_scroll_more(&mut self) -> bool {
        if self.disk_visible_large_limit >= self.disk_large_files.len() {
            return false;
        }
        let max_h = f32::from(self.disk_large_scroll.max_offset().height);
        let cur_y = -f32::from(self.disk_large_scroll.offset().y);
        if max_h <= 12.0 || cur_y >= (max_h - 220.0) {
            self.disk_visible_large_limit =
                (self.disk_visible_large_limit + 30).min(self.disk_large_files.len());
            return true;
        }
        false
    }

    pub fn delete_selected_large_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let to_delete: Vec<_> = self
            .disk_large_files
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.path.clone())
            .collect();
        if to_delete.is_empty() {
            return;
        }
        let (deleted, freed) = disk_cleaner::delete_files_batch(&to_delete);
        self.disk_large_files.retain(|f| f.path.exists());
        self.disk_volumes = disk_cleaner::list_drive_volumes();
        let msg = format!(
            "Eliminados {deleted} archivos grandes ({} liberados)",
            format_bytes_human(freed)
        );
        self.disk_status_msg = Some(msg.clone());
        window.push_notification(Notification::success(msg), cx);
        cx.notify();
    }

    pub fn start_disk_duplicates_scan(&mut self, cx: &mut Context<Self>) {
        if self.disk_is_busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.disk_is_busy = true;
        self.disk_cancel_flag = Some(cancel.clone());
        self.disk_duplicates.clear();
        let roots = if self.disk_dup_custom_roots.is_empty() {
            disk_cleaner::default_user_duplicate_folders()
        } else {
            self.disk_dup_custom_roots.clone()
        };
        self.disk_status_msg = Some("Iniciando búsqueda de duplicados en 3 fases...".into());
        disk_cleaner::start_duplicates_scan(
            roots,
            self.disk_dup_min_mb,
            cancel,
            self.disk_tx.clone(),
        );
        cx.notify();
    }

    pub fn delete_selected_duplicates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut to_delete = Vec::new();
        for g in &self.disk_duplicates {
            for it in &g.items {
                if it.selected {
                    to_delete.push(it.path.clone());
                }
            }
        }
        if to_delete.is_empty() {
            return;
        }
        let (deleted, freed) = disk_cleaner::delete_files_batch(&to_delete);
        for g in &mut self.disk_duplicates {
            g.items.retain(|it| it.path.exists());
        }
        self.disk_duplicates.retain(|g| g.items.len() >= 2);
        self.disk_volumes = disk_cleaner::list_drive_volumes();
        let msg = format!(
            "Eliminadas {deleted} copias duplicadas ({} recuperados)",
            format_bytes_human(freed)
        );
        self.disk_status_msg = Some(msg.clone());
        window.push_notification(Notification::success(msg), cx);
        cx.notify();
    }

    pub fn scan_disk_hotspots(&mut self, cx: &mut Context<Self>) {
        self.disk_status_msg = Some("Calculando tamaño de carpetas del perfil...".into());
        disk_cleaner::start_hotspots_scan(self.disk_tx.clone());
        cx.notify();
    }

    pub fn run_disk_space_tool(&mut self, tool_id: &'static str, cx: &mut Context<Self>) {
        if self.disk_is_busy {
            return;
        }
        self.disk_is_busy = true;
        self.disk_status_msg = Some("Ejecutando herramienta de optimización de espacio...".into());
        disk_cleaner::run_system_space_tool(tool_id, self.disk_tx.clone());
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // Driver Backup & Restore Handlers
    // -----------------------------------------------------------------------

    pub fn open_drivers_tab(&mut self, cx: &mut Context<Self>) {
        self.active_tab = ActiveTab::DriverBackup;
        if !self.drivers_initial_scanned {
            self.drivers_initial_scanned = true;
            self.scan_installed_drivers(cx);
        }
        cx.notify();
    }

    pub fn scan_installed_drivers(&mut self, cx: &mut Context<Self>) {
        if self.drivers_is_busy {
            return;
        }
        self.drivers_is_busy = true;
        self.drivers_status_msg = Some("Escaneando controladores instalados...".into());
        drivers::start_list_installed_drivers(self.drivers_tx.clone());
        cx.notify();
    }

    pub fn pick_driver_backup_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = window;
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;
            if let Some(first) = picked.into_iter().next() {
                let _ = this.update(cx, |this, cx| {
                    this.config.drivers.selected_backup_dir = Some(first.clone());
                    this.config.save();
                    this.drivers_status_msg = Some(format!(
                        "Carpeta activa: {}",
                        first.display()
                    ));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn start_driver_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drivers_is_busy {
            return;
        }
        let dest = self
            .config
            .drivers
            .selected_backup_dir
            .clone()
            .unwrap_or_else(drivers::default_driver_backup_root);
        self.config.drivers.selected_backup_dir = Some(dest.clone());
        self.config.save();

        self.drivers_is_busy = true;
        self.drivers_status_msg = Some("Iniciando respaldo completo de drivers...".into());
        window.push_notification(
            Notification::info("Exportando controladores con PnPUtil..."),
            cx,
        );
        drivers::start_backup_drivers(
            dest,
            self.installed_drivers.clone(),
            self.drivers_tx.clone(),
        );
        cx.notify();
    }

    pub fn start_driver_restore_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self
            .config
            .drivers
            .selected_backup_dir
            .clone()
            .or_else(|| {
                self.config
                    .drivers
                    .history
                    .first()
                    .map(|r| r.backup_dir.clone())
            })
            .unwrap_or_else(drivers::default_driver_backup_root);
        self.start_driver_restore_dir(dir, window, cx);
    }

    pub fn start_driver_restore_dir(
        &mut self,
        backup_dir: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drivers_is_busy {
            return;
        }
        self.drivers_is_busy = true;
        self.drivers_status_msg = Some(format!(
            "Reinstalando controladores desde {}...",
            backup_dir.display()
        ));
        window.push_notification(
            Notification::info("Reinstalando paquetes .inf automáticamente..."),
            cx,
        );
        drivers::start_restore_drivers(backup_dir, self.drivers_tx.clone());
        cx.notify();
    }

    pub fn import_driver_backup_to_history(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;
            if let Some(dir) = picked.into_iter().next() {
                let res = cx
                    .background_executor()
                    .spawn(async move { drivers::inspect_existing_backup_dir(&dir) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    match res {
                        Ok(rec) => {
                            this.config.drivers.selected_backup_dir =
                                Some(rec.backup_dir.clone());
                            this.drivers_status_msg = Some(format!(
                                "Importado al historial: {} ({} drivers)",
                                rec.label, rec.driver_count
                            ));
                            this.config.drivers.history.insert(0, rec);
                            this.config.save();
                        }
                        Err(e) => {
                            this.drivers_status_msg = Some(e);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_driver_history_entry(&mut self, id: &str, cx: &mut Context<Self>) {
        self.config.drivers.history.retain(|r| r.id != id);
        self.config.save();
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // User Files Backup / Move & Link Handlers (All Windows Users)
    // -----------------------------------------------------------------------

    pub fn open_user_files_tab(&mut self, cx: &mut Context<Self>) {
        self.active_tab = ActiveTab::UserFiles;
        if !self.user_files_initial_scanned {
            self.user_files_initial_scanned = true;
            self.scan_user_folders(cx);
        }
        cx.notify();
    }

    pub fn scan_user_folders(&mut self, cx: &mut Context<Self>) {
        if self.user_files_is_busy {
            return;
        }
        self.user_files_is_busy = true;
        self.user_files_status_msg = Some("Escaneando todos los usuarios de Windows...".into());
        user_files::start_scan_all_users_and_folders(self.user_files_tx.clone());
        cx.notify();
    }

    pub fn toggle_windows_user_selection(&mut self, user_idx: usize, cx: &mut Context<Self>) {
        if let Some(u) = self.windows_users.get_mut(user_idx) {
            u.selected = !u.selected;
        }
        cx.notify();
    }

    pub fn pick_user_files_dest(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;
            if let Some(first) = picked.into_iter().next() {
                let _ = this.update(cx, |this, cx| {
                    this.config.user_files.destination_root = Some(first.clone());
                    this.config.save();
                    this.user_files_status_msg =
                        Some(format!("Destino seleccionado: {}", first.display()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn selected_folders_for_active_users(&self) -> Vec<UserFolderInfo> {
        let active_users: std::collections::HashSet<String> = self
            .windows_users
            .iter()
            .filter(|u| u.selected)
            .map(|u| u.username.to_lowercase())
            .collect();
        self.user_folders
            .iter()
            .filter(|f| f.selected && active_users.contains(&f.username.to_lowercase()))
            .cloned()
            .collect()
    }

    pub fn start_user_files_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.user_files_is_busy {
            return;
        }
        let Some(dest) = self.config.user_files.destination_root.clone() else {
            window.push_notification(
                Notification::warning("Primero elige una carpeta destino para el respaldo."),
                cx,
            );
            return;
        };
        let selected = self.selected_folders_for_active_users();
        if selected.is_empty() {
            window.push_notification(
                Notification::warning("Selecciona al menos un usuario y una carpeta."),
                cx,
            );
            return;
        }
        self.user_files_is_busy = true;
        self.user_files_status_msg = Some("Copiando carpetas seleccionadas...".into());
        user_files::start_backup_user_folders(selected, dest, self.user_files_tx.clone());
        cx.notify();
    }

    pub fn start_user_files_move_and_link(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.user_files_is_busy {
            return;
        }
        let Some(dest) = self.config.user_files.destination_root.clone() else {
            window.push_notification(
                Notification::warning("Primero elige una carpeta destino para mover y vincular."),
                cx,
            );
            return;
        };
        let selected = self.selected_folders_for_active_users();
        if selected.is_empty() {
            window.push_notification(
                Notification::warning("Selecciona al menos un usuario y una carpeta."),
                cx,
            );
            return;
        }
        self.user_files_is_busy = true;
        self.user_files_status_msg = Some("Moviendo y vinculando carpetas seleccionadas...".into());
        user_files::start_move_and_link_user_folders(
            selected,
            dest,
            self.config.user_files.create_junction_on_move,
            self.user_files_tx.clone(),
        );
        cx.notify();
    }

    pub fn restore_user_folder(
        &mut self,
        folder: UserFolderInfo,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.user_files_is_busy {
            return;
        }
        self.user_files_is_busy = true;
        self.user_files_status_msg = Some(format!(
            "Restaurando {} / {} al perfil original...",
            folder.username, folder.label
        ));
        user_files::start_restore_user_folder(folder, self.user_files_tx.clone());
        cx.notify();
    }

    pub fn check_scroll_load_more(&mut self) -> bool {
        if self.visible_installer_limit >= self.installers.len() {
            return false;
        }
        let max_h = f32::from(self.installer_scroll_handle.max_offset().height);
        let cur_y = -f32::from(self.installer_scroll_handle.offset().y);
        if max_h <= 12.0 || cur_y >= (max_h - 220.0) {
            self.visible_installer_limit =
                (self.visible_installer_limit + 20).min(self.installers.len());
            return true;
        }
        false
    }

    pub fn load_example_script(
        &mut self,
        code: String,
        lang: ScriptLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.script_language = lang;
        self.script_code_input.update(cx, |state, cx| {
            state.set_value(code, window, cx);
        });
        cx.notify();
    }

    pub fn delete_saved_script(&mut self, id: &str, cx: &mut Context<Self>) {
        self.config.saved_scripts.retain(|s| s.id != id);
        self.config.save();
        cx.notify();
    }

    pub fn attach_script_image_from_path(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let (mime, img_fmt) = match ext.as_str() {
            "png" => ("image/png", gpui::ImageFormat::Png),
            "jpg" | "jpeg" => ("image/jpeg", gpui::ImageFormat::Jpeg),
            "webp" => ("image/webp", gpui::ImageFormat::Webp),
            "bmp" => ("image/bmp", gpui::ImageFormat::Bmp),
            _ => {
                window.push_notification(
                    Notification::warning("Formato no soportado. Usa PNG, JPG o WEBP."),
                    cx,
                );
                return;
            }
        };
        if let Ok(bytes) = std::fs::read(path) {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("imagen")
                .to_string();
            let gpui_image = std::sync::Arc::new(gpui::Image::from_bytes(img_fmt, bytes.clone()));
            self.script_attached_image = Some(AttachedScriptImage {
                name,
                mime: mime.to_string(),
                bytes,
                gpui_image,
            });
            cx.notify();
        }
    }

    pub fn attach_script_image_from_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Seleccionar imagen".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.attach_script_image_from_path(&path, window, cx);
                });
            }
        })
        .detach();
    }

    pub fn paste_script_image_from_clipboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(item) = cx.read_from_clipboard() {
            for entry in item.into_entries() {
                match entry {
                    gpui::ClipboardEntry::Image(img) => {
                        let mime = match img.format {
                            gpui::ImageFormat::Png => "image/png",
                            gpui::ImageFormat::Jpeg => "image/jpeg",
                            gpui::ImageFormat::Webp => "image/webp",
                            gpui::ImageFormat::Bmp => "image/bmp",
                            _ => "image/png",
                        };
                        let bytes = img.bytes.to_vec();
                        let gpui_image =
                            std::sync::Arc::new(gpui::Image::from_bytes(img.format, bytes.clone()));
                        self.script_attached_image = Some(AttachedScriptImage {
                            name: "Captura portapapeles".to_string(),
                            mime: mime.to_string(),
                            bytes,
                            gpui_image,
                        });
                        window.push_notification(
                            Notification::success("Imagen pegada desde el portapapeles."),
                            cx,
                        );
                        cx.notify();
                        return true;
                    }
                    gpui::ClipboardEntry::String(s) => {
                        let raw = s.text().trim().trim_matches('"');
                        let p = std::path::Path::new(raw);
                        if p.is_file()
                            && matches!(
                                p.extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.to_lowercase())
                                    .as_deref(),
                                Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
                            )
                        {
                            self.attach_script_image_from_path(p, window, cx);
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn clear_script_image(&mut self, cx: &mut Context<Self>) {
        self.script_attached_image = None;
        self.script_image_preview_open = false;
        cx.notify();
    }

    pub fn start_ai_script_generation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_generating_script {
            return;
        }
        let mut prompt = self.script_prompt_input.read(cx).value().trim().to_string();
        if prompt.is_empty() && self.script_attached_image.is_none() {
            window.push_notification(
                Notification::warning("Describe qué script deseas generar o adjunta una imagen."),
                cx,
            );
            return;
        }
        if prompt.is_empty() {
            prompt = "Analiza la imagen adjunta y genera el script de Windows adecuado para resolver el problema o tarea mostrado.".to_string();
        }

        let existing_code = self.script_code_input.read(cx).value().trim().to_string();
        if !existing_code.is_empty() && !existing_code.starts_with("# El script generado") {
            prompt = format!(
                "Tienes el siguiente script actual:\n\n{existing_code}\n\nModifícalo o mejóralo según esta petición del usuario (manteniendo la interfaz gráfica moderna en modo oscuro si es PowerShell): {prompt}"
            );
        }

        self.is_generating_script = true;
        self.ai_stream_buffer.clear();
        self.ai_status_message = Some("Conectando con proveedor de IA…".into());
        self.script_code_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });

        let attached = self
            .script_attached_image
            .as_ref()
            .map(|img| (img.mime.clone(), img.bytes.clone()));

        let (tx, rx) = mpsc::channel();
        self.ai_stream_rx = Some(rx);
        ai::generate_script_streaming(
            self.config.ai.clone(),
            prompt,
            self.script_language,
            attached,
            move |ev| {
                let _ = tx.send(ev);
            },
        );
        cx.notify();
    }

    pub fn run_current_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_running_script {
            return;
        }
        let code = self.script_code_input.read(cx).value().to_string();
        if code.trim().is_empty() {
            window.push_notification(
                Notification::warning("El editor de script está vacío."),
                cx,
            );
            return;
        }

        let (tx, rx) = mpsc::channel();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.is_running_script = true;
        self.script_run_rx = Some(rx);
        self.script_cancel_flag = Some(cancel_flag.clone());
        self.script_output_logs.clear();
        self.script_output_logs.push(format!(
            "[Ejecutando {} con permisos de Administrador…]",
            self.script_language.label()
        ));

        scripts::run_script_streaming(code, self.script_language, cancel_flag, move |ev| {
            let _ = tx.send(ev);
        });
        cx.notify();
    }

    pub fn stop_running_script(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.script_cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub fn save_ai_api_key(
        &mut self,
        idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let (Some(prov), Some(input)) = (
            self.config.ai.providers.get_mut(idx),
            self.ai_key_inputs.get(idx),
        ) {
            let label = prov.kind.label();
            prov.api_key = input.read(cx).value().trim().to_string();
            self.config.save();
            if let Some(w) = window {
                w.push_notification(
                    Notification::success(format!("Clave guardada para {label}")),
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn add_extra_ai_api_key(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.ai_extra_key_inputs.get(idx).cloned() else {
            return;
        };
        let val = input.read(cx).value().trim().to_string();
        if val.is_empty() {
            return;
        }
        if let Some(prov) = self.config.ai.providers.get_mut(idx) {
            if prov.api_key.trim() != val && !prov.extra_api_keys.iter().any(|k| k.trim() == val) {
                prov.extra_api_keys.push(val);
                let label = prov.kind.label().to_string();
                self.config.save();
                input.update(cx, |s, cx| s.set_value("", window, cx));
                window.push_notification(
                    Notification::success(format!("Clave adicional agregada a {label}")),
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn remove_extra_ai_api_key(
        &mut self,
        provider_idx: usize,
        key_idx: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(prov) = self.config.ai.providers.get_mut(provider_idx) {
            if key_idx < prov.extra_api_keys.len() {
                prov.extra_api_keys.remove(key_idx);
                self.config.save();
            }
        }
        cx.notify();
    }

    pub fn refresh_ai_models(
        &mut self,
        idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.fetching_models_idx.is_some() {
            return;
        }
        self.save_ai_api_key(idx, None, cx);
        let Some(prov) = self.config.ai.providers.get(idx).cloned() else {
            return;
        };
        let keys = prov.all_api_keys();
        if keys.is_empty() {
            if let Some(w) = window {
                w.push_notification(
                    Notification::warning("Ingresa una API Key primero."),
                    cx,
                );
            }
            return;
        }

        self.fetching_models_idx = Some(idx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut last_err = String::new();
                    for k in keys {
                        match ai::fetch_models_for_provider(prov.kind, &k) {
                            Ok(m) => return Ok(m),
                            Err(e) => last_err = e,
                        }
                    }
                    Err(last_err)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.fetching_models_idx = None;
                if let Ok(models) = res
                    && let Some(p) = this.config.ai.providers.get_mut(idx)
                {
                    if !models.contains(&p.selected_model)
                        && let Some(first) = models.first()
                    {
                        p.selected_model = first.clone();
                    }
                    p.available_models = models;
                    this.config.save();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_installer_folders(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folders_native("WinInstallOptimizer") })
                .await;

            if !picked.is_empty() {
                let _ = this.update(cx, |this, cx| {
                    for f in picked {
                        if !this.config.installer.folders.contains(&f) {
                            this.config.installer.folders.push(f);
                        }
                    }
                    this.config.save();
                    this.rescan_installers(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_installer_folder(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.config.installer.folders.len() {
            self.config.installer.folders.remove(idx);
            self.config.save();
            self.rescan_installers(cx);
            cx.notify();
        }
    }

    pub fn rescan_installers(&mut self, cx: &mut Context<Self>) {
        if self.is_scanning {
            return;
        }
        self.scan_prev_selection = self
            .installers
            .iter()
            .map(|i| (i.id.clone(), (i.selected, i.order)))
            .collect();
        self.installers.clear();
        self.visible_installer_limit = 20;
        self.is_scanning = true;

        let settings = self.config.installer.clone();
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        installer::scan_folders_streaming(settings, 8, move |ev| {
            let _ = tx.send(ev);
        });
        cx.notify();
    }

    pub fn move_installer(&mut self, idx: usize, delta: isize, cx: &mut Context<Self>) {
        let target = idx as isize + delta;
        if target < 0 || target >= self.installers.len() as isize {
            return;
        }
        self.installers.swap(idx, target as usize);
        for (i, it) in self.installers.iter_mut().enumerate() {
            it.order = i;
        }
        cx.notify();
    }

    pub fn toggle_edit_installer_args(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.installers.get(idx) else {
            return;
        };
        if self.editing_args_id.as_deref() == Some(&item.id) {
            self.editing_args_id = None;
        } else {
            let args = item.silent_args.clone();
            self.editing_args_id = Some(item.id.clone());
            self.args_input.update(cx, |state, cx| {
                state.set_value(args, window, cx);
            });
        }
        cx.notify();
    }

    pub fn apply_silent_preset(
        &mut self,
        idx: usize,
        preset: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let val = preset.to_string();
        self.args_input.update(cx, |state, cx| {
            state.set_value(val.clone(), window, cx);
        });
        if let Some(item) = self.installers.get_mut(idx) {
            item.silent_args = val.clone();
            self.config
                .installer
                .custom_args_by_id
                .insert(item.id.clone(), val);
            self.config.save();
        }
        cx.notify();
    }

    pub fn save_edited_installer_args(&mut self, idx: usize, cx: &mut Context<Self>) {
        let val = self.args_input.read(cx).value().to_string();
        if let Some(item) = self.installers.get_mut(idx) {
            item.silent_args = val.clone();
            self.config
                .installer
                .custom_args_by_id
                .insert(item.id.clone(), val);
            self.config.save();
        }
        self.editing_args_id = None;
        cx.notify();
    }

    pub fn start_installation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_installing {
            return;
        }
        let mut queue = Vec::new();
        for item in &mut self.installers {
            if item.selected {
                item.status = InstallerStatus::Queued;
                item.duration_secs = None;
                queue.push(item.clone());
            }
        }
        if queue.is_empty() {
            window.push_notification(
                Notification::warning("Selecciona al menos una aplicación para instalar."),
                cx,
            );
            return;
        }

        let (tx, rx) = mpsc::channel();
        let control = QueueControl::new();
        self.is_installing = true;
        self.queue_control = Some(control.clone());
        self.installer_rx = Some(rx);
        self.installer_logs.clear();

        installer::run_install_queue(
            queue,
            self.config.installer.clone(),
            control,
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );
        cx.notify();
    }

    pub fn cancel_installation(&mut self, cx: &mut Context<Self>) {
        if let Some(ctrl) = &self.queue_control {
            ctrl.cancel_flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub fn run_ram_optimization(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.is_cleaning_ram {
            return;
        }
        self.is_cleaning_ram = true;
        self.widget_bridge.write().is_cleaning = true;
        cx.notify();

        if let Some(w) = window {
            w.push_notification(Notification::info("Optimizando memoria RAM..."), cx);
        }

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { optimizer::optimize_ram_now() })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_cleaning_ram = false;
                this.last_ram_clean = Some(result.clone());
                let mut g = this.widget_bridge.write();
                g.is_cleaning = false;
                g.last_ram_clean = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn analyze_optimizations(&mut self, cx: &mut Context<Self>) {
        if self.is_analyzing_opt {
            return;
        }
        self.is_analyzing_opt = true;
        let answers = self.config.questionnaire.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let plan = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.opt_actions = plan;
                this.is_analyzing_opt = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_selected_optimizations(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.is_applying_opt || self.opt_actions.is_empty() {
            return;
        }
        self.is_applying_opt = true;
        let actions = self.opt_actions.clone();
        cx.notify();

        if let Some(w) = window {
            w.push_notification(
                Notification::info("Guardando respaldo inicial y aplicando optimizaciones..."),
                cx,
            );
        }

        cx.spawn(async move |this, cx| {
            let (_snap, logs) = cx
                .background_executor()
                .spawn(async move { optimizer::apply_optimizations_with_snapshot(&actions) })
                .await;
            let snapshots = optimizer::load_snapshots();
            let answers = this
                .read_with(cx, |app, _| app.config.questionnaire.clone())
                .unwrap_or_default();
            let refreshed = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.snapshots = snapshots;
                this.opt_logs = logs;
                this.opt_actions = refreshed;
                this.is_applying_opt = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn revert_to_original_baseline(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(orig) = self
            .snapshots
            .iter()
            .find(|s| s.is_original_baseline)
            .cloned()
        {
            self.restore_specific_snapshot(orig, window, cx);
        }
    }

    pub fn restore_specific_snapshot(
        &mut self,
        snap: SystemSnapshot,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(w) = window {
            w.push_notification(
                Notification::info("Restaurando configuraciones desde respaldo..."),
                cx,
            );
        }

        cx.spawn(async move |this, cx| {
            let logs = cx
                .background_executor()
                .spawn(async move { optimizer::restore_snapshot(&snap) })
                .await;
            let answers = this
                .read_with(cx, |app, _| app.config.questionnaire.clone())
                .unwrap_or_default();
            let refreshed = cx
                .background_executor()
                .spawn(async move { optimizer::build_optimization_plan(&answers) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.opt_logs = logs;
                this.opt_actions = refreshed;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_widget_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.widget.enabled = enabled;
        self.config.save();
        self.widget_bridge.write().config = self.config.widget.clone();

        if enabled {
            self.open_widget_window(cx);
        } else if let Some(handle) = self.widget_window.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
        cx.notify();
    }

    pub fn sync_widget_bridge_and_window(&mut self, cx: &mut Context<Self>) {
        self.config.save();
        {
            let mut g = self.widget_bridge.write();
            g.config = self.config.widget.clone();
            g.dark_mode = self.config.dark_mode;
        }
        if let Some(ref handle) = self.widget_window {
            let _ = handle.update(cx, |_, _, cx| {
                cx.notify();
            });
        }
        if self.config.widget.enabled {
            win32::configure_widget_window(
                "WinInstallOptimizer Widget",
                self.config.widget.always_on_top,
                true,
            );
        }
    }

    fn open_widget_window(&mut self, cx: &mut Context<Self>) {
        if self.widget_window.is_some() {
            return;
        }
        let telemetry = self.telemetry.clone();
        let bridge = self.widget_bridge.clone();
        let topmost = self.config.widget.always_on_top;
        let has_banner = self.widget_bridge.read().last_ram_clean.is_some();
        let (w, h) = compute_widget_size(&self.config.widget, has_banner);

        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // `appears_transparent: true` hides the OS titlebar; `win32::configure_widget_window`
            // subclasses WM_NCCALCSIZE to eliminate Windows 11's 1-2px top non-client line.
            titlebar: Some(TitlebarOptions {
                title: Some("WinInstallOptimizer Widget".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        if let Ok(handle) = cx.open_window(opts, move |_, cx| {
            cx.new(|cx| DesktopWidgetView::new(telemetry, bridge, cx))
        }) {
            self.widget_window = Some(handle);
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                win32::configure_widget_window("WinInstallOptimizer Widget", topmost, true);
            })
            .detach();
        }
    }

    fn render_always_visible_hud(
        &mut self,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let telem = self.telemetry.read().clone();
        let latest = telem.latest;
        let cpu_hist: Vec<f32> = telem.history.iter().map(|p| p.cpu_percent).collect();
        let gpu_hist: Vec<f32> = telem.history.iter().map(|p| p.gpu_percent).collect();
        let ram_hist: Vec<f32> = telem.history.iter().map(|p| p.ram_percent).collect();
        let disk_hist: Vec<f32> = telem.history.iter().map(|p| p.disk_percent).collect();

        div()
            .flex()
            .flex_col()
            .w_full()
            .px_4()
            .py_2p5()
            .gap_2()
            .bg(pal.surface.opacity(0.65))
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .flex_wrap()
                            .child(hud_mini_card(
                                "CPU",
                                format!("{:.0}%", latest.cpu_percent),
                                format!("{} hilos", telem.core_count),
                                AppIcon::Cpu,
                                pal.accent_cpu,
                                cpu_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "GPU",
                                format!("{:.0}%", latest.gpu_percent),
                                if latest.vram_total_gb > 0.1 {
                                    format!(
                                        "{:.1}/{:.0}G",
                                        latest.vram_used_gb, latest.vram_total_gb
                                    )
                                } else {
                                    "3D".into()
                                },
                                AppIcon::Gpu,
                                pal.accent_gpu,
                                gpu_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "RAM",
                                format!("{:.0}%", latest.ram_percent),
                                format!("{:.1}/{:.0}G", latest.ram_used_gb, latest.ram_total_gb),
                                AppIcon::Memory,
                                pal.accent_ram,
                                ram_hist,
                                pal,
                            ))
                            .child(hud_mini_card(
                                "DISCO",
                                format!("{:.0}%", latest.disk_percent),
                                format!(
                                    "{:.0}/{:.0}M",
                                    latest.disk_read_mb_s, latest.disk_write_mb_s
                                ),
                                AppIcon::HardDrive,
                                pal.accent_disk,
                                disk_hist,
                                pal,
                            )),
                    )
                    .child(
                        Button::new("hud-quick-ram")
                            .custom(cyber_btn_emerald(pal, cx))
                            .small()
                            .icon(Icon::new(AppIcon::Zap).size(px(14.0)))
                            .label(if self.is_cleaning_ram {
                                "Optimizando..."
                            } else {
                                "Optimizar RAM"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_ram_optimization(Some(window), cx);
                            })),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn hud_mini_card(
    title: &str,
    pct: String,
    sub: String,
    icon: AppIcon,
    accent: gpui::Hsla,
    hist: Vec<f32>,
    pal: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_1()
        .min_w(px(140.0))
        .h(px(46.0))
        .px_2p5()
        .py_1()
        .gap_2()
        .rounded(px(10.0))
        .bg(pal.surface_elevated)
        .border_1()
        .border_color(accent.opacity(0.32))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w(px(62.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(pal.text_muted)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(accent)
                                .child(pct),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .truncate()
                                .child(sub),
                        ),
                ),
        )
        .child(
            div().flex_1().min_w(px(52.0)).h(px(30.0)).child(
                minimalist_area_chart(hist, accent, pal.border.opacity(0.25), px(30.0), false, 1.6),
            ),
        )
}

impl Render for WinOptApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = palette(self.config.dark_mode);
        let collapsed = self.config.sidebar_collapsed;
        let viewport_w = f32::from(window.viewport_size().width);
        let effective_collapsed = collapsed || (viewport_w > 100.0 && viewport_w < 860.0);

        let telem_full = self.telemetry.read().clone();
        let short_cpu = shorten_hw_name(&telem_full.cpu_name, 24);
        let short_gpu = shorten_hw_name(&telem_full.gpu_name, 24);

        let dialog_layer = Root::render_dialog_layer(window, cx);
        let notification_layer = Root::render_notification_layer(window, cx);

        let sidebar_w = if effective_collapsed {
            px(64.0)
        } else {
            px(248.0)
        };

        let glass_tb = cyber_btn_glass(pal, cx);
        let active_widget_tb = if self.config.widget.enabled {
            cyber_btn_primary(pal, cx)
        } else {
            glass_tb
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.text)
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if this.sidebar_dragging_scroll {
                    if ev.pressed_button == Some(gpui::MouseButton::Left) {
                        this.scroll_sidebar_to_pointer_y(f32::from(ev.position.y));
                        cx.notify();
                    } else {
                        this.sidebar_dragging_scroll = false;
                    }
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.sidebar_dragging_scroll {
                        this.sidebar_dragging_scroll = false;
                        cx.notify();
                    }
                }),
            )
            // Custom TitleBar with Sidebar Toggle & Futuristic Pills
            .child(
                TitleBar::new().child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .pr_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("tb-sidebar-toggle")
                                        .custom(glass_tb)
                                        .xsmall()
                                        .icon(if self.config.sidebar_collapsed {
                                            IconName::PanelLeftOpen
                                        } else {
                                            IconName::PanelLeftClose
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sidebar(cx);
                                        })),
                                )
                                .child(
                                    Icon::new(AppIcon::AppLogo)
                                        .size(px(16.0))
                                        .text_color(pal.accent_cpu),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("WinInstallOptimizer"),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(px(5.0))
                                        .bg(pal.accent_ram.opacity(0.16))
                                        .border_1()
                                        .border_color(pal.accent_ram.opacity(0.35))
                                        .text_xs()
                                        .text_color(pal.accent_ram)
                                        .child("ADMIN"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("tb-widget")
                                        .custom(active_widget_tb)
                                        .xsmall()
                                        .icon(Icon::new(AppIcon::Layers).size(px(13.0)))
                                        .label(if self.config.widget.enabled {
                                            "Widget ON"
                                        } else {
                                            "Widget"
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let next = !this.config.widget.enabled;
                                            this.set_widget_enabled(next, cx);
                                        })),
                                )
                                .child(
                                    Button::new("tb-theme")
                                        .custom(glass_tb)
                                        .xsmall()
                                        .icon(if self.config.dark_mode {
                                            IconName::Sun
                                        } else {
                                            IconName::Moon
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_theme(window, cx);
                                        })),
                                ),
                        ),
                ),
            )
            // Futuristic Neon Top Hairline
            .child(
                div().w_full().h(px(2.0)).bg(linear_gradient(
                    90.0,
                    linear_color_stop(pal.accent_cpu, 0.0),
                    linear_color_stop(pal.accent_gpu, 1.0),
                )),
            )
            // Main Body: Redesigned Futuristic Sidebar + Content
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    // Redesigned Sidebar
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .w(sidebar_w)
                            .h_full()
                            .p_2p5()
                            .gap_3()
                            .bg(pal.surface)
                            .border_r_1()
                            .border_color(pal.border)
                            // Top: Navigation Cards with visible vertical scrollbar
                            .child({
                                let max_h = f32::from(self.sidebar_nav_scroll.max_offset().height);
                                let cur_y = (-f32::from(self.sidebar_nav_scroll.offset().y))
                                    .clamp(0.0, max_h.max(0.0));
                                let view_h = f32::from(self.sidebar_nav_scroll.bounds().size.height)
                                    .max(1.0);
                                let total_h = (view_h + max_h).max(1.0);
                                let thumb_ratio = (view_h / total_h).clamp(0.15, 1.0);
                                let thumb_h = (view_h * thumb_ratio).max(24.0).min(view_h);
                                let scroll_frac = if max_h > 0.5 { cur_y / max_h } else { 0.0 };
                                let thumb_top = (scroll_frac * (view_h - thumb_h).max(0.0)).max(0.0);

                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_1()
                                    .min_h_0()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .id("sidebar-nav-scroll")
                                            .track_scroll(&self.sidebar_nav_scroll)
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_h_0()
                                            .min_w_0()
                                            .overflow_y_scroll()
                                            .gap_1()
                                            .pr_0p5()
                                            .when(!effective_collapsed, |d| {
                                        d.child(
                                            div()
                                                .px_2()
                                                .pb_1()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(pal.text_muted)
                                                .child("MÓDULOS"),
                                        )
                                    })
                                    .child(nav_card(
                                        "nav-inst",
                                        "Instalador",
                                        "Cola y comodines",
                                        AppIcon::Package,
                                        pal.accent_cpu,
                                        self.active_tab == ActiveTab::Installer,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Installer;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-ram",
                                        "RAM y Métricas",
                                        "Telemetría y limpieza",
                                        AppIcon::Activity,
                                        pal.accent_ram,
                                        self.active_tab == ActiveTab::MetricsAndRam,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::MetricsAndRam;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-disk",
                                        "Limpiador Disco",
                                        "Basura, grandes y dups",
                                        AppIcon::HardDrive,
                                        pal.accent_disk,
                                        self.active_tab == ActiveTab::DiskCleaner,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.open_disk_cleaner_tab(cx);
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-drivers",
                                        "Drivers Backup",
                                        "Respaldo y reinstalar",
                                        AppIcon::Cpu,
                                        pal.accent_cpu,
                                        self.active_tab == ActiveTab::DriverBackup,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.open_drivers_tab(cx);
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-users",
                                        "Archivos Usuario",
                                        "Respaldo y vincular",
                                        AppIcon::FolderSync,
                                        pal.accent_gpu,
                                        self.active_tab == ActiveTab::UserFiles,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.open_user_files_tab(cx);
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-adv",
                                        "Optimizador",
                                        "Servicios y reversión",
                                        AppIcon::Sliders,
                                        pal.accent_gpu,
                                        self.active_tab == ActiveTab::AdvancedOptimizer,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::AdvancedOptimizer;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-auto",
                                        "Tareas Auto",
                                        "Perfiles y eventos",
                                        AppIcon::Workflow,
                                        pal.accent_ram,
                                        self.active_tab == ActiveTab::Automation,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Automation;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-scripts",
                                        "Scripts IA",
                                        "Generador y ejecutor",
                                        AppIcon::Wrench,
                                        pal.accent_cpu,
                                        self.active_tab == ActiveTab::ScriptGenerator,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::ScriptGenerator;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-widgets",
                                        "Widgets HUD",
                                        "Monitor flotante",
                                        AppIcon::Layers,
                                        pal.accent_disk,
                                        self.active_tab == ActiveTab::Widgets,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Widgets;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(nav_card(
                                        "nav-settings",
                                        "Ajustes",
                                        "API Keys y modelos IA",
                                        AppIcon::Sliders,
                                        pal.accent_gpu,
                                        self.active_tab == ActiveTab::Settings,
                                        effective_collapsed,
                                        pal,
                                        cx.listener(|this, _, _, cx| {
                                            this.active_tab = ActiveTab::Settings;
                                            cx.notify();
                                        }),
                                    )),
                                    )
                                    .child(
                                        div()
                                            .id("sidebar-scrollbar-track")
                                            .w(px(9.0))
                                            .flex_shrink_0()
                                            .h_full()
                                            .flex()
                                            .justify_center()
                                            .cursor_pointer()
                                            .rounded_full()
                                            .bg(pal.border.opacity(0.32))
                                            .hover(|s| s.bg(pal.border.opacity(0.55)))
                                            .on_mouse_down(
                                                gpui::MouseButton::Left,
                                                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                                    this.sidebar_dragging_scroll = true;
                                                    this.scroll_sidebar_to_pointer_y(f32::from(
                                                        ev.position.y,
                                                    ));
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            )
                                            .relative()
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(1.5))
                                                    .right(px(1.5))
                                                    .top(px(thumb_top))
                                                    .h(px(thumb_h))
                                                    .rounded_full()
                                                    .bg(if self.sidebar_dragging_scroll {
                                                        pal.accent_cpu
                                                    } else {
                                                        pal.accent_cpu.opacity(0.82)
                                                    }),
                                            ),
                                    )
                            })
                            // Bottom: Hardware Profile + System Status + Collapse Button
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .when(!effective_collapsed, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1p5()
                                                .p_2p5()
                                                .rounded(px(10.0))
                                                .bg(pal.surface_elevated)
                                                .border_1()
                                                .border_color(pal.border)
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(pal.text_muted)
                                                        .child("SISTEMA ACTIVO"),
                                                )
                                                .child(sidebar_info_row(
                                                    AppIcon::Cpu,
                                                    pal.accent_cpu,
                                                    short_cpu,
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::Gpu,
                                                    pal.accent_gpu,
                                                    short_gpu,
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::Memory,
                                                    pal.accent_ram,
                                                    format!(
                                                        "{:.1} GB RAM · {} núcleos",
                                                        telem_full.ram_total_gb,
                                                        telem_full.core_count
                                                    ),
                                                    pal,
                                                ))
                                                .child(sidebar_info_row(
                                                    AppIcon::ShieldCheck,
                                                    pal.success,
                                                    if self
                                                        .snapshots
                                                        .iter()
                                                        .any(|s| s.is_original_baseline)
                                                    {
                                                        "Respaldo original listo".into()
                                                    } else {
                                                        "Sin cambios aplicados".into()
                                                    },
                                                    pal,
                                                )),
                                        )
                                    })
                                    .child(
                                        Button::new("side-collapse-btn")
                                            .custom(glass_tb)
                                            .small()
                                            .w_full()
                                            .icon(if self.config.sidebar_collapsed {
                                                IconName::PanelLeftOpen
                                            } else {
                                                IconName::PanelLeftClose
                                            })
                                            .when(!effective_collapsed, |b| b.label("Contraer barra"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_sidebar(cx);
                                            })),
                                    ),
                            ),
                    )
                    // Right Content Column: Always-Visible Futuristic HUD Strip + Active Tab View
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(self.render_always_visible_hud(pal, cx))
                            .child(div().flex().flex_1().min_w_0().min_h_0().child(
                                match self.active_tab {
                                    ActiveTab::Installer => {
                                        render_installer_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::MetricsAndRam => {
                                        render_metrics_and_ram_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::DiskCleaner => {
                                        render_disk_cleaner_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::DriverBackup => {
                                        render_drivers_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::UserFiles => {
                                        render_user_files_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::AdvancedOptimizer => {
                                        render_advanced_optimizer_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::Automation => {
                                        render_automation_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::ScriptGenerator => {
                                        render_script_generator_view(self, window, cx)
                                            .into_any_element()
                                    }
                                    ActiveTab::Widgets => {
                                        render_widgets_view(self, window, cx).into_any_element()
                                    }
                                    ActiveTab::Settings => {
                                        render_settings_view(self, window, cx).into_any_element()
                                    }
                                },
                            )),
                    ),
            )
            .children(dialog_layer)
            .children(notification_layer)
    }
}

fn shorten_hw_name(s: &str, max_chars: usize) -> String {
    let cleaned = s
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("CPU ", "")
        .replace("  ", " ")
        .trim()
        .to_string();
    if cleaned.chars().count() <= max_chars {
        cleaned
    } else {
        let truncated: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

fn sidebar_info_row(
    icon: AppIcon,
    accent: gpui::Hsla,
    label: String,
    pal: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .min_w_0()
        .child(Icon::new(icon).size(px(12.0)).text_color(accent))
        .child(
            div()
                .text_xs()
                .text_color(pal.text_muted)
                .truncate()
                .child(label),
        )
}

#[allow(clippy::too_many_arguments)]
fn nav_card(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon: AppIcon,
    accent: gpui::Hsla,
    active: bool,
    collapsed: bool,
    pal: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2p5()
        .px_2p5()
        .py_2()
        .rounded(px(10.0))
        .cursor_pointer()
        .bg(if active {
            accent.opacity(0.14)
        } else {
            gpui::transparent_black()
        })
        .border_1()
        .border_color(if active {
            accent.opacity(0.45)
        } else {
            gpui::transparent_black()
        })
        .hover(|s| {
            s.bg(if active {
                accent.opacity(0.18)
            } else {
                pal.surface_elevated
            })
        })
        .when(collapsed, |d| d.justify_center().px_1())
        .on_click(on_click)
        .when(!collapsed && active, |d| {
            d.child(div().w(px(3.0)).h(px(24.0)).rounded(px(2.0)).bg(accent))
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(7.0))
                .bg(if active {
                    accent.opacity(0.20)
                } else {
                    pal.surface_elevated
                })
                .child(Icon::new(icon).size(px(15.0)).text_color(if active {
                    accent
                } else {
                    pal.text_muted
                })),
        )
        .when(!collapsed, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if active { pal.text } else { pal.text_muted })
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted.opacity(0.8))
                            .truncate()
                            .child(subtitle),
                    ),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn _unused_nav_marker(_v: AnyView) {}
