use crate::models::{
    DuplicateFileItem, DuplicateGroup, DriveVolumeInfo, FolderHotspot, JunkCategoryId,
    JunkCategoryItem, LargeFileEntry, format_bytes_human,
};
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetLogicalDrives};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{PCWSTR, s, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Clone, Debug)]
pub enum DiskCleanerEvent {
    Progress(String),
    JunkScanDone(Vec<(JunkCategoryId, usize, u64)>),
    JunkCleanDone {
        deleted_files: usize,
        freed_bytes: u64,
        per_category_cleared: Vec<JunkCategoryId>,
    },
    LargeFilesDone(Vec<LargeFileEntry>),
    DuplicatesDone(Vec<DuplicateGroup>),
    HotspotsDone {
        hotspots: Vec<FolderHotspot>,
        hiberfil_bytes: u64,
    },
    ToolFinished {
        success: bool,
        message: String,
    },
}

/// Enumerates mounted Windows logical volumes (`C:\`, `D:\`, etc.) and their storage capacity.
pub fn list_drive_volumes() -> Vec<DriveVolumeInfo> {
    let mut out = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for bit in 0..26u32 {
            if (mask & (1 << bit)) == 0 {
                continue;
            }
            let letter = (b'A' + bit as u8) as char;
            let root = format!("{letter}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            let mut total = 0u64;
            let mut free = 0u64;
            if GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                None,
                Some(&mut total),
                Some(&mut free),
            )
            .is_ok()
                && total > 0
            {
                let used = total.saturating_sub(free);
                let pct = ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                out.push(DriveVolumeInfo {
                    root,
                    total_bytes: total,
                    free_bytes: free,
                    used_bytes: used,
                    used_percent: pct,
                });
            }
        }
    }
    out
}

pub fn default_user_duplicate_folders() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = Path::new(&profile);
        for sub in ["Downloads", "Documents", "Desktop", "Pictures", "Videos"] {
            let p = base.join(sub);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    if dirs.is_empty() {
        dirs.push(PathBuf::from("C:\\"));
    }
    dirs
}

pub fn reveal_in_explorer(path: &Path) {
    let arg = format!("/select,\"{}\"", path.display());
    std::thread::spawn(move || {
        let _ = Command::new("explorer.exe")
            .raw_arg(&arg)
            .spawn();
    });
}

pub fn open_folder_in_explorer(path: &Path) {
    let p = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = Command::new("explorer.exe").arg(&p).spawn();
    });
}

