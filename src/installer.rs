use crate::models::{InstallerItem, InstallerKind, InstallerSettings, InstallerStatus};
use crate::win32;
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const BROWSER_EXES: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "iexplore.exe",
    "arc.exe",
    "zen.exe",
    "waterfox.exe",
    "librewolf.exe",
    "dragon.exe",
];

pub fn silent_presets() -> &'static [(&'static str, &'static str)] {
    &[
        ("NSIS (/S)", "/S"),
        (
            "Inno Setup",
            "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-",
        ),
        ("MSI (/qn)", "/qn /norestart ALLUSERS=1 REBOOT=ReallySuppress"),
        ("WiX Burn", "/quiet /norestart"),
        ("InstallShield", "/s /v\"/qn /norestart\""),
        ("Squirrel", "--silent"),
        ("VC++ / .NET", "/install /quiet /norestart"),
        ("Silent Genérico", "/silent /norestart"),
    ]
}

#[derive(Clone, Debug)]
pub enum ScanEvent {
    Batch(Vec<InstallerItem>),
    Finished,
}

pub fn scan_folders_streaming(
    settings: InstallerSettings,
    batch_size: usize,
    on_event: impl Fn(ScanEvent) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("installer-scanner".into())
        .spawn(move || {
            let mut seen_paths = HashSet::new();
            let mut batch = Vec::with_capacity(batch_size.max(1));
            let mut order_counter = 0usize;

            for folder in &settings.folders {
                if !folder.exists() {
                    continue;
                }
                collect_from_dir_streaming(
                    folder,
                    settings.recursive_scan,
                    0,
                    &mut seen_paths,
                    &mut batch,
                    &mut order_counter,
                    batch_size.max(1),
                    &settings.custom_args_by_id,
                    &on_event,
                );
            }

            if !batch.is_empty() {
                on_event(ScanEvent::Batch(batch));
            }
            on_event(ScanEvent::Finished);
        })
        .ok();
}

#[allow(dead_code)]
pub fn scan_folders(settings: &InstallerSettings) -> Vec<InstallerItem> {
    let mut seen_paths = HashSet::new();
    let mut results = Vec::new();
    let mut order_counter = 0usize;

    for folder in &settings.folders {
        if !folder.exists() {
            continue;
        }
        collect_from_dir_streaming(
            folder,
            settings.recursive_scan,
            0,
            &mut seen_paths,
            &mut results,
            &mut order_counter,
            usize::MAX,
            &settings.custom_args_by_id,
            &|_| {},
        );
    }

    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    for (idx, item) in results.iter_mut().enumerate() {
        item.order = idx;
    }
    results
}

#[allow(clippy::too_many_arguments)]
fn collect_from_dir_streaming(
    dir: &Path,
    recursive: bool,
    depth: usize,
    seen: &mut HashSet<String>,
    batch: &mut Vec<InstallerItem>,
    order_counter: &mut usize,
    batch_size: usize,
    custom_args: &HashMap<String, String>,
    on_event: &dyn Fn(ScanEvent),
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            if recursive && depth < 4 {
                collect_from_dir_streaming(
                    &path,
                    recursive,
                    depth + 1,
                    seen,
                    batch,
                    order_counter,
                    batch_size,
                    custom_args,
                    on_event,
                );
            }
            continue;
        }
        if !is_supported_installer(&path) {
            continue;
        }
        let canonical = std::fs::canonicalize(&path)
            .unwrap_or_else(|_| path.clone())
            .to_string_lossy()
            .to_lowercase();
        if !seen.insert(canonical.clone()) {
            continue;
        }

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        // Skip obvious uninstaller binaries
        let lower_name = file_name.to_lowercase();
        if lower_name.starts_with("unins") || lower_name.contains("uninstall") {
            continue;
        }

        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let kind = detect_installer_kind(&path);
        let silent_args = custom_args
            .get(&canonical)
            .cloned()
            .unwrap_or_else(|| kind.default_silent_args().to_string());
        let name = clean_display_name(&file_name);
        let icon = win32::extract_file_icon_render_image(&path);
        let order = *order_counter;
        *order_counter += 1;

        batch.push(InstallerItem {
            id: canonical,
            name,
            file_name,
            path,
            size_bytes,
            kind,
            silent_args,
            selected: false,
            order,
            status: InstallerStatus::Pending,
            is_msi_exclusive: kind.requires_msi_mutex(),
            icon,
            duration_secs: None,
        });

        if batch.len() >= batch_size {
            let chunk = std::mem::take(batch);
            on_event(ScanEvent::Batch(chunk));
        }
    }
}

