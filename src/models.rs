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
    ScriptGenerator,
    Widgets,
    Settings,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiProviderKind {
    Gemini,
    OpenAI,
    Claude,
}

impl AiProviderKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Gemini => "Google Gemini",
            Self::OpenAI => "ChatGPT (OpenAI)",
            Self::Claude => "Claude (Anthropic)",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            Self::Gemini => "gemini-4-hydrogen",
            Self::OpenAI => "gpt-5.4-mini",
            Self::Claude => "claude-haiku-5-5",
        }
    }

    pub fn fallback_models(&self) -> Vec<String> {
        match self {
            Self::Gemini => vec![
                "gemini-4-hydrogen".into(),
                "gemini-3.1-flash-lite".into(),
                "gemini-2.5-flash".into(),
                "gemini-2.5-flash-lite".into(),
                "gemini-flash-latest".into(),
            ],
            Self::OpenAI => vec![
                "gpt-5.4-mini".into(),
                "gpt-5.4-nano".into(),
                "gpt-5-mini".into(),
                "gpt-5-nano".into(),
            ],
            Self::Claude => vec![
                "claude-haiku-5-5".into(),
                "claude-sonnet-5-5".into(),
                "claude-opus-5-5".into(),
                "claude-fable-5-2".into(),
            ],
        }
    }

    pub fn api_key_url(&self) -> &'static str {
        match self {
            Self::Gemini => "https://aistudio.google.com/apikey",
            Self::OpenAI => "https://platform.openai.com/api-keys",
            Self::Claude => "https://console.anthropic.com/settings/keys",
        }
    }

    pub fn guide_steps(&self) -> &'static str {
        match self {
            Self::Gemini => "1. Abre Google AI Studio e inicia sesión.\n2. Haz clic en 'Create API key'.\n3. Copia la clave (AIza...) y pégala aquí. Tiene nivel gratuito.",
            Self::OpenAI => "1. Entra a OpenAI Platform -> API Keys.\n2. Crea una nueva Secret Key (sk-...).\n3. Asegúrate de tener saldo o créditos activos.",
            Self::Claude => "1. Entra a Anthropic Console -> API Keys.\n2. Haz clic en 'Create Key' (sk-ant-...).\n3. Copia la clave y pégala aquí.",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiProviderConfig {
    pub kind: AiProviderKind,
    pub enabled: bool,
    pub api_key: String,
    #[serde(default)]
    pub extra_api_keys: Vec<String>,
    pub selected_model: String,
    pub available_models: Vec<String>,
}

impl AiProviderConfig {
    pub fn new(kind: AiProviderKind) -> Self {
        Self {
            kind,
            enabled: true,
            api_key: String::new(),
            extra_api_keys: Vec::new(),
            selected_model: kind.default_model().to_string(),
            available_models: kind.fallback_models(),
        }
    }

    pub fn all_api_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        let primary = self.api_key.trim();
        if !primary.is_empty() {
            keys.push(primary.to_string());
        }
        for k in &self.extra_api_keys {
            let t = k.trim();
            if !t.is_empty() && !keys.iter().any(|existing| existing == t) {
                keys.push(t.to_string());
            }
        }
        keys
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiSettings {
    pub providers: Vec<AiProviderConfig>,
    pub enable_failover: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            providers: vec![
                AiProviderConfig::new(AiProviderKind::Gemini),
                AiProviderConfig::new(AiProviderKind::OpenAI),
                AiProviderConfig::new(AiProviderKind::Claude),
            ],
            enable_failover: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptLanguage {
    PowerShell,
    Batch,
}

impl ScriptLanguage {
    pub fn label(&self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell (.ps1)",
            Self::Batch => "Batch / CMD (.bat)",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::PowerShell => "ps1",
            Self::Batch => "bat",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedScript {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub language: ScriptLanguage,
    pub code: String,
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub dark_mode: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    pub installer: InstallerSettings,
    pub questionnaire: QuestionnaireAnswers,
    pub widget: WidgetConfig,
    #[serde(default)]
    pub ai: AiSettings,
    #[serde(default)]
    pub saved_scripts: Vec<SavedScript>,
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
