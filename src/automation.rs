use crate::models::{
    AutomationActionKind, AutomationEventLog, AutomationRule, AutomationSettings,
    AutomationTriggerKind, RamCleanResult, SavedScript, ScriptLanguage, SystemMetricsPoint,
};
use crate::optimizer;
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{CloseHandle, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA, SetPriorityClass,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{PCWSTR, s, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const STARTUP_TASK_NAME: &str = "WinInstallOptimizer_AutoEngine";

type NtSetSystemInformationFn = unsafe extern "system" fn(i32, *mut c_void, u32) -> i32;

#[derive(Clone, Debug)]
pub struct AutomationCompletion {
    pub rule_id: String,
    pub rule_name: String,
    pub trigger_detail: String,
    pub action_summary: String,
    pub success: bool,
    pub timestamp: String,
    pub ram_result: Option<RamCleanResult>,
}

pub struct AutomationRuntime {
    started_at: Instant,
    startup_rules_evaluated: bool,
    last_eval_at: Instant,
    last_fired_at: HashMap<String, Instant>,
    sustained_hits: HashMap<String, u32>,
    in_flight: HashSet<String>,
}

impl Default for AutomationRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationRuntime {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            started_at: now,
            startup_rules_evaluated: false,
            last_eval_at: now,
            last_fired_at: HashMap::new(),
            sustained_hits: HashMap::new(),
            in_flight: HashSet::new(),
        }
    }

    pub fn mark_finished(&mut self, rule_id: &str) {
        self.in_flight.remove(rule_id);
        self.last_fired_at.insert(rule_id.to_string(), Instant::now());
    }

    pub fn is_rule_running(&self, rule_id: &str) -> bool {
        self.in_flight.contains(rule_id)
    }

    /// Returns remaining cooldown seconds for a rule, or `0` if ready.
    pub fn remaining_cooldown_secs(&self, rule: &AutomationRule) -> u64 {
        let Some(prev) = self.last_fired_at.get(&rule.id) else {
            return 0;
        };
        let cd = Duration::from_secs((rule.cooldown_minutes.max(1) as u64) * 60);
        let elapsed = prev.elapsed();
        if elapsed >= cd {
            0
        } else {
            (cd - elapsed).as_secs()
        }
    }

    /// Evaluates active event triggers every ~2 seconds without blocking the UI thread.
    pub fn evaluate_tick(
        &mut self,
        settings: &AutomationSettings,
        metrics: &SystemMetricsPoint,
        saved_scripts: &[SavedScript],
        tx: &Sender<AutomationCompletion>,
    ) {
        if !settings.engine_enabled {
            return;
        }
        if self.last_eval_at.elapsed() < Duration::from_millis(1900) {
            return;
        }
        self.last_eval_at = Instant::now();

        let evaluate_startup_now =
            !self.startup_rules_evaluated && self.started_at.elapsed() >= Duration::from_secs(4);
        if evaluate_startup_now {
            self.startup_rules_evaluated = true;
        }

        for rule in &settings.rules {
            if !rule.enabled || self.in_flight.contains(&rule.id) {
                continue;
            }
            if self.remaining_cooldown_secs(rule) > 0 {
                continue;
            }

            // Defer heavy disk cleanup while GPU is under heavy 3D/gaming load if configured
            if settings.pause_disk_clean_on_high_gpu
                && metrics.gpu_percent >= 65.0
                && matches!(
                    rule.action,
                    AutomationActionKind::CleanSystemStorage
                        | AutomationActionKind::SmartMaintenanceCombo
                )
            {
                continue;
            }

            let triggered_detail: Option<String> = match rule.trigger {
                AutomationTriggerKind::RamUsageAbove => {
                    if metrics.ram_percent >= rule.threshold as f32 {
                        let hits = self.sustained_hits.entry(rule.id.clone()).or_insert(0);
                        *hits += 1;
                        if *hits >= 2 {
                            *hits = 0;
                            Some(format!(
                                "RAM en {:.1}% (umbral {}%)",
                                metrics.ram_percent, rule.threshold
                            ))
                        } else {
                            None
                        }
                    } else {
                        self.sustained_hits.insert(rule.id.clone(), 0);
                        None
                    }
                }
                AutomationTriggerKind::DiskCapacityAbove => {
                    if metrics.sys_disk_total_gb > 0.0
                        && metrics.sys_disk_used_percent >= rule.threshold as f32
                    {
                        let hits = self.sustained_hits.entry(rule.id.clone()).or_insert(0);
                        *hits += 1;
                        if *hits >= 2 {
                            *hits = 0;
                            Some(format!(
                                "Disco C: en {:.1}% ({:.1}/{:.0} GB, umbral {}%)",
                                metrics.sys_disk_used_percent,
                                metrics.sys_disk_used_gb,
                                metrics.sys_disk_total_gb,
                                rule.threshold
                            ))
                        } else {
                            None
                        }
                    } else {
                        self.sustained_hits.insert(rule.id.clone(), 0);
                        None
                    }
                }
                AutomationTriggerKind::StandbyRamAboveMb => {
                    if metrics.ram_standby_mb >= rule.threshold as f32 {
                        let hits = self.sustained_hits.entry(rule.id.clone()).or_insert(0);
                        *hits += 1;
                        if *hits >= 2 {
                            *hits = 0;
                            Some(format!(
                                "Caché Standby en {:.0} MB (umbral {} MB)",
                                metrics.ram_standby_mb, rule.threshold
                            ))
                        } else {
                            None
                        }
                    } else {
                        self.sustained_hits.insert(rule.id.clone(), 0);
                        None
                    }
                }
                AutomationTriggerKind::CpuUsageSustainedAbove => {
                    if metrics.cpu_percent >= rule.threshold as f32 {
                        let hits = self.sustained_hits.entry(rule.id.clone()).or_insert(0);
                        *hits += 1;
                        // 5 ticks * ~2s = ~10 seconds of sustained high CPU
                        if *hits >= 5 {
                            *hits = 0;
                            Some(format!(
                                "CPU sostenida en {:.0}% por 10s (umbral {}%)",
                                metrics.cpu_percent, rule.threshold
                            ))
                        } else {
                            None
                        }
                    } else {
                        self.sustained_hits.insert(rule.id.clone(), 0);
                        None
                    }
                }
                AutomationTriggerKind::GpuUsageAbove => {
                    if metrics.gpu_percent >= rule.threshold as f32 {
                        let hits = self.sustained_hits.entry(rule.id.clone()).or_insert(0);
                        *hits += 1;
                        if *hits >= 3 {
                            *hits = 0;
                            Some(format!(
                                "GPU activa en {:.0}% (umbral {}%)",
                                metrics.gpu_percent, rule.threshold
                            ))
                        } else {
                            None
                        }
                    } else {
                        self.sustained_hits.insert(rule.id.clone(), 0);
                        None
                    }
                }
                AutomationTriggerKind::SystemIdleMinutes => {
                    let needed_secs = (rule.threshold.max(1) as u64) * 60;
                    if metrics.idle_seconds >= needed_secs {
                        Some(format!(
                            "Sistema inactivo por {} min",
                            metrics.idle_seconds / 60
                        ))
                    } else {
                        None
                    }
                }
                AutomationTriggerKind::PeriodicIntervalMinutes => {
                    let interval = Duration::from_secs((rule.threshold.max(1) as u64) * 60);
                    let due = match self.last_fired_at.get(&rule.id) {
                        Some(last) => last.elapsed() >= interval,
                        None => self.started_at.elapsed() >= interval,
                    };
                    if due {
                        Some(format!("Intervalo programado de {} min", rule.threshold))
                    } else {
                        None
                    }
                }
                AutomationTriggerKind::OnAppStartup => {
                    if evaluate_startup_now {
                        Some("Evento de inicio de sesión / aplicación".into())
                    } else {
                        None
                    }
                }
            };

            if let Some(detail) = triggered_detail {
                self.spawn_rule_execution(rule, detail, saved_scripts, tx);
            }
        }
    }

    /// Manually triggers a rule right now (ignoring threshold/cooldown) for testing or 1-click run.
    pub fn trigger_rule_now(
        &mut self,
        rule: &AutomationRule,
        saved_scripts: &[SavedScript],
        tx: &Sender<AutomationCompletion>,
    ) {
        if self.in_flight.contains(&rule.id) {
            return;
        }
        self.spawn_rule_execution(
            rule,
            "Disparo manual / prueba directa".into(),
            saved_scripts,
            tx,
        );
    }

    fn spawn_rule_execution(
        &mut self,
        rule: &AutomationRule,
        trigger_detail: String,
        saved_scripts: &[SavedScript],
        tx: &Sender<AutomationCompletion>,
    ) {
        self.in_flight.insert(rule.id.clone());
        let rule_id = rule.id.clone();
        let rule_name = rule.name.clone();
        let action = rule.action;
        let script_opt = match action {
            AutomationActionKind::RunSavedScript => rule
                .saved_script_id
                .as_ref()
                .and_then(|id| saved_scripts.iter().find(|s| &s.id == id).cloned())
                .or_else(|| saved_scripts.first().cloned()),
            _ => None,
        };
        let tx_clone = tx.clone();

        std::thread::Builder::new()
            .name("auto-rule-exec".into())
            .spawn(move || {
                let (success, summary, ram_result) = execute_action(action, script_opt.as_ref());
                let timestamp = Local::now().format("%H:%M:%S").to_string();
                let _ = tx_clone.send(AutomationCompletion {
                    rule_id,
                    rule_name,
                    trigger_detail,
                    action_summary: summary,
                    success,
                    timestamp,
                    ram_result,
                });
            })
            .ok();
    }
}