fn is_supported_installer(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe" | "msi" | "msix" | "appx" | "msixbundle" | "bat" | "cmd" | "ps1"
    )
}

fn clean_display_name(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());
    stem.replace('_', " ")
}

/// Inspects extension, filename hints, and PE header/overlay markers to determine the silent switch family.
pub fn detect_installer_kind(path: &Path) -> InstallerKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "msi" => return InstallerKind::Msi,
        "msix" | "appx" | "msixbundle" => return InstallerKind::Msix,
        "bat" | "cmd" | "ps1" => return InstallerKind::Script,
        _ => {}
    }

    let file_lower = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if file_lower.contains("vcredist")
        || file_lower.contains("vc_redist")
        || file_lower.contains("dotnet")
        || file_lower.contains("windowsdesktop-runtime")
    {
        return InstallerKind::VcRedist;
    }

    if let Ok(mut f) = File::open(path) {
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let head_len = (len as usize).min(1_500_000);
        let mut buf = vec![0u8; head_len];
        let _ = f.read_exact(&mut buf);

        if len > 1_500_000 {
            let tail_len = ((len - 1_500_000) as usize).min(512_000);
            if f.seek(SeekFrom::End(-(tail_len as i64))).is_ok() {
                let mut tail = vec![0u8; tail_len];
                if f.read_exact(&mut tail).is_ok() {
                    buf.extend_from_slice(&tail);
                }
            }
        }

        if contains_ascii_ci(&buf, b"Inno Setup") || contains_ascii_ci(&buf, b"JR.Inno.Setup") {
            return InstallerKind::InnoSetup;
        }
        if contains_ascii_ci(&buf, b"Nullsoft") || contains_ascii_ci(&buf, b"NSIS Error") {
            return InstallerKind::Nsis;
        }
        if contains_ascii_ci(&buf, b"InstallShield") || contains_ascii_ci(&buf, b"_ISMSIDEL") {
            return InstallerKind::InstallShield;
        }
        if contains_ascii_ci(&buf, b"WixBundle") || contains_ascii_ci(&buf, b".wixburn") {
            return InstallerKind::WixBurn;
        }
        if contains_ascii_ci(&buf, b"Squirrel") {
            return InstallerKind::Squirrel;
        }
    }

    InstallerKind::UnknownExe
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

#[derive(Clone, Debug)]
pub enum InstallerEvent {
    StatusChanged {
        id: String,
        status: InstallerStatus,
        duration_secs: Option<f32>,
    },
    Log(String),
    QueueFinished,
}

#[derive(Clone)]
pub struct QueueControl {
    pub cancel_flag: Arc<AtomicBool>,
    pub force_complete_ids: Arc<Mutex<HashSet<String>>>,
}

