use crate::models::{
    AppConfig, OptimizationAction, OptimizationTargetKind, QuestionnaireAnswers, RamCleanResult,
    ServiceBackup, StartupBackup, SystemSnapshot, TaskBackup,
};
use crate::win32;
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_ITEMS, HMODULE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Services::{
    ChangeServiceConfigW, CloseServiceHandle, ENUM_SERVICE_TYPE, OpenSCManagerW, OpenServiceW,
    QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_MANAGER_ALL_ACCESS, SERVICE_AUTO_START,
    SERVICE_CHANGE_CONFIG, SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_ERROR,
    SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_START_TYPE,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA,
};
use windows::core::{PCWSTR, PWSTR, s, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;

type NtSetSystemInformationFn = unsafe extern "system" fn(i32, *mut c_void, u32) -> i32;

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

fn current_used_ram_mb() -> u64 {
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let _ = GlobalMemoryStatusEx(&mut mem);
        mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys) / (1024 * 1024)
    }
}

/// Performs 1-click RAM optimization:
/// 1. Trims working sets of running processes (`EmptyWorkingSet`).
/// 2. Flushes modified page list and purges standby list (`NtSetSystemInformation`).
pub fn optimize_ram_now() -> RamCleanResult {
    let before_used_mb = current_used_ram_mb();

    enable_privilege(w!("SeIncreaseQuotaPrivilege"));
    enable_privilege(w!("SeProfileSingleProcessPrivilege"));
    enable_privilege(w!("SeDebugPrivilege"));

    let mut trimmed = 0usize;
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let pid = entry.th32ProcessID;
                    if pid > 4 {
                        if let Ok(hproc) =
                            OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, false, pid)
                        {
                            if EmptyWorkingSet(hproc).is_ok() {
                                trimmed += 1;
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
    }

    let mut standby_purged = false;
    unsafe {
        if let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) {
            let ntdll: HMODULE = ntdll;
            if let Some(proc_addr) = GetProcAddress(ntdll, s!("NtSetSystemInformation")) {
                let nt_set: NtSetSystemInformationFn = std::mem::transmute(proc_addr);
                for mut cmd in [3i32, 4i32, 2i32] {
                    let status = nt_set(
                        SYSTEM_MEMORY_LIST_INFORMATION,
                        &mut cmd as *mut i32 as *mut c_void,
                        std::mem::size_of::<i32>() as u32,
                    );
                    if cmd == 4 && status == 0 {
                        standby_purged = true;
                    }
                }
            }
        }
    }

    std::thread::sleep(std::time::Duration::from_millis(120));
    let after_used_mb = current_used_ram_mb();
    let freed_mb = before_used_mb as i64 - after_used_mb as i64;

    RamCleanResult {
        before_used_mb,
        after_used_mb,
        freed_mb,
        trimmed_processes: trimmed,
        standby_purged,
        timestamp: Local::now().format("%H:%M:%S").to_string(),
    }
}

fn start_type_label(st: u32) -> &'static str {
    if st == SERVICE_DISABLED.0 {
        "Deshabilitado"
    } else if st == SERVICE_DEMAND_START.0 {
        "Manual"
    } else if st == SERVICE_AUTO_START.0 {
        "Automático"
    } else {
        "Otro"
    }
}

fn query_service_start_type(service_name: &str) -> Option<(u32, String)> {
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_ALL_ACCESS).ok()?;
        let name_w = win32::str_to_wide(service_name);
        let svc = OpenServiceW(scm, PCWSTR(name_w.as_ptr()), SERVICE_QUERY_CONFIG).ok();
        let Some(svc) = svc else {
            let _ = CloseServiceHandle(scm);
            return None;
        };

        let mut needed = 0u32;
        let _ = QueryServiceConfigW(svc, None, 0, &mut needed);
        let res = if needed > 0 {
            let mut buf = vec![0u8; needed as usize];
            let cfg_ptr = buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW;
            if QueryServiceConfigW(svc, Some(cfg_ptr), needed, &mut needed).is_ok() {
                let cfg = &*cfg_ptr;
                let disp = if cfg.lpDisplayName.is_null() {
                    service_name.to_string()
                } else {
                    cfg.lpDisplayName.to_string().unwrap_or_else(|_| service_name.to_string())
                };
                Some((cfg.dwStartType.0, disp))
            } else {
                None
            }
        } else {
            None
        };

        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        res
    }
}

