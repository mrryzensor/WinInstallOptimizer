use gpui::RenderImage;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTab {
    Installer,
    MetricsAndRam,
    AdvancedOptimizer,
    Widgets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallerKind {
    Msi,
    InnoSetup,
    Nsis,
    InstallShield,
    WixBurn,
    Squirrel,
    VcRedist,
    Msix,
    Script,
    UnknownExe,
}

impl InstallerKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Msi => "MSI",
            Self::InnoSetup => "Inno Setup",
            Self::Nsis => "NSIS",
            Self::InstallShield => "InstallShield",
            Self::WixBurn => "WiX Burn",
            Self::Squirrel => "Squirrel / Electron",
            Self::VcRedist => "VC++ / .NET",
            Self::Msix => "MSIX / AppX",
            Self::Script => "Script",
            Self::UnknownExe => "EXE Genérico",
        }
    }

    pub fn default_silent_args(&self) -> &'static str {
        match self {
            Self::Msi => "/qn /norestart ALLUSERS=1 REBOOT=ReallySuppress",
            Self::InnoSetup => "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-",
            Self::Nsis => "/S",
            Self::InstallShield => "/s /v\"/qn /norestart\"",
            Self::WixBurn => "/quiet /norestart",
            Self::Squirrel => "--silent",
            Self::VcRedist => "/install /quiet /norestart",
            Self::Msix => "",
            Self::Script => "",
            Self::UnknownExe => "/S /silent /quiet /norestart",
        }
    }

    pub fn requires_msi_mutex(&self) -> bool {
        matches!(self, Self::Msi | Self::InstallShield)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallerStatus {
    Pending,
    Queued,
    Installing,
    Completed { note: Option<String> },
    Failed { code: i32, reason: String },
    Skipped,
}

impl InstallerStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pending => "Listo",
            Self::Queued => "En cola",
            Self::Installing => "Instalando",
            Self::Completed { .. } => "Completado",
            Self::Failed { .. } => "Error",
            Self::Skipped => "Omitido",
        }
    }
}

#[derive(Clone, Debug)]
pub struct InstallerItem {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub kind: InstallerKind,
    pub silent_args: String,
    pub selected: bool,
    pub order: usize,
    pub status: InstallerStatus,
    pub is_msi_exclusive: bool,
    pub icon: Option<Arc<RenderImage>>,
    pub duration_secs: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstallerSettings {
    pub folders: Vec<PathBuf>,
    pub recursive_scan: bool,
    pub allow_parallel: bool,
    pub max_parallel: usize,
    pub auto_complete_on_browser: bool,
    pub close_spawned_browser: bool,
    pub custom_args_by_id: std::collections::HashMap<String, String>,
}

impl Default for InstallerSettings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            recursive_scan: false,
            allow_parallel: true,
            max_parallel: 3,
            auto_complete_on_browser: true,
            close_spawned_browser: false,
            custom_args_by_id: std::collections::HashMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct SystemMetricsPoint {
    pub cpu_percent: f32,
    pub gpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_standby_mb: f32,
    pub disk_percent: f32,
    pub disk_read_mb_s: f32,
    pub disk_write_mb_s: f32,
    pub vram_used_gb: f32,
    pub vram_total_gb: f32,
}

#[derive(Clone, Debug)]
pub struct SystemTelemetry {
    pub cpu_name: String,
    pub gpu_name: String,
    pub core_count: usize,
    pub ram_total_gb: f32,
    pub latest: SystemMetricsPoint,
    pub history: VecDeque<SystemMetricsPoint>,
}

impl Default for SystemTelemetry {
    fn default() -> Self {
        Self {
            cpu_name: "Procesador Windows".into(),
            gpu_name: "Adaptador GPU".into(),
            core_count: 1,
            ram_total_gb: 0.0,
            latest: SystemMetricsPoint::default(),
            history: VecDeque::with_capacity(64),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RamCleanResult {
    pub before_used_mb: u64,
    pub after_used_mb: u64,
    pub freed_mb: i64,
    pub trimmed_processes: usize,
    pub standby_purged: bool,
    pub timestamp: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuestionnaireAnswers {
    pub uses_vms: bool,
    pub uses_printers: bool,
    pub uses_bluetooth: bool,
    pub uses_xbox_gaming: bool,
    pub uses_onedrive: bool,
    pub uses_remote_desktop: bool,
    pub uses_biometrics_camera: bool,
    pub reduce_telemetry: bool,
    pub optimize_startup_apps: bool,
}

impl Default for QuestionnaireAnswers {
    fn default() -> Self {
        Self {
            uses_vms: false,
            uses_printers: true,
            uses_bluetooth: true,
            uses_xbox_gaming: false,
            uses_onedrive: false,
            uses_remote_desktop: false,
            uses_biometrics_camera: true,
            reduce_telemetry: true,
            optimize_startup_apps: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptimizationTargetKind {
    Service,
    ScheduledTask,
    StartupRegistry,
}

impl OptimizationTargetKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Service => "Servicio",
            Self::ScheduledTask => "Tarea Programada",
            Self::StartupRegistry => "Inicio de Windows",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OptimizationAction {
    pub id: String,
    pub kind: OptimizationTargetKind,
    pub name: String,
    pub target: String,
    pub description: String,
    pub category: String,
    pub current_state: String,
    pub target_state: String,
    pub selected: bool,
    pub reg_hive: Option<String>,
    pub reg_subkey: Option<String>,
    pub reg_value_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServiceBackup {
    pub service_name: String,
    pub display_name: String,
    pub original_start_type: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskBackup {
    pub task_path: String,
    pub originally_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartupBackup {
    pub hive: String,
    pub subkey: String,
    pub value_name: String,
    pub original_value: Option<String>,
    pub original_approved_bytes: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub id: String,
    pub label: String,
    pub created_at: String,
    pub is_original_baseline: bool,
    pub services: Vec<ServiceBackup>,
    pub tasks: Vec<TaskBackup>,
    pub startup_entries: Vec<StartupBackup>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WidgetConfig {
    pub enabled: bool,
    pub always_on_top: bool,
    pub show_cpu: bool,
    pub show_gpu: bool,
    pub show_ram: bool,
    pub show_disk: bool,
    pub show_sparklines: bool,
    pub compact_mode: bool,
    pub opacity: f32,
    pub pos_x: Option<f32>,
    pub pos_y: Option<f32>,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            always_on_top: false,
            show_cpu: true,
            show_gpu: true,
            show_ram: true,
            show_disk: true,
            show_sparklines: true,
            compact_mode: false,
            opacity: 0.94,
            pos_x: None,
            pos_y: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub dark_mode: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    pub installer: InstallerSettings,
    pub questionnaire: QuestionnaireAnswers,
    pub widget: WidgetConfig,
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("WinInstallOptimizer")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn snapshots_dir() -> PathBuf {
        Self::config_dir().join("snapshots")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(cfg) = serde_json::from_str::<Self>(&text)
        {
            return cfg;
        }
        Self {
            dark_mode: true,
            ..Default::default()
        }
    }

    pub fn save(&self) {
        let dir = Self::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::config_path(), json);
        }
    }
}