fn execute_action(
    action: AutomationActionKind,
    saved_script: Option<&SavedScript>,
) -> (bool, String, Option<RamCleanResult>) {
    match action {
        AutomationActionKind::OptimizeRam => {
            let res = optimizer::optimize_ram_now();
            let msg = format!(
                "RAM optimizada: {} MB liberados ({} procesos recortados)",
                res.freed_mb.max(0),
                res.trimmed_processes
            );
            (true, msg, Some(res))
        }
        AutomationActionKind::PurgeStandbyOnly => {
            let ok = purge_standby_list_only();
            if ok {
                (
                    true,
                    "Lista Caché Standby de RAM purgada sin afectar apps abiertas".into(),
                    None,
                )
            } else {
                (
                    false,
                    "No se pudo purgar Standby List (privilegio insuficiente)".into(),
                    None,
                )
            }
        }
        AutomationActionKind::CleanSystemStorage => {
            let (files, bytes) = clean_system_temporary_files();
            let mb = bytes as f64 / (1024.0 * 1024.0);
            let msg = if mb >= 1024.0 {
                format!(
                    "Limpieza de disco completada: {:.2} GB recuperados ({files} archivos)",
                    mb / 1024.0
                )
            } else {
                format!("Limpieza de disco completada: {mb:.1} MB recuperados ({files} archivos)")
            };
            (true, msg, None)
        }
        AutomationActionKind::FlushDnsAndSockets => {
            let ok = Command::new("ipconfig.exe")
                .arg("/flushdns")
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                (true, "Caché DNS vaciada correctamente".into(), None)
            } else {
                (false, "No se pudo vaciar la caché DNS".into(), None)
            }
        }
        AutomationActionKind::ActivateHighPerfPower => {
            // Try Ultimate Performance first, fallback to High Performance
            let _ = Command::new("powercfg.exe")
                .args([
                    "-duplicatescheme",
                    "e9a42b02-d5df-448d-aa00-03f14749eb61",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            let ok_ult = Command::new("powercfg.exe")
                .args(["/setactive", "e9a42b02-d5df-448d-aa00-03f14749eb61"])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok_ult {
                return (
                    true,
                    "Plan de energía Máximo Rendimiento activado".into(),
                    None,
                );
            }
            let ok_high = Command::new("powercfg.exe")
                .args(["/setactive", "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            (
                ok_high,
                if ok_high {
                    "Plan de energía Alto Rendimiento activado".into()
                } else {
                    "No se pudo cambiar el esquema de energía".into()
                },
                None,
            )
        }
        AutomationActionKind::TrimBackgroundProcesses => {
            let (trimmed, lowered) = tame_background_processes();
            (
                true,
                format!(
                    "Segundo plano optimizado: {trimmed} procesos recortados, {lowered} con prioridad reducida"
                ),
                None,
            )
        }
        AutomationActionKind::SmartMaintenanceCombo => {
            let (files, bytes) = clean_system_temporary_files();
            let ram = optimizer::optimize_ram_now();
            let _ = Command::new("ipconfig.exe")
                .arg("/flushdns")
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            let disk_mb = bytes as f64 / (1024.0 * 1024.0);
            let msg = format!(
                "Mantenimiento total: {} MB RAM + {disk_mb:.1} MB Disco ({files} arch.) + DNS limpio",
                ram.freed_mb.max(0)
            );
            (true, msg, Some(ram))
        }
        AutomationActionKind::RunSavedScript => {
            let Some(script) = saved_script else {
                return (
                    false,
                    "No hay ningún script guardado en Scripts IA para ejecutar".into(),
                    None,
                );
            };
            let ok = run_saved_script_headless(script);
            if ok {
                (
                    true,
                    format!("Script ejecutado con éxito: '{}'", script.title),
                    None,
                )
            } else {
                (
                    false,
                    format!("El script '{}' terminó con error", script.title),
                    None,
                )
            }
        }
    }
}

fn enable_privilege(name: PCWSTR) {
    unsafe {
        let mut token = Default::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return;
        }
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, name, &mut luid).is_ok() {
            let mut tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                ..Default::default()
            };
            tp.Privileges[0].Luid = luid;
            tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}

fn purge_standby_list_only() -> bool {
    enable_privilege(w!("SeProfileSingleProcessPrivilege"));
    unsafe {
        if let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll"))
            && let Some(proc) = GetProcAddress(ntdll, s!("NtSetSystemInformation"))
        {
            let nt_set: NtSetSystemInformationFn = std::mem::transmute(proc);
            let mut flush_cmd: i32 = 3; // MemoryFlushModifiedList
            let _ = nt_set(
                SYSTEM_MEMORY_LIST_INFORMATION,
                &mut flush_cmd as *mut _ as *mut c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let mut purge_cmd: i32 = 4; // MemoryPurgeStandbyList
            let status = nt_set(
                SYSTEM_MEMORY_LIST_INFORMATION,
                &mut purge_cmd as *mut _ as *mut c_void,
                std::mem::size_of::<i32>() as u32,
            );
            return status == 0;
        }
    }
    false
}

/// Safely cleans unlocked temporary files, stale Windows Update downloads, crash reports, and aged prefetch files.
pub fn clean_system_temporary_files() -> (usize, u64) {
    let mut deleted_files = 0usize;
    let mut freed_bytes = 0u64;

    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let prog_data = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());

    // 1. User %TEMP% (skip very recent files < 10 min old to never disturb active installers/scripts)
    let user_temp = std::env::temp_dir();
    clean_directory_recursive(
        &user_temp,
        Duration::from_secs(600),
        0,
        &mut deleted_files,
        &mut freed_bytes,
    );

    // 2. C:\Windows\Temp
    let win_temp = Path::new(&sys_root).join("Temp");
    if win_temp != user_temp {
        clean_directory_recursive(
            &win_temp,
            Duration::from_secs(600),
            0,
            &mut deleted_files,
            &mut freed_bytes,
        );
    }

    // 3. Windows Update downloaded package cache (older than 24h)
    let wu_download = Path::new(&sys_root)
        .join("SoftwareDistribution")
        .join("Download");
    clean_directory_recursive(
        &wu_download,
        Duration::from_secs(86_400),
        0,
        &mut deleted_files,
        &mut freed_bytes,
    );

    // 4. Windows Error Reporting (WER) archives & queues
    let wer_archive = Path::new(&prog_data)
        .join("Microsoft")
        .join("Windows")
        .join("WER")
        .join("ReportArchive");
    let wer_queue = Path::new(&prog_data)
        .join("Microsoft")
        .join("Windows")
        .join("WER")
        .join("ReportQueue");
    clean_directory_recursive(
        &wer_archive,
        Duration::from_secs(60),
        0,
        &mut deleted_files,
        &mut freed_bytes,
    );
    clean_directory_recursive(
        &wer_queue,
        Duration::from_secs(60),
        0,
        &mut deleted_files,
        &mut freed_bytes,
    );

    // 5. Stale Prefetch entries older than 14 days (keeps frequent app boot cache fast)
    let prefetch = Path::new(&sys_root).join("Prefetch");
    clean_directory_recursive(
        &prefetch,
        Duration::from_secs(14 * 86_400),
        0,
        &mut deleted_files,
        &mut freed_bytes,
    );

    // 6. LocalAppData CrashDumps & INetCache older than 24h
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let crash_dumps = Path::new(&local_app).join("CrashDumps");
        clean_directory_recursive(
            &crash_dumps,
            Duration::from_secs(3600),
            0,
            &mut deleted_files,
            &mut freed_bytes,
        );
        let d3d_cache = Path::new(&local_app).join("D3DSCache");
        clean_directory_recursive(
            &d3d_cache,
            Duration::from_secs(7 * 86_400),
            0,
            &mut deleted_files,
            &mut freed_bytes,
        );
    }

    (deleted_files, freed_bytes)
}