fn set_service_start_type(service_name: &str, start_type: u32) -> Result<(), String> {
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_ALL_ACCESS)
            .map_err(|e| format!("OpenSCManagerW: {e}"))?;
        let name_w = win32::str_to_wide(service_name);
        let svc = OpenServiceW(scm, PCWSTR(name_w.as_ptr()), SERVICE_CHANGE_CONFIG)
            .map_err(|e| {
                let _ = CloseServiceHandle(scm);
                format!("OpenServiceW({service_name}): {e}")
            })?;

        let res = ChangeServiceConfigW(
            svc,
            ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
            SERVICE_START_TYPE(start_type),
            SERVICE_ERROR(SERVICE_NO_CHANGE),
            PCWSTR::null(),
            PCWSTR::null(),
            None,
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
        )
        .map_err(|e| format!("ChangeServiceConfigW({service_name}): {e}"));

        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        res
    }
}

/// Queries all scheduled tasks once via `schtasks /Query /FO CSV /NH` -> map of `task_path_lower -> (exact_path, enabled)`.
fn query_scheduled_tasks_map() -> HashMap<String, (String, bool)> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("schtasks.exe")
        .args(["/Query", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return map;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let cols = parse_csv_line(line);
        if cols.len() >= 3 {
            let path = cols[0].trim().to_string();
            let status = cols[2].trim().to_lowercase();
            let enabled = status != "disabled" && status != "deshabilitado";
            if path.starts_with('\\') {
                map.insert(path.to_lowercase(), (path, enabled));
            }
        }
    }
    map
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                cols.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    cols.push(cur);
    cols
}

fn set_scheduled_task_enabled(task_path: &str, enable: bool) -> Result<(), String> {
    let flag = if enable { "/ENABLE" } else { "/DISABLE" };
    let out = Command::new("schtasks.exe")
        .args(["/Change", "/TN", task_path, flag])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("schtasks({task_path}): {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!("schtasks({task_path}): {err}"))
    }
}

/// Scans HKCU & HKLM Run entries and checks their StartupApproved status.
fn scan_startup_entries() -> Vec<(String, String, String, String, bool, Option<Vec<u8>>)> {
    let mut items = Vec::new();
    let targets = [
        (
            "HKCU",
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
        ),
        (
            "HKLM",
            HKEY_LOCAL_MACHINE,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
        ),
    ];

    for (hive_name, root, run_subkey, approved_subkey) in targets {
        unsafe {
            let sub_w = win32::str_to_wide(run_subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let mut val_type = 0u32;
                let mut data_buf = [0u8; 2048];
                let mut data_len = data_buf.len() as u32;

                let err = RegEnumValueW(
                    hkey,
                    idx,
                    Some(PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                );
                if err == ERROR_NO_MORE_ITEMS {
                    break;
                }
                idx += 1;
                if err.is_err() {
                    continue;
                }
                let val_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let cmd_val = if val_type == REG_SZ.0 && data_len >= 2 {
                    let u16s: Vec<u16> = data_buf[..data_len as usize]
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .take_while(|&c| c != 0)
                        .collect();
                    String::from_utf16_lossy(&u16s)
                } else {
                    String::new()
                };

                let approved_bytes = read_reg_binary(root, approved_subkey, &val_name);
                let is_enabled = approved_bytes
                    .as_ref()
                    .and_then(|b| b.first().copied())
                    .map(|b| b == 0x02 || b == 0x00)
                    .unwrap_or(true);

                items.push((
                    hive_name.to_string(),
                    run_subkey.to_string(),
                    val_name,
                    cmd_val,
                    is_enabled,
                    approved_bytes,
                ));
            }
            let _ = RegCloseKey(hkey);
        }
    }
    items
}

fn hive_from_str(s: &str) -> HKEY {
    if s == "HKLM" {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    }
}

fn read_reg_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    unsafe {
        let sub_w = win32::str_to_wide(subkey);
        let val_w = win32::str_to_wide(value_name);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut ty = REG_VALUE_TYPE::default();
        let mut buf = [0u8; 64];
        let mut len = buf.len() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && len > 0 {
            Some(buf[..len as usize].to_vec())
        } else {
            None
        }
    }
}