fn category_targets(id: JunkCategoryId) -> Vec<(PathBuf, Duration)> {
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let prog_data = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();

    match id {
        JunkCategoryId::UserTemp => vec![(std::env::temp_dir(), Duration::from_secs(600))],
        JunkCategoryId::WindowsTemp => {
            let wt = Path::new(&sys_root).join("Temp");
            if wt != std::env::temp_dir() {
                vec![(wt, Duration::from_secs(600))]
            } else {
                Vec::new()
            }
        }
        JunkCategoryId::WindowsUpdateCache => vec![(
            Path::new(&sys_root)
                .join("SoftwareDistribution")
                .join("Download"),
            Duration::from_secs(3600),
        )],
        JunkCategoryId::DirectXShaderCache => {
            if local_app.is_empty() {
                return Vec::new();
            }
            let la = Path::new(&local_app);
            vec![
                (la.join("D3DSCache"), Duration::from_secs(3600)),
                (la.join("NVIDIA").join("DXCache"), Duration::from_secs(3600)),
                (la.join("NVIDIA").join("GLCache"), Duration::from_secs(3600)),
                (la.join("AMD").join("DxCache"), Duration::from_secs(3600)),
                (la.join("Temp").join("NVIDIA Corporation"), Duration::from_secs(3600)),
            ]
        }
        JunkCategoryId::CrashReportsWer => {
            let mut v = vec![
                (
                    Path::new(&prog_data)
                        .join("Microsoft")
                        .join("Windows")
                        .join("WER")
                        .join("ReportArchive"),
                    Duration::from_secs(60),
                ),
                (
                    Path::new(&prog_data)
                        .join("Microsoft")
                        .join("Windows")
                        .join("WER")
                        .join("ReportQueue"),
                    Duration::from_secs(60),
                ),
                (Path::new(&sys_root).join("Minidump"), Duration::from_secs(3600)),
            ];
            if !local_app.is_empty() {
                v.push((
                    Path::new(&local_app).join("CrashDumps"),
                    Duration::from_secs(300),
                ));
            }
            v
        }
        JunkCategoryId::BrowserCaches => {
            if local_app.is_empty() {
                return Vec::new();
            }
            let la = Path::new(&local_app);
            let browser_roots = [
                la.join("Microsoft").join("Edge").join("User Data"),
                la.join("Google").join("Chrome").join("User Data"),
                la.join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("User Data"),
            ];
            let profiles = ["Default", "Profile 1", "Profile 2", "Profile 3"];
            let cache_leafs = [
                Path::new("Cache").join("Cache_Data"),
                PathBuf::from("Code Cache"),
                PathBuf::from("GPUCache"),
            ];
            let mut out = Vec::new();
            for br in &browser_roots {
                if !br.is_dir() {
                    continue;
                }
                for prof in &profiles {
                    let pdir = br.join(prof);
                    if !pdir.is_dir() {
                        continue;
                    }
                    for leaf in &cache_leafs {
                        let target = pdir.join(leaf);
                        if target.is_dir() {
                            out.push((target, Duration::from_secs(300)));
                        }
                    }
                }
            }
            out
        }
        JunkCategoryId::ThumbnailsAndInetCache => {
            if local_app.is_empty() {
                return Vec::new();
            }
            let win_local = Path::new(&local_app).join("Microsoft").join("Windows");
            vec![
                (win_local.join("INetCache"), Duration::from_secs(1800)),
                (win_local.join("Explorer").join("ThumbCacheToDelete"), Duration::from_secs(60)),
            ]
        }
        JunkCategoryId::AgedPrefetchAndLogs => vec![
            (
                Path::new(&sys_root).join("Prefetch"),
                Duration::from_secs(14 * 86_400),
            ),
            (
                Path::new(&sys_root).join("Logs").join("CBS"),
                Duration::from_secs(3 * 86_400),
            ),
            (
                Path::new(&sys_root).join("Logs").join("DISM"),
                Duration::from_secs(3 * 86_400),
            ),
        ],
        JunkCategoryId::RecycleBin => Vec::new(),
    }
}

/// Queries total items and bytes across all Windows Recycle Bins via `shell32!SHQueryRecycleBinW`.
fn query_recycle_bin_stats() -> (usize, u64) {
    #[repr(C)]
    struct ShQueryRbInfo {
        cb_size: u32,
        i64_size: i64,
        i64_num_items: i64,
    }
    type ShQueryRecycleBinWFn = unsafe extern "system" fn(PCWSTR, *mut ShQueryRbInfo) -> i32;

    unsafe {
        let Ok(shell32) = GetModuleHandleW(w!("shell32.dll")) else {
            return (0, 0);
        };
        let Some(proc) = GetProcAddress(shell32, s!("SHQueryRecycleBinW")) else {
            return (0, 0);
        };
        let func: ShQueryRecycleBinWFn = std::mem::transmute(proc);
        let mut total_items = 0usize;
        let mut total_bytes = 0u64;

        for vol in list_drive_volumes() {
            let wide: Vec<u16> = vol.root.encode_utf16().chain(std::iter::once(0)).collect();
            let mut info = ShQueryRbInfo {
                cb_size: std::mem::size_of::<ShQueryRbInfo>() as u32,
                i64_size: 0,
                i64_num_items: 0,
            };
            if func(PCWSTR(wide.as_ptr()), &mut info) == 0 {
                if info.i64_num_items > 0 {
                    total_items += info.i64_num_items as usize;
                }
                if info.i64_size > 0 {
                    total_bytes += info.i64_size as u64;
                }
            }
        }
        (total_items, total_bytes)
    }
}