impl QueueControl {
    pub fn new() -> Self {
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
            force_complete_ids: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

/// Executes the ordered installation queue with smart parallelism:
/// - Multiple non-MSI installers run concurrently up to `max_parallel` when `allow_parallel` is true.
/// - `.msi` (and InstallShield) installers are strictly serialized through `msi_busy`.
/// - Browser processes spawned by installers upon completion do not block the queue.
pub fn run_install_queue(
    items: Vec<InstallerItem>,
    settings: InstallerSettings,
    control: QueueControl,
    on_event: Arc<dyn Fn(InstallerEvent) + Send + Sync>,
) {
    std::thread::Builder::new()
        .name("installer-orchestrator".into())
        .spawn(move || {
            let max_workers = if settings.allow_parallel {
                settings.max_parallel.clamp(1, 6)
            } else {
                1
            };

            let pending = Arc::new(Mutex::new(items));
            let msi_busy = Arc::new(AtomicBool::new(false));
            let active_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));

            on_event(InstallerEvent::Log(format!(
                "Cola iniciada ({} hilos máx., paralelo: {})",
                max_workers,
                if settings.allow_parallel { "sí" } else { "no" }
            )));

            loop {
                if control.cancel_flag.load(Ordering::SeqCst) {
                    let mut q = pending.lock();
                    for rem in q.drain(..) {
                        on_event(InstallerEvent::StatusChanged {
                            id: rem.id,
                            status: InstallerStatus::Skipped,
                            duration_secs: None,
                        });
                    }
                    break;
                }

                // Wait if max workers are active
                if active_count.load(Ordering::SeqCst) >= max_workers {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }

                // Pick next eligible item respecting order and MSI mutex
                let next_item = {
                    let mut q = pending.lock();
                    if q.is_empty() {
                        None
                    } else if !msi_busy.load(Ordering::SeqCst) {
                        Some(q.remove(0))
                    } else if settings.allow_parallel {
                        // Look ahead for the first non-MSI installer
                        if let Some(pos) = q.iter().position(|it| !it.kind.requires_msi_mutex()) {
                            Some(q.remove(pos))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

                let Some(item) = next_item else {
                    if pending.lock().is_empty() && active_count.load(Ordering::SeqCst) == 0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                };

                let needs_msi_lock = item.kind.requires_msi_mutex();
                if needs_msi_lock {
                    msi_busy.store(true, Ordering::SeqCst);
                }
                active_count.fetch_add(1, Ordering::SeqCst);

                let msi_busy_c = msi_busy.clone();
                let active_c = active_count.clone();
                let settings_c = settings.clone();
                let control_c = control.clone();
                let on_event_c = on_event.clone();

                std::thread::Builder::new()
                    .name(format!("installer-worker-{}", item.file_name))
                    .spawn(move || {
                        run_single_installer(&item, &settings_c, &control_c, &*on_event_c);
                        if needs_msi_lock {
                            msi_busy_c.store(false, Ordering::SeqCst);
                        }
                        active_c.fetch_sub(1, Ordering::SeqCst);
                    })
                    .ok();
            }

            on_event(InstallerEvent::Log(
                "Cola de instalación finalizada.".into(),
            ));
            on_event(InstallerEvent::QueueFinished);
        })
        .ok();
}

fn run_single_installer(
    item: &InstallerItem,
    settings: &InstallerSettings,
    control: &QueueControl,
    on_event: &(dyn Fn(InstallerEvent) + Send + Sync),
) {
    let start = Instant::now();
    on_event(InstallerEvent::StatusChanged {
        id: item.id.clone(),
        status: InstallerStatus::Installing,
        duration_secs: None,
    });
    on_event(InstallerEvent::Log(format!(
        "Iniciando [{}] {} ({})",
        item.kind.label(),
        item.name,
        item.silent_args
    )));

    let child_res = spawn_installer_process(item);
    let mut child = match child_res {
        Ok(c) => c,
        Err(e) => {
            on_event(InstallerEvent::StatusChanged {
                id: item.id.clone(),
                status: InstallerStatus::Failed {
                    code: -1,
                    reason: format!("No se pudo ejecutar: {e}"),
                },
                duration_secs: Some(start.elapsed().as_secs_f32()),
            });
            return;
        }
    };

    let root_pid = child.id();
    let mut known_tree = HashSet::new();
    known_tree.insert(root_pid);
    let mut spawned_browsers: HashSet<u32> = HashSet::new();
    let mut browser_first_seen: Option<Instant> = None;

    loop {
        if control.cancel_flag.load(Ordering::SeqCst) {
            terminate_pid(root_pid);
            on_event(InstallerEvent::StatusChanged {
                id: item.id.clone(),
                status: InstallerStatus::Skipped,
                duration_secs: Some(start.elapsed().as_secs_f32()),
            });
            return;
        }

        if control.force_complete_ids.lock().remove(&item.id) {
            on_event(InstallerEvent::StatusChanged {
                id: item.id.clone(),
                status: InstallerStatus::Completed {
                    note: Some("Marcada manualmente como completada".into()),
                },
                duration_secs: Some(start.elapsed().as_secs_f32()),
            });
            return;
        }

        // Snapshot process tree to detect spawned browsers & setup children
        let (setup_children_alive, new_browsers) = inspect_process_tree(&mut known_tree);
        for bpid in new_browsers {
            if spawned_browsers.insert(bpid) && browser_first_seen.is_none() {
                browser_first_seen = Some(Instant::now());
                on_event(InstallerEvent::Log(format!(
                    "{}: detectó apertura de navegador (PID {})",
                    item.name, bpid
                )));
            }
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                // Main process exited. Wait briefly if a non-browser setup child (unpacker) is still finishing.
                if setup_children_alive && start.elapsed() < Duration::from_secs(600) {
                    if settings.auto_complete_on_browser && !spawned_browsers.is_empty() {
                        // Browser opened and main installer exited -> mark complete right away!
                    } else {
                        std::thread::sleep(Duration::from_millis(300));
                        continue;
                    }
                }

                if settings.close_spawned_browser {
                    for &bpid in &spawned_browsers {
                        terminate_pid(bpid);
                    }
                }

                let code = status.code().unwrap_or(0);
                // 0 = success, 3010 = success (reboot required), 1641 = success (reboot initiated)
                let final_status = if code == 0 || code == 3010 || code == 1641 {
                    let note = if !spawned_browsers.is_empty() {
                        Some("Abrió página web (completada)".into())
                    } else if code == 3010 {
                        Some("Requiere reinicio posterior".into())
                    } else {
                        None
                    };
                    InstallerStatus::Completed { note }
                } else if !spawned_browsers.is_empty() && settings.auto_complete_on_browser {
                    InstallerStatus::Completed {
                        note: Some("Abrió navegador al finalizar".into()),
                    }
                } else {
                    InstallerStatus::Failed {
                        code,
                        reason: format!("Código de salida {code}"),
                    }
                };

                let elapsed = start.elapsed().as_secs_f32();
                on_event(InstallerEvent::Log(format!(
                    "{}: {} ({:.1}s)",
                    item.name,
                    final_status.label(),
                    elapsed
                )));
                on_event(InstallerEvent::StatusChanged {
                    id: item.id.clone(),
                    status: final_status,
                    duration_secs: Some(elapsed),
                });
                return;
            }
            Ok(None) => {
                // Still running: if it opened a browser and has waited >2.5s after spawning it
                // while no non-browser setup children remain, treat it as hung on post-install webpage.
                if settings.auto_complete_on_browser
                    && let Some(seen_at) = browser_first_seen
                    && seen_at.elapsed() >= Duration::from_secs(3)
                    && !setup_children_alive
                {
                    if settings.close_spawned_browser {
                        for &bpid in &spawned_browsers {
                            terminate_pid(bpid);
                        }
                    }
                    let elapsed = start.elapsed().as_secs_f32();
                    on_event(InstallerEvent::Log(format!(
                        "{}: marcada como completada tras abrir navegador ({:.1}s)",
                        item.name, elapsed
                    )));
                    on_event(InstallerEvent::StatusChanged {
                        id: item.id.clone(),
                        status: InstallerStatus::Completed {
                            note: Some("Abrió navegador; continuando cola".into()),
                        },
                        duration_secs: Some(elapsed),
                    });
                    return;
                }
            }
            Err(e) => {
                on_event(InstallerEvent::StatusChanged {
                    id: item.id.clone(),
                    status: InstallerStatus::Failed {
                        code: -1,
                        reason: e.to_string(),
                    },
                    duration_secs: Some(start.elapsed().as_secs_f32()),
                });
                return;
            }
        }

        std::thread::sleep(Duration::from_millis(250));
    }
}

fn spawn_installer_process(item: &InstallerItem) -> std::io::Result<Child> {
    let args = split_args(&item.silent_args);
    match item.kind {
        InstallerKind::Msi => {
            let mut cmd = Command::new("msiexec.exe");
            cmd.arg("/i").arg(&item.path);
            if !item.silent_args.trim().is_empty() {
                cmd.raw_arg(item.silent_args.trim());
            }
            cmd.creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        }
        InstallerKind::Msix => {
            let escaped = item.path.to_string_lossy().replace('\'', "''");
            Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!("Add-AppxPackage -Path '{escaped}'"),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        }
        InstallerKind::Script => {
            let ext = item
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "ps1" {
                let mut cmd = Command::new("powershell.exe");
                cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&item.path);
                for a in args {
                    cmd.arg(a);
                }
                cmd.creation_flags(CREATE_NO_WINDOW).spawn()
            } else {
                let mut cmd = Command::new("cmd.exe");
                cmd.arg("/C").arg(&item.path);
                for a in args {
                    cmd.arg(a);
                }
                cmd.creation_flags(CREATE_NO_WINDOW).spawn()
            }
        }
        _ => {
            let mut cmd = Command::new(&item.path);
            // Pass raw argument string via raw_arg on Windows so quoted switches like /v"/qn" stay intact
            if !item.silent_args.trim().is_empty() {
                cmd.raw_arg(item.silent_args.trim());
            }
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        }
    }
}

/// Splits space-separated CLI arguments while respecting quoted sections.
pub fn split_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            ' ' | '\t' if !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Inspects active Windows processes and updates `known_tree` with any newly spawned descendants.
/// Returns `(has_active_non_browser_children, newly_discovered_browser_pids)`.
fn inspect_process_tree(known_tree: &mut HashSet<u32>) -> (bool, Vec<u32>) {
    let mut new_browsers = Vec::new();
    let mut non_browser_children = false;

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return (false, new_browsers);
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        let mut procs = Vec::new();
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name_end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..name_end]).to_lowercase();
                procs.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);

        // Iteratively expand known_tree (excluding root PID for child count)
        let root_pid = *known_tree.iter().next().unwrap_or(&0);
        let mut changed = true;
        while changed {
            changed = false;
            for &(pid, ppid, ref name) in &procs {
                if pid != 0 && known_tree.contains(&ppid) && !known_tree.contains(&pid) {
                    if BROWSER_EXES.iter().any(|b| b == name) {
                        new_browsers.push(pid);
                    } else {
                        known_tree.insert(pid);
                        changed = true;
                    }
                }
            }
        }

        for &(pid, ppid, ref name) in &procs {
            if pid != root_pid
                && (known_tree.contains(&pid) || known_tree.contains(&ppid))
                && !BROWSER_EXES.iter().any(|b| b == name)
            {
                non_browser_children = true;
            }
        }
    }

    (non_browser_children, new_browsers)
}