fn write_startup_approved(
    root: HKEY,
    value_name: &str,
    bytes_opt: Option<&[u8]>,
) -> Result<(), String> {
    let approved_subkey =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    unsafe {
        let sub_w = win32::str_to_wide(approved_subkey);
        let val_w = win32::str_to_wide(value_name);
        let mut hkey = HKEY::default();
        let mut disp = Default::default();
        let err = RegCreateKeyExW(
            root,
            PCWSTR(sub_w.as_ptr()),
            Some(0),
            None,
            Default::default(),
            KEY_WRITE,
            None,
            &mut hkey,
            Some(&mut disp),
        );
        if err.is_err() {
            return Err(format!("No se pudo abrir StartupApproved ({value_name})"));
        }
        let res = match bytes_opt {
            Some(bytes) => {
                RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), Some(0), REG_BINARY, Some(bytes))
                    .ok()
                    .map_err(|e| format!("RegSetValueExW({value_name}): {e}"))
            }
            None => {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
                Ok(())
            }
        };
        let _ = RegCloseKey(hkey);
        res
    }
}

struct ServiceRule {
    name: &'static str,
    category: &'static str,
    desc: &'static str,
    target_start: u32,
    apply_when: fn(&QuestionnaireAnswers) -> bool,
}

const SERVICE_RULES: &[ServiceRule] = &[
    ServiceRule {
        name: "Spooler",
        category: "Impresoras",
        desc: "Cola de impresión (solo necesaria si imprimes o usas impresoras PDF).",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_printers,
    },
    ServiceRule {
        name: "PrintNotify",
        category: "Impresoras",
        desc: "Notificaciones y extensiones de impresora.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_printers,
    },
    ServiceRule {
        name: "stisvc",
        category: "Impresoras",
        desc: "Adquisición de imágenes de Windows (escáneres).",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| !a.uses_printers,
    },
    ServiceRule {
        name: "bthserv",
        category: "Bluetooth",
        desc: "Servicio de compatibilidad con dispositivos Bluetooth.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_bluetooth,
    },
    ServiceRule {
        name: "BTAGService",
        category: "Bluetooth",
        desc: "Puerta de enlace de audio Bluetooth.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_bluetooth,
    },
    ServiceRule {
        name: "XblAuthManager",
        category: "Xbox / Gaming",
        desc: "Administrador de autenticación de Xbox Live.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_xbox_gaming,
    },
    ServiceRule {
        name: "XblGameSave",
        category: "Xbox / Gaming",
        desc: "Sincronización de partidas guardadas en Xbox Live.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_xbox_gaming,
    },
    ServiceRule {
        name: "XboxNetApiSvc",
        category: "Xbox / Gaming",
        desc: "Servicio de red de Xbox Live.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_xbox_gaming,
    },
    ServiceRule {
        name: "XboxGipSvc",
        category: "Xbox / Gaming",
        desc: "Servicio de administración de accesorios Xbox.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_xbox_gaming,
    },
    ServiceRule {
        name: "vmcompute",
        category: "Máquinas Virtuales",
        desc: "Servicio de cómputo de host Hyper-V (pasar a Manual).",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| !a.uses_vms,
    },
    ServiceRule {
        name: "vmms",
        category: "Máquinas Virtuales",
        desc: "Administración de máquinas virtuales Hyper-V (pasar a Manual).",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| !a.uses_vms,
    },
    ServiceRule {
        name: "HvHost",
        category: "Máquinas Virtuales",
        desc: "Servicio de host de hipervisor Hyper-V (pasar a Manual).",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| !a.uses_vms,
    },
    ServiceRule {
        name: "TermService",
        category: "Escritorio Remoto",
        desc: "Servicios de Escritorio Remoto (RDP).",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_remote_desktop,
    },
    ServiceRule {
        name: "SessionEnv",
        category: "Escritorio Remoto",
        desc: "Configuración de Escritorio Remoto.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_remote_desktop,
    },
    ServiceRule {
        name: "UmRdpService",
        category: "Escritorio Remoto",
        desc: "Redirector de dispositivos de Escritorio Remoto.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_remote_desktop,
    },
    ServiceRule {
        name: "WbioSrvc",
        category: "Biometría / Cámara",
        desc: "Servicio biométrico de Windows (huella/rostro Windows Hello).",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| !a.uses_biometrics_camera,
    },
    ServiceRule {
        name: "FrameServer",
        category: "Biometría / Cámara",
        desc: "Servidor de fotogramas de cámara de Windows.",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| !a.uses_biometrics_camera,
    },
    ServiceRule {
        name: "DiagTrack",
        category: "Telemetría",
        desc: "Experiencias del usuario conectado y telemetría de Windows.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| a.reduce_telemetry,
    },
    ServiceRule {
        name: "dmwappushservice",
        category: "Telemetría",
        desc: "Enrutamiento de mensajes WAP de administración de dispositivos.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| a.reduce_telemetry,
    },
    ServiceRule {
        name: "MapsBroker",
        category: "Telemetría",
        desc: "Administrador de mapas descargados en segundo plano.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| a.reduce_telemetry,
    },
    ServiceRule {
        name: "RetailDemo",
        category: "Telemetría",
        desc: "Servicio de demostración comercial en tienda.",
        target_start: SERVICE_DISABLED.0,
        apply_when: |a| a.reduce_telemetry,
    },
    ServiceRule {
        name: "WerSvc",
        category: "Telemetría",
        desc: "Servicio de informes de errores de Windows (pasar a Manual).",
        target_start: SERVICE_DEMAND_START.0,
        apply_when: |a| a.reduce_telemetry,
    },
];