pub fn empty_recycle_bin_silent() -> bool {
    type ShEmptyRecycleBinWFn = unsafe extern "system" fn(HWND, PCWSTR, u32) -> i32;
    const SHERB_NOCONFIRMATION: u32 = 0x0000_0001;
    const SHERB_NOPROGRESSUI: u32 = 0x0000_0002;
    const SHERB_NOSOUND: u32 = 0x0000_0004;

    unsafe {
        let Ok(shell32) = GetModuleHandleW(w!("shell32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(shell32, s!("SHEmptyRecycleBinW")) else {
            return false;
        };
        let func: ShEmptyRecycleBinWFn = std::mem::transmute(proc);
        let hr = func(
            HWND::default(),
            PCWSTR::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        );
        // S_OK (0) or E_UNEXPECTED when already empty
        hr == 0 || query_recycle_bin_stats().1 == 0
    }
}

#[inline]
fn is_reparse_or_symlink(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

fn scan_or_clean_dir(
    dir: &Path,
    min_age: Duration,
    delete_files: bool,
    depth: usize,
    cancel: &AtomicBool,
    count: &mut usize,
    bytes: &mut u64,
) {
    if depth > 7 || cancel.load(Ordering::Relaxed) || !dir.exists() {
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
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_reparse_or_symlink(&meta) {
            continue;
        }
        let path = entry.path();
        if meta.is_dir() {
            scan_or_clean_dir(
                &path,
                min_age,
                delete_files,
                depth + 1,
                cancel,
                count,
                bytes,
            );
            if delete_files && depth > 0 {
                let _ = std::fs::remove_dir(&path);
            }
        } else if meta.is_file() {
            let old_enough = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .map(|age| age >= min_age)
                .unwrap_or(true);
            if old_enough {
                let sz = meta.len();
                if delete_files {
                    if std::fs::remove_file(&path).is_ok() {
                        *count += 1;
                        *bytes += sz;
                    }
                } else {
                    *count += 1;
                    *bytes += sz;
                }
            }
        }
    }
}

/// Scans all 9 junk/cache categories in the background and reports exact recoverable sizes.
pub fn start_junk_scan(cancel: Arc<AtomicBool>, tx: Sender<DiskCleanerEvent>) {
    std::thread::Builder::new()
        .name("disk-junk-scan".into())
        .spawn(move || {
            let mut results = Vec::new();
            for cat in JunkCategoryId::ALL {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let _ = tx.send(DiskCleanerEvent::Progress(format!(
                    "Analizando: {}...",
                    cat.title()
                )));
                if cat == JunkCategoryId::RecycleBin {
                    let (cnt, sz) = query_recycle_bin_stats();
                    results.push((cat, cnt, sz));
                } else {
                    let mut cnt = 0usize;
                    let mut sz = 0u64;
                    for (dir, min_age) in category_targets(cat) {
                        scan_or_clean_dir(&dir, min_age, false, 0, &cancel, &mut cnt, &mut sz);
                    }
                    results.push((cat, cnt, sz));
                }
            }
            let _ = tx.send(DiskCleanerEvent::JunkScanDone(results));
        })
        .ok();
}

/// Cleans all user-selected junk categories in the background.
pub fn start_junk_clean(
    items: Vec<JunkCategoryItem>,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiskCleanerEvent>,
) {
    std::thread::Builder::new()
        .name("disk-junk-clean".into())
        .spawn(move || {
            let mut total_deleted = 0usize;
            let mut total_freed = 0u64;
            let mut cleared_ids = Vec::new();

            for item in items.into_iter().filter(|i| i.selected) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tx.send(DiskCleanerEvent::Progress(format!(
                    "Limpiando: {}...",
                    item.id.title()
                )));
                if item.id == JunkCategoryId::RecycleBin {
                    let (before_cnt, before_sz) = query_recycle_bin_stats();
                    if empty_recycle_bin_silent() {
                        total_deleted += before_cnt;
                        total_freed += before_sz;
                        cleared_ids.push(item.id);
                    }
                } else {
                    let mut cnt = 0usize;
                    let mut sz = 0u64;
                    for (dir, min_age) in category_targets(item.id) {
                        scan_or_clean_dir(&dir, min_age, true, 0, &cancel, &mut cnt, &mut sz);
                    }
                    total_deleted += cnt;
                    total_freed += sz;
                    cleared_ids.push(item.id);
                }
            }

            let _ = tx.send(DiskCleanerEvent::JunkCleanDone {
                deleted_files: total_deleted,
                freed_bytes: total_freed,
                per_category_cleared: cleared_ids,
            });
        })
        .ok();
}

fn is_protected_system_dir(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    s.ends_with("\\windows\\winsxs")
        || s.ends_with("\\windows\\system32")
        || s.ends_with("\\windows\\syswow64")
        || s.ends_with("\\windows\\servicing")
        || s.ends_with("\\system volume information")
        || s.ends_with("\\$recycle.bin")
        || s.ends_with("\\recovery")
}

fn format_mtime(meta: &std::fs::Metadata) -> String {
    meta.modified()
        .ok()
        .map(|st| {
            let dt: DateTime<Local> = st.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(|| "—".into())
}

/// Scans a drive or folder for large files (>= `min_size_mb`), sorted descending by size.
pub fn start_large_files_scan(
    root: PathBuf,
    min_size_mb: u64,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiskCleanerEvent>,
) {
    std::thread::Builder::new()
        .name("disk-large-scan".into())
        .spawn(move || {
            let min_bytes = min_size_mb.saturating_mul(1024 * 1024);
            let mut found: Vec<LargeFileEntry> = Vec::new();
            let mut stack = vec![root];
            let mut scanned_files = 0usize;
            let mut last_tick = Instant::now();

            while let Some(dir) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if is_protected_system_dir(&dir) {
                    continue;
                }
                if last_tick.elapsed() >= Duration::from_millis(240) {
                    last_tick = Instant::now();
                    let _ = tx.send(DiskCleanerEvent::Progress(format!(
                        "Escaneados {scanned_files} archivos ({} grandes hallados) · {}",
                        found.len(),
                        dir.display()
                    )));
                }

                let Ok(entries) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let Ok(meta) = entry.metadata() else {
                        continue;
                    };
                    if is_reparse_or_symlink(&meta) {
                        continue;
                    }
                    let path = entry.path();
                    if meta.is_dir() {
                        stack.push(path);
                    } else if meta.is_file() {
                        scanned_files += 1;
                        let sz = meta.len();
                        if sz >= min_bytes {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("archivo")
                                .to_string();
                            // Skip critical root pagefile/hiberfil/swapfile from accidental manual deletion
                            let low_name = name.to_lowercase();
                            if matches!(
                                low_name.as_str(),
                                "pagefile.sys" | "hiberfil.sys" | "swapfile.sys"
                            ) {
                                continue;
                            }
                            let ext = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.to_uppercase())
                                .unwrap_or_else(|| "BIN".into());
                            let modified_display = format_mtime(&meta);
                            found.push(LargeFileEntry {
                                path,
                                name,
                                ext,
                                size_bytes: sz,
                                modified_display,
                                selected: false,
                            });
                        }
                    }
                }
            }

            found.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
            if found.len() > 500 {
                found.truncate(500);
            }
            let _ = tx.send(DiskCleanerEvent::LargeFilesDone(found));
        })
        .ok();
}