fn clean_directory_recursive(
    dir: &Path,
    min_age: Duration,
    depth: usize,
    deleted_files: &mut usize,
    freed_bytes: &mut u64,
) {
    if depth > 5 || !dir.exists() {
        return;
    }
    if dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("WinInstallOptimizer_scripts"))
    {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            clean_directory_recursive(&path, min_age, depth + 1, deleted_files, freed_bytes);
            if depth > 0 {
                let _ = std::fs::remove_dir(&path);
            }
        } else if meta.is_file() {
            let is_old_enough = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .map(|age| age >= min_age)
                .unwrap_or(true);
            if is_old_enough {
                let sz = meta.len();
                if std::fs::remove_file(&path).is_ok() {
                    *deleted_files += 1;
                    *freed_bytes += sz;
                }
            }
        }
    }
}

/// Trims memory and gently lowers priority of heavy non-foreground background processes.
fn tame_background_processes() -> (usize, usize) {
    enable_privilege(w!("SeIncreaseQuotaPrivilege"));
    enable_privilege(w!("SeDebugPrivilege"));

    let self_pid = std::process::id();
    let mut fg_pid = 0u32;
    unsafe {
        let fg_hwnd = GetForegroundWindow();
        if !fg_hwnd.is_invalid() {
            let _ = GetWindowThreadProcessId(fg_hwnd, Some(&mut fg_pid));
        }
    }

    let protected = [
        "system",
        "registry",
        "smss.exe",
        "csrss.exe",
        "wininit.exe",
        "services.exe",
        "lsass.exe",
        "svchost.exe",
        "dwm.exe",
        "explorer.exe",
        "audiodg.exe",
        "sihost.exe",
        "taskhostw.exe",
        "winlogon.exe",
        "win-install-optimizer.exe",
    ];

    let mut trimmed = 0usize;
    let mut lowered = 0usize;

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return (0, 0);
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 && pid != self_pid && pid != fg_pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();

                    if !protected.iter().any(|&p| p == exe_name)
                        && let Ok(hproc) = OpenProcess(
                            PROCESS_QUERY_INFORMATION
                                | PROCESS_SET_QUOTA
                                | PROCESS_SET_INFORMATION,
                            false,
                            pid,
                        )
                    {
                        let mut pmc = PROCESS_MEMORY_COUNTERS {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            ..Default::default()
                        };
                        let ws_mb = if GetProcessMemoryInfo(hproc, &mut pmc, pmc.cb).is_ok() {
                            pmc.WorkingSetSize / (1024 * 1024)
                        } else {
                            0
                        };

                        if ws_mb >= 80 && EmptyWorkingSet(hproc).is_ok() {
                            trimmed += 1;
                        }
                        if ws_mb >= 380 && SetPriorityClass(hproc, BELOW_NORMAL_PRIORITY_CLASS).is_ok()
                        {
                            lowered += 1;
                        }
                        let _ = CloseHandle(hproc);
                    }
                }

                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    (trimmed, lowered)
}