struct TaskRule {
    path: &'static str,
    label: &'static str,
    category: &'static str,
    desc: &'static str,
    apply_when: fn(&QuestionnaireAnswers) -> bool,
}

const TASK_RULES: &[TaskRule] = &[
    TaskRule {
        path: "\\Microsoft\\Windows\\Application Experience\\Microsoft Compatibility Appraiser",
        label: "Compatibility Appraiser",
        category: "Telemetría",
        desc: "Recopila telemetría de compatibilidad de aplicaciones.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\Application Experience\\ProgramDataUpdater",
        label: "ProgramDataUpdater",
        category: "Telemetría",
        desc: "Envía datos de telemetría de programas a Microsoft.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\Customer Experience Improvement Program\\Consolidator",
        label: "CEIP Consolidator",
        category: "Telemetría",
        desc: "Programa de mejora de experiencia del cliente.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\Customer Experience Improvement Program\\UsbCeip",
        label: "CEIP USB",
        category: "Telemetría",
        desc: "Recopila estadísticas de uso de dispositivos USB.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\DiskDiagnostic\\Microsoft-Windows-DiskDiagnosticDataCollector",
        label: "DiskDiagnostic Collector",
        category: "Telemetría",
        desc: "Envía información general de disco y sistema a Microsoft.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\Maps\\MapsUpdateTask",
        label: "Maps Update Task",
        category: "Telemetría",
        desc: "Comprueba actualizaciones de mapas sin conexión.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\Windows\\Maps\\MapsToastTask",
        label: "Maps Toast Task",
        category: "Telemetría",
        desc: "Notificaciones en segundo plano de Mapas.",
        apply_when: |a| a.reduce_telemetry,
    },
    TaskRule {
        path: "\\Microsoft\\XblGameSave\\XblGameSaveTask",
        label: "Xbox GameSave Task",
        category: "Xbox / Gaming",
        desc: "Tarea programada de guardado de Xbox Live.",
        apply_when: |a| !a.uses_xbox_gaming,
    },
];