/// Computes a fast 128-bit sample fingerprint (first 8 KB + last 8 KB + file length) for Stage 2 duplicate filtering.
fn quick_edge_fingerprint(path: &Path, file_len: u64) -> Option<u128> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h1: u64 = 0xcbf29ce484222325 ^ file_len;
    let mut h2: u64 = 0x84222325cbf29ce4 ^ file_len.rotate_left(17);
    let mut buf = [0u8; 8192];

    let n1 = f.read(&mut buf).ok()?;
    mix_hash_bytes(&buf[..n1], &mut h1, &mut h2);

    if file_len > 8192 {
        let tail_pos = file_len.saturating_sub(8192);
        f.seek(SeekFrom::Start(tail_pos)).ok()?;
        let n2 = f.read(&mut buf).ok()?;
        mix_hash_bytes(&buf[..n2], &mut h1, &mut h2);
    }

    Some(((h1 as u128) << 64) | (h2 as u128))
}

/// Computes a full-file 128-bit content digest for Stage 3 exact duplicate verification.
fn full_content_digest(path: &Path, cancel: &AtomicBool) -> Option<u128> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x9e3779b97f4a7c15;
    let mut buf = vec![0u8; 65536];

    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        mix_hash_bytes(&buf[..n], &mut h1, &mut h2);
    }

    Some(((h1 as u128) << 64) | (h2 as u128))
}