fn run_saved_script_headless(script: &SavedScript) -> bool {
    let clean_code = crate::ai::strip_markdown_code_fences(&script.code);
    let dir = std::env::temp_dir().join("WinInstallOptimizer_scripts");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("auto_task.{}", script.language.extension()));
    let content = match script.language {
        ScriptLanguage::PowerShell => format!("\u{FEFF}{clean_code}"),
        ScriptLanguage::Batch => clean_code,
    };
    if std::fs::write(&path, content.as_bytes()).is_err() {
        return false;
    }
    match script.language {
        ScriptLanguage::PowerShell => Command::new("powershell.exe")
            .args(["-STA", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&path)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false),
        ScriptLanguage::Batch => Command::new("cmd.exe")
            .arg("/C")
            .arg(&path)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false),
    }
}

/// Registers or removes an elevated Windows Task Scheduler logon task so the automation engine
/// starts automatically with Windows without UAC prompts.
pub fn configure_windows_startup_task(enable: bool) -> Result<String, String> {
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("No se pudo obtener la ruta del ejecutable: {e}"))?;
        let tr = format!("\"{}\"", exe.display());
        let out = Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                STARTUP_TASK_NAME,
                "/TR",
                &tr,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Error al invocar schtasks: {e}"))?;
        if out.status.success() {
            Ok("Tarea de auto-inicio con Windows registrada (privilegios elevados)".into())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("No se pudo registrar la tarea programada: {err}"))
        }
    } else {
        let _ = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", STARTUP_TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        Ok("Auto-inicio con Windows desactivado".into())
    }
}

/// Appends an event log entry keeping at most 40 recent entries.
pub fn push_history_log(settings: &mut AutomationSettings, entry: AutomationEventLog) {
    settings.history.insert(0, entry);
    if settings.history.len() > 40 {
        settings.history.truncate(40);
    }
}

#[cfg(test)]
mod tests {
    use crate::models::AutomationProfilePreset;

    #[test]
    fn preset_profiles_have_valid_rules_and_thresholds() {
        for preset in [
            AutomationProfilePreset::Balanced,
            AutomationProfilePreset::Gaming,
            AutomationProfilePreset::Workstation,
            AutomationProfilePreset::StorageGuard,
        ] {
            let rules = preset.preset_rules();
            assert!(!rules.is_empty());
            for r in rules {
                assert!(r.threshold >= 1);
                assert!(r.cooldown_minutes >= 1);
            }
        }
    }
}