/// Builds a live list of recommended optimization actions tailored to the user's answers.
pub fn build_optimization_plan(answers: &QuestionnaireAnswers) -> Vec<OptimizationAction> {
    let mut actions = Vec::new();

    for rule in SERVICE_RULES {
        if !(rule.apply_when)(answers) {
            continue;
        }
        if let Some((cur_start, disp)) = query_service_start_type(rule.name) {
            if cur_start == rule.target_start {
                continue;
            }
            actions.push(OptimizationAction {
                id: format!("svc:{}", rule.name),
                kind: OptimizationTargetKind::Service,
                name: disp,
                target: rule.name.to_string(),
                description: rule.desc.to_string(),
                category: rule.category.to_string(),
                current_state: start_type_label(cur_start).to_string(),
                target_state: start_type_label(rule.target_start).to_string(),
                selected: true,
                reg_hive: None,
                reg_subkey: None,
                reg_value_name: None,
            });
        }
    }

    let task_map = query_scheduled_tasks_map();
    for rule in TASK_RULES {
        if !(rule.apply_when)(answers) {
            continue;
        }
        if let Some((exact_path, enabled)) = task_map.get(&rule.path.to_lowercase()) {
            if !*enabled {
                continue;
            }
            actions.push(OptimizationAction {
                id: format!("task:{}", exact_path),
                kind: OptimizationTargetKind::ScheduledTask,
                name: rule.label.to_string(),
                target: exact_path.clone(),
                description: rule.desc.to_string(),
                category: rule.category.to_string(),
                current_state: "Habilitada".into(),
                target_state: "Deshabilitada".into(),
                selected: true,
                reg_hive: None,
                reg_subkey: None,
                reg_value_name: None,
            });
        }
    }

    // Dynamic OneDrive tasks if user does not use OneDrive
    if !answers.uses_onedrive {
        for (lower_path, (exact_path, enabled)) in &task_map {
            if lower_path.contains("onedrive") && *enabled {
                actions.push(OptimizationAction {
                    id: format!("task:{exact_path}"),
                    kind: OptimizationTargetKind::ScheduledTask,
                    name: format!("OneDrive: {}", exact_path.rsplit('\\').next().unwrap_or(exact_path)),
                    target: exact_path.clone(),
                    description: "Tarea de actualización/sincronización de OneDrive.".into(),
                    category: "Nube / OneDrive".into(),
                    current_state: "Habilitada".into(),
                    target_state: "Deshabilitada".into(),
                    selected: true,
                    reg_hive: None,
                    reg_subkey: None,
                    reg_value_name: None,
                });
            }
        }
    }

    // Startup entries
    if answers.optimize_startup_apps || !answers.uses_onedrive {
        for (hive, subkey, val_name, cmd_val, is_enabled, _) in scan_startup_entries() {
            if !is_enabled {
                continue;
            }
            let lower = val_name.to_lowercase();
            // Protect critical security / audio / system tray drivers from auto-selection
            let is_critical = lower.contains("securityhealth")
                || lower.contains("defender")
                || lower.contains("realtek")
                || lower.contains("wininstalloptimizer");
            if is_critical {
                continue;
            }

            let is_onedrive = lower.contains("onedrive");
            if !answers.optimize_startup_apps && !(is_onedrive && !answers.uses_onedrive) {
                continue;
            }

            let auto_select = is_onedrive
                || lower.contains("steam")
                || lower.contains("epic")
                || lower.contains("discord")
                || lower.contains("spotify")
                || lower.contains("adobe")
                || lower.contains("teams")
                || lower.contains("edge");

            actions.push(OptimizationAction {
                id: format!("startup:{hive}:{val_name}"),
                kind: OptimizationTargetKind::StartupRegistry,
                name: val_name.clone(),
                target: cmd_val,
                description: format!("Entrada de inicio automático en {hive}\\...\\Run"),
                category: if is_onedrive {
                    "Nube / OneDrive".into()
                } else {
                    "Inicio de Windows".into()
                },
                current_state: "Habilitado".into(),
                target_state: "Deshabilitado".into(),
                selected: auto_select,
                reg_hive: Some(hive),
                reg_subkey: Some(subkey),
                reg_value_name: Some(val_name),
            });
        }
    }

    actions
}

fn original_baseline_path() -> std::path::PathBuf {
    AppConfig::snapshots_dir().join("original_baseline.json")
}

pub fn load_snapshots() -> Vec<SystemSnapshot> {
    let dir = AppConfig::snapshots_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(snap) = serde_json::from_str::<SystemSnapshot>(&text)
        {
            list.push(snap);
        }
    }
    list.sort_by(|a, b| {
        b.is_original_baseline
            .cmp(&a.is_original_baseline)
            .then_with(|| b.created_at.cmp(&a.created_at))
    });
    list
}