#[inline]
fn mix_hash_bytes(bytes: &[u8], h1: &mut u64, h2: &mut u64) {
    for (i, &b) in bytes.iter().enumerate() {
        *h1 ^= b as u64;
        *h1 = h1.wrapping_mul(0x100000001b3);
        *h2 = h2
            .wrapping_add((b as u64).wrapping_mul(0x9e3779b97f4a7c15))
            .rotate_left(((i & 7) as u32) + 5);
    }
}

fn should_skip_duplicate_dir(path: &Path) -> bool {
    if is_protected_system_dir(path) {
        return true;
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let low = name.to_lowercase();
        if matches!(
            low.as_str(),
            ".git"
                | "node_modules"
                | "target"
                | ".venv"
                | "__pycache__"
                | "appdata"
                | "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
        ) {
            return true;
        }
    }
    false
}

/// 3-Stage Duplicate File Scanner:
/// Stage 1: Group by exact byte length.
/// Stage 2: Group by 8KB head + 8KB tail sample fingerprint.
/// Stage 3: Full byte-stream 128-bit content hash verification.
pub fn start_duplicates_scan(
    roots: Vec<PathBuf>,
    min_size_mb: u64,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiskCleanerEvent>,
) {
    std::thread::Builder::new()
        .name("disk-dup-scan".into())
        .spawn(move || {
            let min_bytes = (min_size_mb.max(1)).saturating_mul(1024 * 1024);
            let groups = find_duplicates_sync(&roots, min_bytes, &cancel, Some(&tx));
            let _ = tx.send(DiskCleanerEvent::DuplicatesDone(groups));
        })
        .ok();
}

pub fn find_duplicates_sync(
    roots: &[PathBuf],
    min_bytes: u64,
    cancel: &AtomicBool,
    tx: Option<&Sender<DiskCleanerEvent>>,
) -> Vec<DuplicateGroup> {
    let mut by_size: HashMap<u64, Vec<(PathBuf, SystemTime, String)>> = HashMap::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut scanned = 0usize;
    let mut last_tick = Instant::now();

    // Stage 1: Fast directory walk & exact byte-size bucketing
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        if let Some(t) = tx
            && last_tick.elapsed() >= Duration::from_millis(240)
        {
            last_tick = Instant::now();
            let _ = t.send(DiskCleanerEvent::Progress(format!(
                "Fase 1/3 (Tamaños): {scanned} archivos revisados · {}",
                dir.display()
            )));
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if is_reparse_or_symlink(&meta) {
                continue;
            }
            let path = entry.path();
            if meta.is_dir() {
                if !should_skip_duplicate_dir(&path) {
                    stack.push(path);
                }
            } else if meta.is_file() {
                scanned += 1;
                let sz = meta.len();
                if sz >= min_bytes {
                    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    let mdisp = format_mtime(&meta);
                    by_size.entry(sz).or_default().push((path, mtime, mdisp));
                }
            }
        }
    }

    // Stage 2: Edge 16KB sample fingerprint on same-size candidates
    let mut by_edge: HashMap<(u64, u128), Vec<(PathBuf, SystemTime, String)>> = HashMap::new();
    let size_candidates: Vec<_> = by_size
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .collect();

    for (sz, list) in size_candidates {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        if let Some(t) = tx
            && last_tick.elapsed() >= Duration::from_millis(240)
        {
            last_tick = Instant::now();
            let _ = t.send(DiskCleanerEvent::Progress(format!(
                "Fase 2/3 (Huella rápida): comparando candidatos de {}",
                format_bytes_human(sz)
            )));
        }
        for item in list {
            if let Some(fp) = quick_edge_fingerprint(&item.0, sz) {
                by_edge.entry((sz, fp)).or_default().push(item);
            }
        }
    }

    // Stage 3: Full 128-bit content hash verification
    let mut by_full: HashMap<(u64, u128), Vec<(PathBuf, SystemTime, String)>> = HashMap::new();
    for ((sz, _), list) in by_edge.into_iter().filter(|(_, l)| l.len() >= 2) {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        if let Some(t) = tx
            && last_tick.elapsed() >= Duration::from_millis(240)
        {
            last_tick = Instant::now();
            let _ = t.send(DiskCleanerEvent::Progress(format!(
                "Fase 3/3 (Verificación byte a byte): {} archivos de {}",
                list.len(),
                format_bytes_human(sz)
            )));
        }
        for item in list {
            if let Some(digest) = full_content_digest(&item.0, cancel) {
                by_full.entry((sz, digest)).or_default().push(item);
            }
        }
    }

    let mut groups: Vec<DuplicateGroup> = by_full
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .map(|((sz, digest), mut list)| {
            // Earliest modified file is preserved as the Original; newer copies pre-selected
            list.sort_by_key(|(_, mtime, _)| *mtime);
            let file_name = list[0]
                .0
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("duplicado")
                .to_string();
            let items = list
                .into_iter()
                .enumerate()
                .map(|(idx, (path, _, modified_display))| DuplicateFileItem {
                    path,
                    modified_display,
                    is_original: idx == 0,
                    selected: idx > 0,
                })
                .collect();
            DuplicateGroup {
                hash_hex: format!("{digest:032x}"),
                file_name,
                size_bytes: sz,
                items,
            }
        })
        .collect();

    // Sort by recoverable wasted space descending: size * (copies - 1)
    groups.sort_by(|a, b| {
        let waste_a = a.size_bytes.saturating_mul((a.items.len() - 1) as u64);
        let waste_b = b.size_bytes.saturating_mul((b.items.len() - 1) as u64);
        waste_b.cmp(&waste_a)
    });
    if groups.len() > 250 {
        groups.truncate(250);
    }
    groups
}

