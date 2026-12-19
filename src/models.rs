use gpui::RenderImage;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTab {
    Installer,
    MetricsAndRam,
    DiskCleaner,
    DriverBackup,
    UserFiles,
    AdvancedOptimizer,
    Automation,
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
    #[serde(default)]
    pub sys_disk_used_percent: f32,
    #[serde(default)]
    pub sys_disk_used_gb: f32,
    #[serde(default)]
    pub sys_disk_total_gb: f32,
    #[serde(default)]
    pub idle_seconds: u64,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AutomationProfilePreset {
    #[default]
    Balanced,
    Gaming,
    Workstation,
    StorageGuard,
    Custom,
}

impl AutomationProfilePreset {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Balanced => "Equilibrado 24/7",
            Self::Gaming => "Gaming & Baja Latencia",
            Self::Workstation => "Workstation & Dev",
            Self::StorageGuard => "Guardián de Disco",
            Self::Custom => "Personalizado",
        }
    }

    pub fn subtitle(&self) -> &'static str {
        match self {
            Self::Balanced => "RAM al 80%, Disco al 88% y mantenimiento en inactividad",
            Self::Gaming => "Purga Standby agresiva, plan máximo rendimiento con GPU/CPU alta",
            Self::Workstation => "Protege cachés activas; libera RAM crítica (88%) y limpia temporales",
            Self::StorageGuard => "Vigilancia intensiva de capacidad C:, temporales, caché Update y DNS",
            Self::Custom => "Reglas y umbrales ajustados manualmente a tu medida",
        }
    }

    pub fn preset_rules(&self) -> Vec<AutomationRule> {
        match self {
            Self::Balanced | Self::Custom => vec![
                AutomationRule {
                    id: "rule-ram-auto".into(),
                    name: "Auto-Liberador de Memoria RAM".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::RamUsageAbove,
                    threshold: 80,
                    action: AutomationActionKind::OptimizeRam,
                    saved_script_id: None,
                    cooldown_minutes: 5,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "rule-disk-cap".into(),
                    name: "Limpiador por Capacidad de Disco C:".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::DiskCapacityAbove,
                    threshold: 88,
                    action: AutomationActionKind::CleanSystemStorage,
                    saved_script_id: None,
                    cooldown_minutes: 30,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "rule-standby-guard".into(),
                    name: "Purga Silenciosa de Caché Standby".into(),
                    enabled: false,
                    trigger: AutomationTriggerKind::StandbyRamAboveMb,
                    threshold: 4096,
                    action: AutomationActionKind::PurgeStandbyOnly,
                    saved_script_id: None,
                    cooldown_minutes: 10,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "rule-idle-maint".into(),
                    name: "Mantenimiento en Inactividad".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::SystemIdleMinutes,
                    threshold: 15,
                    action: AutomationActionKind::SmartMaintenanceCombo,
                    saved_script_id: None,
                    cooldown_minutes: 60,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "rule-cpu-tamer".into(),
                    name: "Domador de Procesos en Segundo Plano".into(),
                    enabled: false,
                    trigger: AutomationTriggerKind::CpuUsageSustainedAbove,
                    threshold: 90,
                    action: AutomationActionKind::TrimBackgroundProcesses,
                    saved_script_id: None,
                    cooldown_minutes: 5,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
            ],
            Self::Gaming => vec![
                AutomationRule {
                    id: "game-standby".into(),
                    name: "Anti-Stutter: Purga Caché Standby".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::StandbyRamAboveMb,
                    threshold: 2560,
                    action: AutomationActionKind::PurgeStandbyOnly,
                    saved_script_id: None,
                    cooldown_minutes: 5,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "game-ram".into(),
                    name: "Liberador Rápido de RAM en Juego".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::RamUsageAbove,
                    threshold: 78,
                    action: AutomationActionKind::OptimizeRam,
                    saved_script_id: None,
                    cooldown_minutes: 5,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "game-gpu-power".into(),
                    name: "Turbo Energía al Detectar Carga GPU".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::GpuUsageAbove,
                    threshold: 75,
                    action: AutomationActionKind::ActivateHighPerfPower,
                    saved_script_id: None,
                    cooldown_minutes: 30,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "game-cpu-bg".into(),
                    name: "Priorizar Primer Plano con CPU Alta".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::CpuUsageSustainedAbove,
                    threshold: 85,
                    action: AutomationActionKind::TrimBackgroundProcesses,
                    saved_script_id: None,
                    cooldown_minutes: 3,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "game-disk".into(),
                    name: "Protección de Espacio Libre en Disco".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::DiskCapacityAbove,
                    threshold: 90,
                    action: AutomationActionKind::CleanSystemStorage,
                    saved_script_id: None,
                    cooldown_minutes: 60,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
            ],
            Self::Workstation => vec![
                AutomationRule {
                    id: "ws-ram".into(),
                    name: "Rescate de RAM en Umbral Crítico".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::RamUsageAbove,
                    threshold: 88,
                    action: AutomationActionKind::OptimizeRam,
                    saved_script_id: None,
                    cooldown_minutes: 10,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "ws-disk".into(),
                    name: "Limpieza Automática de Temporales de Compilación/OS".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::DiskCapacityAbove,
                    threshold: 85,
                    action: AutomationActionKind::CleanSystemStorage,
                    saved_script_id: None,
                    cooldown_minutes: 30,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "ws-idle".into(),
                    name: "Optimización Completa en Pausa de Trabajo".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::SystemIdleMinutes,
                    threshold: 20,
                    action: AutomationActionKind::SmartMaintenanceCombo,
                    saved_script_id: None,
                    cooldown_minutes: 60,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "ws-dns".into(),
                    name: "Refresco Periódico de Caché DNS".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::PeriodicIntervalMinutes,
                    threshold: 180,
                    action: AutomationActionKind::FlushDnsAndSockets,
                    saved_script_id: None,
                    cooldown_minutes: 180,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
            ],
            Self::StorageGuard => vec![
                AutomationRule {
                    id: "sg-disk-80".into(),
                    name: "Limpieza Preventiva de Disco al 80%".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::DiskCapacityAbove,
                    threshold: 80,
                    action: AutomationActionKind::CleanSystemStorage,
                    saved_script_id: None,
                    cooldown_minutes: 30,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "sg-startup".into(),
                    name: "Limpieza Inicial al Arrancar App".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::OnAppStartup,
                    threshold: 1,
                    action: AutomationActionKind::CleanSystemStorage,
                    saved_script_id: None,
                    cooldown_minutes: 60,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "sg-periodic".into(),
                    name: "Mantenimiento Integral cada 2 Horas".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::PeriodicIntervalMinutes,
                    threshold: 120,
                    action: AutomationActionKind::SmartMaintenanceCombo,
                    saved_script_id: None,
                    cooldown_minutes: 120,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
                AutomationRule {
                    id: "sg-ram".into(),
                    name: "Liberar RAM al 82%".into(),
                    enabled: true,
                    trigger: AutomationTriggerKind::RamUsageAbove,
                    threshold: 82,
                    action: AutomationActionKind::OptimizeRam,
                    saved_script_id: None,
                    cooldown_minutes: 10,
                    trigger_count: 0,
                    last_triggered_display: None,
                    last_result_summary: None,
                },
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationTriggerKind {
    RamUsageAbove,
    DiskCapacityAbove,
    StandbyRamAboveMb,
    CpuUsageSustainedAbove,
    GpuUsageAbove,
    SystemIdleMinutes,
    PeriodicIntervalMinutes,
    OnAppStartup,
}

impl AutomationTriggerKind {
    pub const ALL: [Self; 8] = [
        Self::RamUsageAbove,
        Self::DiskCapacityAbove,
        Self::StandbyRamAboveMb,
        Self::CpuUsageSustainedAbove,
        Self::GpuUsageAbove,
        Self::SystemIdleMinutes,
        Self::PeriodicIntervalMinutes,
        Self::OnAppStartup,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::RamUsageAbove => "Memoria RAM supera %",
            Self::DiskCapacityAbove => "Capacidad Disco C: supera %",
            Self::StandbyRamAboveMb => "Caché Standby RAM supera MB",
            Self::CpuUsageSustainedAbove => "CPU sostenida (10s) supera %",
            Self::GpuUsageAbove => "Uso de GPU supera %",
            Self::SystemIdleMinutes => "PC inactiva durante minutos",
            Self::PeriodicIntervalMinutes => "Intervalo periódico (minutos)",
            Self::OnAppStartup => "Al iniciar aplicación / sesión",
        }
    }

    pub fn unit(&self) -> &'static str {
        match self {
            Self::RamUsageAbove
            | Self::DiskCapacityAbove
            | Self::CpuUsageSustainedAbove
            | Self::GpuUsageAbove => "%",
            Self::StandbyRamAboveMb => "MB",
            Self::SystemIdleMinutes | Self::PeriodicIntervalMinutes => "min",
            Self::OnAppStartup => "auto",
        }
    }

    pub fn default_threshold(&self) -> u32 {
        match self {
            Self::RamUsageAbove => 80,
            Self::DiskCapacityAbove => 85,
            Self::StandbyRamAboveMb => 3072,
            Self::CpuUsageSustainedAbove => 88,
            Self::GpuUsageAbove => 80,
            Self::SystemIdleMinutes => 15,
            Self::PeriodicIntervalMinutes => 60,
            Self::OnAppStartup => 1,
        }
    }

    pub fn step_bounds(&self) -> (u32, u32, u32) {
        match self {
            Self::RamUsageAbove => (40, 98, 5),
            Self::DiskCapacityAbove => (50, 99, 5),
            Self::StandbyRamAboveMb => (512, 32768, 512),
            Self::CpuUsageSustainedAbove => (50, 99, 5),
            Self::GpuUsageAbove => (40, 99, 5),
            Self::SystemIdleMinutes => (1, 180, 5),
            Self::PeriodicIntervalMinutes => (5, 720, 15),
            Self::OnAppStartup => (1, 1, 1),
        }
    }

    pub fn format_condition(&self, threshold: u32) -> String {
        match self {
            Self::RamUsageAbove => format!("Cuando la RAM llegue a ≥ {threshold}%"),
            Self::DiskCapacityAbove => format!("Cuando el Disco C: llegue a ≥ {threshold}% de capacidad"),
            Self::StandbyRamAboveMb => format!("Cuando la caché Standby supere ≥ {threshold} MB"),
            Self::CpuUsageSustainedAbove => format!("Cuando la CPU supere ≥ {threshold}% por 10s"),
            Self::GpuUsageAbove => format!("Cuando la GPU supere ≥ {threshold}%"),
            Self::SystemIdleMinutes => format!("Cuando el PC lleve ≥ {threshold} min inactivo"),
            Self::PeriodicIntervalMinutes => format!("Ejecutar automáticamente cada {threshold} min"),
            Self::OnAppStartup => "Al iniciar WinInstallOptimizer / Windows".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationActionKind {
    OptimizeRam,
    PurgeStandbyOnly,
    CleanSystemStorage,
    FlushDnsAndSockets,
    ActivateHighPerfPower,
    TrimBackgroundProcesses,
    SmartMaintenanceCombo,
    RunSavedScript,
}

impl AutomationActionKind {
    pub const ALL: [Self; 8] = [
        Self::OptimizeRam,
        Self::PurgeStandbyOnly,
        Self::CleanSystemStorage,
        Self::TrimBackgroundProcesses,
        Self::ActivateHighPerfPower,
        Self::FlushDnsAndSockets,
        Self::SmartMaintenanceCombo,
        Self::RunSavedScript,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::OptimizeRam => "Liberar Memoria RAM (Working Set + Standby)",
            Self::PurgeStandbyOnly => "Purgar solo Caché Standby de RAM",
            Self::CleanSystemStorage => "Limpiador Profundo de Archivos y Temporales",
            Self::FlushDnsAndSockets => "Limpiar Caché DNS y Red Local",
            Self::ActivateHighPerfPower => "Activar Plan de Energía Máximo Rendimiento",
            Self::TrimBackgroundProcesses => "Domar Procesos Pesados en Segundo Plano",
            Self::SmartMaintenanceCombo => "Combo Mantenimiento Total (RAM + Disco + DNS)",
            Self::RunSavedScript => "Ejecutar Script Guardado (IA)",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: AutomationTriggerKind,
    pub threshold: u32,
    pub action: AutomationActionKind,
    #[serde(default)]
    pub saved_script_id: Option<String>,
    pub cooldown_minutes: u32,
    #[serde(default)]
    pub trigger_count: u64,
    #[serde(default)]
    pub last_triggered_display: Option<String>,
    #[serde(default)]
    pub last_result_summary: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutomationEventLog {
    pub timestamp: String,
    pub rule_name: String,
    pub trigger_detail: String,
    pub action_summary: String,
    pub success: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutomationSettings {
    pub engine_enabled: bool,
    pub notify_on_trigger: bool,
    pub run_on_windows_startup: bool,
    pub pause_disk_clean_on_high_gpu: bool,
    pub active_profile: AutomationProfilePreset,
    pub rules: Vec<AutomationRule>,
    #[serde(default)]
    pub history: Vec<AutomationEventLog>,
}

impl Default for AutomationSettings {
    fn default() -> Self {
        let profile = AutomationProfilePreset::Balanced;
        Self {
            engine_enabled: true,
            notify_on_trigger: true,
            run_on_windows_startup: false,
            pause_disk_clean_on_high_gpu: true,
            active_profile: profile,
            rules: profile.preset_rules(),
            history: Vec::new(),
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
    #[serde(default)]
    pub automation: AutomationSettings,
    #[serde(default)]
    pub drivers: DriverSettings,
    #[serde(default)]
    pub user_files: UserFilesSettings,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DiskCleanerSubTab {
    #[default]
    QuickJunk,
    LargeFiles,
    Duplicates,
    SystemTools,
}

impl DiskCleanerSubTab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::QuickJunk => "Temporales y Caché",
            Self::LargeFiles => "Archivos Grandes",
            Self::Duplicates => "Archivos Duplicados",
            Self::SystemTools => "Herramientas de Espacio",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DriveVolumeInfo {
    pub root: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JunkCategoryId {
    UserTemp,
    WindowsTemp,
    WindowsUpdateCache,
    DirectXShaderCache,
    CrashReportsWer,
    BrowserCaches,
    ThumbnailsAndInetCache,
    AgedPrefetchAndLogs,
    RecycleBin,
}

impl JunkCategoryId {
    pub const ALL: [Self; 9] = [
        Self::UserTemp,
        Self::WindowsTemp,
        Self::WindowsUpdateCache,
        Self::BrowserCaches,
        Self::DirectXShaderCache,
        Self::CrashReportsWer,
        Self::ThumbnailsAndInetCache,
        Self::AgedPrefetchAndLogs,
        Self::RecycleBin,
    ];

    pub fn title(&self) -> &'static str {
        match self {
            Self::UserTemp => "Temporales del Usuario (%TEMP%)",
            Self::WindowsTemp => "Temporales del Sistema (Windows\\Temp)",
            Self::WindowsUpdateCache => "Caché de Windows Update (SoftwareDistribution)",
            Self::DirectXShaderCache => "Caché de Sombreadores GPU y DirectX",
            Self::CrashReportsWer => "Informes de Errores y Volcados (WER / CrashDumps)",
            Self::BrowserCaches => "Caché de Navegadores (Edge, Chrome, Brave - sin sesiones)",
            Self::ThumbnailsAndInetCache => "Caché Web Local e INetCache",
            Self::AgedPrefetchAndLogs => "Prefetch Antiguo (>14 días) y Logs CBS/DISM",
            Self::RecycleBin => "Papelera de Reciclaje de Windows",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::UserTemp => "Archivos residuales de instaladores y aplicaciones de usuario (>10 min)",
            Self::WindowsTemp => "Archivos temporales generados por servicios en segundo plano de Windows",
            Self::WindowsUpdateCache => "Paquetes de actualización ya descargados en SoftwareDistribution\\Download",
            Self::DirectXShaderCache => "Cachés gráficas regenerables (D3DSCache, NVIDIA/AMD DXCache)",
            Self::CrashReportsWer => "Reportes de diagnóstico y volcados de memoria de fallos pasados",
            Self::BrowserCaches => "Solo caché multimedia y Code Cache; conserva tus cuentas, cookies e historial",
            Self::ThumbnailsAndInetCache => "Archivos temporales de red y miniaturas desbloqueadas",
            Self::AgedPrefetchAndLogs => "Registros antiguos de mantenimiento y trazas obsoletas",
            Self::RecycleBin => "Elementos eliminados pendientes de vaciar en todas las unidades",
        }
    }

    pub fn default_selected(&self) -> bool {
        !matches!(self, Self::RecycleBin)
    }
}

#[derive(Clone, Debug)]
pub struct JunkCategoryItem {
    pub id: JunkCategoryId,
    pub selected: bool,
    pub scanned: bool,
    pub file_count: usize,
    pub size_bytes: u64,
}

impl JunkCategoryItem {
    pub fn default_list() -> Vec<Self> {
        JunkCategoryId::ALL
            .into_iter()
            .map(|id| Self {
                id,
                selected: id.default_selected(),
                scanned: false,
                file_count: 0,
                size_bytes: 0,
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct LargeFileEntry {
    pub path: PathBuf,
    pub name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub modified_display: String,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct DuplicateFileItem {
    pub path: PathBuf,
    pub modified_display: String,
    pub is_original: bool,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    pub hash_hex: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub items: Vec<DuplicateFileItem>,
}

#[derive(Clone, Debug)]
pub struct FolderHotspot {
    pub label: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

// ---------------------------------------------------------------------------
// Driver Backup & Restore Models
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DriverItemInfo {
    pub published_name: String,
    pub original_name: String,
    pub provider: String,
    pub class_name: String,
    pub version: String,
    pub date: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DriverBackupRecord {
    pub id: String,
    pub timestamp: String,
    pub backup_dir: PathBuf,
    pub driver_count: usize,
    pub total_size_bytes: u64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub drivers: Vec<DriverItemInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DriverSettings {
    #[serde(default)]
    pub selected_backup_dir: Option<PathBuf>,
    #[serde(default)]
    pub history: Vec<DriverBackupRecord>,
}

// ---------------------------------------------------------------------------
// User Files Backup / Move & Link Models
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct WindowsUserProfile {
    pub username: String,
    pub profile_path: PathBuf,
    pub is_current_user: bool,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct UserFolderInfo {
    pub username: String,
    pub is_current_user: bool,
    pub name: String,
    pub label: String,
    pub current_path: PathBuf,
    pub original_path: PathBuf,
    pub is_known_shell: bool,
    pub reg_value: Option<String>,
    pub is_junction: bool,
    pub junction_target: Option<PathBuf>,
    pub size_bytes: u64,
    pub file_count: usize,
    pub selected: bool,
}

impl UserFolderInfo {
    pub fn is_redirected(&self) -> bool {
        let cur = self.current_path.to_string_lossy().to_lowercase();
        let orig = self.original_path.to_string_lossy().to_lowercase();
        self.is_junction || cur != orig
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserFilesHistoryEntry {
    pub timestamp: String,
    pub action: String,
    pub folder_name: String,
    pub source_path: String,
    pub target_path: String,
    pub success: bool,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserFilesSettings {
    #[serde(default)]
    pub destination_root: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub create_junction_on_move: bool,
    #[serde(default)]
    pub history: Vec<UserFilesHistoryEntry>,
}

fn default_true() -> bool {
    true
}

impl Default for UserFilesSettings {
    fn default() -> Self {
        Self {
            destination_root: None,
            create_junction_on_move: true,
            history: Vec::new(),
        }
    }
}