/// Captures a baseline snapshot of all selected actions BEFORE applying changes,
/// preserves/merges the immutable `original_baseline.json`, and executes the optimizations.
pub fn apply_optimizations_with_snapshot(actions: &[OptimizationAction]) -> (SystemSnapshot, Vec<String>) {
    let selected: Vec<&OptimizationAction> = actions.iter().filter(|a| a.selected).collect();
    let mut services_backup = Vec::new();
    let mut tasks_backup = Vec::new();
    let mut startup_backup = Vec::new();

    let task_map = query_scheduled_tasks_map();

    for act in &selected {
        match act.kind {
            OptimizationTargetKind::Service => {
                if let Some((start_type, disp)) = query_service_start_type(&act.target) {
                    services_backup.push(ServiceBackup {
                        service_name: act.target.clone(),
                        display_name: disp,
                        original_start_type: start_type,
                    });
                }
            }
            OptimizationTargetKind::ScheduledTask => {
                let enabled = task_map
                    .get(&act.target.to_lowercase())
                    .map(|(_, e)| *e)
                    .unwrap_or(true);
                tasks_backup.push(TaskBackup {
                    task_path: act.target.clone(),
                    originally_enabled: enabled,
                });
            }
            OptimizationTargetKind::StartupRegistry => {
                if let (Some(hive), Some(subkey), Some(val_name)) =
                    (&act.reg_hive, &act.reg_subkey, &act.reg_value_name)
                {
                    let root = hive_from_str(hive);
                    let approved = read_reg_binary(
                        root,
                        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
                        val_name,
                    );
                    startup_backup.push(StartupBackup {
                        hive: hive.clone(),
                        subkey: subkey.clone(),
                        value_name: val_name.clone(),
                        original_value: Some(act.target.clone()),
                        original_approved_bytes: approved,
                    });
                }
            }
        }
    }

    let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let id_stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();

    let _ = std::fs::create_dir_all(AppConfig::snapshots_dir());

    // Maintain original_baseline.json with the very first original state of every touched item
    let orig_path = original_baseline_path();
    if orig_path.exists() {
        if let Ok(text) = std::fs::read_to_string(&orig_path)
            && let Ok(mut orig) = serde_json::from_str::<SystemSnapshot>(&text)
        {
            let existing_svcs: HashSet<String> =
                orig.services.iter().map(|s| s.service_name.to_lowercase()).collect();
            for s in &services_backup {
                if !existing_svcs.contains(&s.service_name.to_lowercase()) {
                    orig.services.push(s.clone());
                }
            }
            let existing_tasks: HashSet<String> =
                orig.tasks.iter().map(|t| t.task_path.to_lowercase()).collect();
            for t in &tasks_backup {
                if !existing_tasks.contains(&t.task_path.to_lowercase()) {
                    orig.tasks.push(t.clone());
                }
            }
            let existing_start: HashSet<String> = orig
                .startup_entries
                .iter()
                .map(|e| format!("{}:{}", e.hive, e.value_name).to_lowercase())
                .collect();
            for e in &startup_backup {
                let key = format!("{}:{}", e.hive, e.value_name).to_lowercase();
                if !existing_start.contains(&key) {
                    orig.startup_entries.push(e.clone());
                }
            }
            if let Ok(json) = serde_json::to_string_pretty(&orig) {
                let _ = std::fs::write(&orig_path, json);
            }
        }
    } else {
        let orig = SystemSnapshot {
            id: "original_baseline".into(),
            label: "Estado Original del Sistema".into(),
            created_at: now_str.clone(),
            is_original_baseline: true,
            services: services_backup.clone(),
            tasks: tasks_backup.clone(),
            startup_entries: startup_backup.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&orig) {
            let _ = std::fs::write(&orig_path, json);
        }
    }

    let snapshot = SystemSnapshot {
        id: format!("snap_{id_stamp}"),
        label: format!("Respaldo previo ({now_str})"),
        created_at: now_str,
        is_original_baseline: false,
        services: services_backup,
        tasks: tasks_backup,
        startup_entries: startup_backup,
    };
    let snap_path = AppConfig::snapshots_dir().join(format!("{}.json", snapshot.id));
    if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
        let _ = std::fs::write(&snap_path, json);
    }

    // Apply optimizations
    let mut logs = Vec::new();
    for act in selected {
        match act.kind {
            OptimizationTargetKind::Service => {
                let target_code = match act.target_state.as_str() {
                    "Deshabilitado" => SERVICE_DISABLED.0,
                    "Manual" => SERVICE_DEMAND_START.0,
                    _ => SERVICE_AUTO_START.0,
                };
                match set_service_start_type(&act.target, target_code) {
                    Ok(()) => logs.push(format!("Servicio {} -> {}", act.target, act.target_state)),
                    Err(e) => logs.push(format!("Error servicio {}: {e}", act.target)),
                }
            }
            OptimizationTargetKind::ScheduledTask => {
                match set_scheduled_task_enabled(&act.target, false) {
                    Ok(()) => logs.push(format!("Tarea {} -> Deshabilitada", act.name)),
                    Err(e) => logs.push(format!("Error tarea {}: {e}", act.name)),
                }
            }
            OptimizationTargetKind::StartupRegistry => {
                if let (Some(hive), Some(val_name)) = (&act.reg_hive, &act.reg_value_name) {
                    let disabled_bytes: [u8; 12] = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
                    match write_startup_approved(
                        hive_from_str(hive),
                        val_name,
                        Some(&disabled_bytes),
                    ) {
                        Ok(()) => logs.push(format!("Inicio {} -> Deshabilitado", val_name)),
                        Err(e) => logs.push(format!("Error inicio {}: {e}", val_name)),
                    }
                }
            }
        }
    }

    (snapshot, logs)
}