/// Deletes a list of user-selected file paths and returns `(deleted_count, freed_bytes)`.
pub fn delete_files_batch(paths: &[PathBuf]) -> (usize, u64) {
    let mut deleted = 0usize;
    let mut freed = 0u64;
    for p in paths {
        if let Ok(meta) = std::fs::metadata(p)
            && meta.is_file()
        {
            let sz = meta.len();
            if std::fs::remove_file(p).is_ok() {
                deleted += 1;
                freed += sz;
            }
        }
    }
    (deleted, freed)
}

/// Scans key user/developer directories and `hiberfil.sys` to show where disk space is concentrated.
pub fn start_hotspots_scan(tx: Sender<DiskCleanerEvent>) {
    std::thread::Builder::new()
        .name("disk-hotspots".into())
        .spawn(move || {
            let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            let hiber_path = PathBuf::from(format!("{sys_drive}\\hiberfil.sys"));
            let hiberfil_bytes = std::fs::metadata(&hiber_path)
                .map(|m| m.len())
                .unwrap_or(0);

            let mut candidates: Vec<(&str, PathBuf)> = Vec::new();
            if let Ok(profile) = std::env::var("USERPROFILE") {
                let p = Path::new(&profile);
                candidates.push(("Descargas (Downloads)", p.join("Downloads")));
                candidates.push(("Documentos", p.join("Documents")));
                candidates.push(("Videos", p.join("Videos")));
                candidates.push(("Escritorio (Desktop)", p.join("Desktop")));
                candidates.push(("Caché Rust / Cargo (.cargo)", p.join(".cargo")));
            }
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                let l = Path::new(&local);
                candidates.push(("Temporales Usuario (%TEMP%)", l.join("Temp")));
                candidates.push(("Caché npm (npm-cache)", l.join("npm-cache")));
                candidates.push(("Caché pip (Python)", l.join("pip").join("Cache")));
                candidates.push(("Datos Docker / WSL (Docker)", l.join("Docker")));
            }
            if let Ok(roam) = std::env::var("APPDATA") {
                candidates.push(("AppData Roaming", PathBuf::from(roam)));
            }

            let mut hotspots = Vec::new();
            for (label, dir) in candidates {
                if dir.is_dir() {
                    let sz = dir_size_capped(&dir, 0, 5);
                    if sz >= 10 * 1024 * 1024 {
                        hotspots.push(FolderHotspot {
                            label: label.to_string(),
                            path: dir,
                            size_bytes: sz,
                        });
                    }
                }
            }
            hotspots.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
            let _ = tx.send(DiskCleanerEvent::HotspotsDone {
                hotspots,
                hiberfil_bytes,
            });
        })
        .ok();
}