fn terminate_pid(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn split_args_preserves_quotes() {
        let args = split_args(r#"/s /v"/qn /norestart" ALLUSERS=1"#);
        assert_eq!(args, vec!["/s", r#"/v"/qn /norestart""#, "ALLUSERS=1"]);
    }

    #[test]
    fn detect_msi_and_scripts_by_extension() {
        assert_eq!(detect_installer_kind(Path::new("app.msi")), InstallerKind::Msi);
        assert!(InstallerKind::Msi.requires_msi_mutex());
        assert_eq!(detect_installer_kind(Path::new("setup.ps1")), InstallerKind::Script);
        assert_eq!(detect_installer_kind(Path::new("pkg.msix")), InstallerKind::Msix);
    }

    #[test]
    fn detect_inno_and_nsis_from_binary_markers() {
        let dir = std::env::temp_dir().join("wio_test_detect");
        let _ = std::fs::create_dir_all(&dir);

        let inno_path = dir.join("fake_inno.exe");
        let mut f = File::create(&inno_path).unwrap();
        f.write_all(b"MZ....Inno Setup Setup Data").unwrap();
        assert_eq!(detect_installer_kind(&inno_path), InstallerKind::InnoSetup);

        let nsis_path = dir.join("fake_nsis.exe");
        let mut f2 = File::create(&nsis_path).unwrap();
        f2.write_all(b"MZ....NullsoftInst").unwrap();
        assert_eq!(detect_installer_kind(&nsis_path), InstallerKind::Nsis);
        assert!(!InstallerKind::Nsis.requires_msi_mutex());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