/// Reverts all services, scheduled tasks, and startup entries in `snapshot` back to their recorded original states.
pub fn restore_snapshot(snapshot: &SystemSnapshot) -> Vec<String> {
    let mut logs = Vec::new();

    for svc in &snapshot.services {
        match set_service_start_type(&svc.service_name, svc.original_start_type) {
            Ok(()) => logs.push(format!(
                "Servicio {} restaurado a {}",
                svc.service_name,
                start_type_label(svc.original_start_type)
            )),
            Err(e) => logs.push(format!("Error restaurando {}: {e}", svc.service_name)),
        }
    }

    for task in &snapshot.tasks {
        match set_scheduled_task_enabled(&task.task_path, task.originally_enabled) {
            Ok(()) => logs.push(format!(
                "Tarea {} restaurada ({})",
                task.task_path,
                if task.originally_enabled {
                    "Habilitada"
                } else {
                    "Deshabilitada"
                }
            )),
            Err(e) => logs.push(format!("Error restaurando tarea {}: {e}", task.task_path)),
        }
    }

    for entry in &snapshot.startup_entries {
        match write_startup_approved(
            hive_from_str(&entry.hive),
            &entry.value_name,
            entry.original_approved_bytes.as_deref(),
        ) {
            Ok(()) => logs.push(format!("Inicio {} restaurado", entry.value_name)),
            Err(e) => logs.push(format!("Error restaurando {}: {e}", entry.value_name)),
        }
    }

    logs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_json_roundtrip_preserves_original_state() {
        let snap = SystemSnapshot {
            id: "original_baseline".into(),
            label: "Estado Original".into(),
            created_at: "2026-12-11 20:00:00".into(),
            is_original_baseline: true,
            services: vec![ServiceBackup {
                service_name: "Spooler".into(),
                display_name: "Print Spooler".into(),
                original_start_type: 2,
            }],
            tasks: vec![TaskBackup {
                task_path: "\\Microsoft\\Windows\\Maps\\MapsUpdateTask".into(),
                originally_enabled: true,
            }],
            startup_entries: vec![StartupBackup {
                hive: "HKCU".into(),
                subkey: "Software\\Microsoft\\Windows\\CurrentVersion\\Run".into(),
                value_name: "OneDrive".into(),
                original_value: Some("C:\\OneDrive.exe".into()),
                original_approved_bytes: Some(vec![2, 0, 0, 0]),
            }],
        };

        let json = serde_json::to_string(&snap).unwrap();
        let parsed: SystemSnapshot = serde_json::from_str(&json).unwrap();
        assert!(parsed.is_original_baseline);
        assert_eq!(parsed.services[0].original_start_type, 2);
        assert!(parsed.tasks[0].originally_enabled);
        assert_eq!(parsed.startup_entries[0].original_approved_bytes, Some(vec![2, 0, 0, 0]));
    }
}