fn dir_size_capped(dir: &Path, depth: usize, max_depth: usize) -> u64 {
    if depth > max_depth {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_reparse_or_symlink(&meta) {
            continue;
        }
        if meta.is_file() {
            sum += meta.len();
        } else if meta.is_dir() {
            sum += dir_size_capped(&entry.path(), depth + 1, max_depth);
        }
    }
    sum
}

/// Runs an elevated Windows disk-reclamation system tool asynchronously.
pub fn run_system_space_tool(tool_id: &'static str, tx: Sender<DiskCleanerEvent>) {
    std::thread::Builder::new()
        .name("disk-sys-tool".into())
        .spawn(move || {
            let (success, message) = match tool_id {
                "recycle" => {
                    let (_, bytes) = query_recycle_bin_stats();
                    let ok = empty_recycle_bin_silent();
                    if ok {
                        (
                            true,
                            format!(
                                "Papelera de reciclaje vaciada ({})",
                                format_bytes_human(bytes)
                            ),
                        )
                    } else {
                        (false, "No se pudo vaciar la Papelera de reciclaje".into())
                    }
                }
                "hiber_reduced" => {
                    let ok = Command::new("powercfg.exe")
                        .args(["/h", "/type", "reduced"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    (
                        ok,
                        if ok {
                            "hiberfil.sys reducido al ~50% conservando Inicio Rápido".into()
                        } else {
                            "No se pudo reducir el archivo de hibernación".into()
                        },
                    )
                }
                "hiber_off" => {
                    let ok = Command::new("powercfg.exe")
                        .args(["/h", "off"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    (
                        ok,
                        if ok {
                            "Hibernación desactivada: hiberfil.sys eliminado al 100%".into()
                        } else {
                            "No se pudo desactivar la hibernación".into()
                        },
                    )
                }
                "hiber_on" => {
                    let ok = Command::new("powercfg.exe")
                        .args(["/h", "on"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    (
                        ok,
                        if ok {
                            "Hibernación estándar restaurada".into()
                        } else {
                            "No se pudo reactivar la hibernación".into()
                        },
                    )
                }
                "winsxs" => {
                    let _ = tx.send(DiskCleanerEvent::Progress(
                        "Ejecutando limpieza de componentes antiguos WinSxS (DISM)...".into(),
                    ));
                    let ok = Command::new("dism.exe")
                        .args([
                            "/Online",
                            "/Cleanup-Image",
                            "/StartComponentCleanup",
                            "/NoRestart",
                        ])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    (
                        ok,
                        if ok {
                            "Almacén WinSxS optimizado con éxito (DISM StartComponentCleanup)".into()
                        } else {
                            "DISM reportó que WinSxS ya está limpio o hay actualizaciones pendientes".into()
                        },
                    )
                }
                "compact_os" => {
                    let _ = tx.send(DiskCleanerEvent::Progress(
                        "Consultando estado de compresión transparente CompactOS...".into(),
                    ));
                    let ok = Command::new("compact.exe")
                        .arg("/CompactOS:always")
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    (
                        ok,
                        if ok {
                            "CompactOS activado y aplicado sobre binarios del sistema".into()
                        } else {
                            "CompactOS ya estaba aplicado o no requirió cambios".into()
                        },
                    )
                }
                _ => (false, "Herramienta desconocida".into()),
            };

            let _ = tx.send(DiskCleanerEvent::ToolFinished { success, message });
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_scanner_detects_exact_copies_and_preserves_original() {
        let base = std::env::temp_dir().join(format!(
            "wio_dup_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&base);
        let payload = vec![0x5Au8; 32 * 1024];
        let unique = vec![0xA5u8; 32 * 1024];

        let p1 = base.join("orig.bin");
        let p2 = base.join("copy1.bin");
        let p3 = base.join("other.bin");
        std::fs::write(&p1, &payload).unwrap();
        std::fs::write(&p2, &payload).unwrap();
        std::fs::write(&p3, &unique).unwrap();

        let cancel = AtomicBool::new(false);
        let groups = find_duplicates_sync(&[base.clone()], 1024, &cancel, None);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].items.len(), 2);
        assert_eq!(groups[0].items.iter().filter(|i| i.is_original).count(), 1);
        assert_eq!(groups[0].items.iter().filter(|i| i.selected).count(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }
}
