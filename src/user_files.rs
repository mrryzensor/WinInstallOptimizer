use crate::models::{
    UserFilesHistoryEntry, UserFolderInfo, WindowsUserProfile, format_bytes_human,
};
use chrono::Local;
use std::collections::HashSet;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{PCWSTR, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Clone, Debug)]
pub enum UserFilesEvent {
    Progress(String),
    Log(String),
    FoldersScanned {
        users: Vec<WindowsUserProfile>,
        folders: Vec<UserFolderInfo>,
    },
    ActionFinished {
        history_entries: Vec<UserFilesHistoryEntry>,
        summary: String,
    },
    Error(String),
}

struct KnownShellDef {
    reg_value: &'static str,
    default_sub: &'static str,
    label: &'static str,
}

const KNOWN_SHELL_FOLDERS: &[KnownShellDef] = &[
    KnownShellDef {
        reg_value: "Desktop",
        default_sub: "Desktop",
        label: "Escritorio (Desktop)",
    },
    KnownShellDef {
        reg_value: "Personal",
        default_sub: "Documents",
        label: "Documentos (Documents)",
    },
    KnownShellDef {
        reg_value: "{374DE290-123F-4565-9164-39C4925E467B}",
        default_sub: "Downloads",
        label: "Descargas (Downloads)",
    },
    KnownShellDef {
        reg_value: "My Pictures",
        default_sub: "Pictures",
        label: "Imágenes (Pictures)",
    },
    KnownShellDef {
        reg_value: "My Video",
        default_sub: "Videos",
        label: "Videos",
    },
    KnownShellDef {
        reg_value: "My Music",
        default_sub: "Music",
        label: "Música (Music)",
    },
    KnownShellDef {
        reg_value: "{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}",
        default_sub: "Saved Games",
        label: "Juegos Guardados (Saved Games)",
    },
    KnownShellDef {
        reg_value: "Favorites",
        default_sub: "Favorites",
        label: "Favoritos (Favorites)",
    },
    KnownShellDef {
        reg_value: "{56784854-C6CB-462B-8169-88E350ACB882}",
        default_sub: "Contacts",
        label: "Contactos (Contacts)",
    },
    KnownShellDef {
        reg_value: "{BFB9D5E0-C6A9-404C-B2B2-AE6DB6AF4968}",
        default_sub: "Links",
        label: "Vínculos (Links)",
    },
    KnownShellDef {
        reg_value: "{7D1D3A04-DEBB-4115-95CF-2F29DA2920DA}",
        default_sub: "Searches",
        label: "Búsquedas (Searches)",
    },
];

fn current_user_profile_dir() -> PathBuf {
    std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("C:\\Users\\Default"))
}

fn expand_env_percent(raw: &str, user_profile: &Path) -> PathBuf {
    let up = user_profile.to_string_lossy();
    let expanded = raw
        .replace("%USERPROFILE%", &up)
        .replace("%userprofile%", &up);
    PathBuf::from(expanded)
}

/// Enumerates all real Windows user profile folders under `%SystemDrive%\Users` (plus current user fallback).
pub fn discover_windows_users() -> Vec<WindowsUserProfile> {
    let cur_profile = current_user_profile_dir();
    let cur_low = cur_profile.to_string_lossy().to_lowercase();
    let users_root = cur_profile
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("C:\\Users"));

    let skip_names = [
        "all users",
        "default",
        "default user",
        "desktop.ini",
        "public",
        "mssql",
        "postgres",
        "defaultapppool",
        "classic .net apppool",
    ];

    let mut users = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(entries) = std::fs::read_dir(&users_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let low = name.to_lowercase();
            if skip_names.iter().any(|&s| s == low) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_dir() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                continue;
            }
            let is_current = path.to_string_lossy().to_lowercase() == cur_low;
            seen.insert(low);
            users.push(WindowsUserProfile {
                username: name,
                profile_path: path,
                is_current_user: is_current,
                selected: is_current,
            });
        }
    }

    // Ensure current user is always present even in unusual folder layouts
    if !users.iter().any(|u| u.is_current_user) {
        let name = cur_profile
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Usuario")
            .to_string();
        if !seen.contains(&name.to_lowercase()) {
            users.insert(
                0,
                WindowsUserProfile {
                    username: name,
                    profile_path: cur_profile,
                    is_current_user: true,
                    selected: true,
                },
            );
        }
    }

    users.sort_by(|a, b| {
        b.is_current_user
            .cmp(&a.is_current_user)
            .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
    });
    users
}

fn read_shell_folder_reg(reg_value: &str) -> Option<String> {
    let wide_name: Vec<u16> = reg_value.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut buf = [0u16; 512];
        let mut size = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && size >= 2 {
            let len = (size as usize / 2).saturating_sub(1);
            let s = String::from_utf16_lossy(&buf[..len])
                .trim_end_matches('\0')
                .trim()
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn write_shell_folder_reg(reg_value: &str, new_path: &Path) -> Result<(), String> {
    let wide_name: Vec<u16> = reg_value.encode_utf16().chain(std::iter::once(0)).collect();
    let val_str = new_path.to_string_lossy().to_string();
    let wide_val: Vec<u16> = val_str.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide_val.len() * 2;
    let bytes = unsafe { std::slice::from_raw_parts(wide_val.as_ptr() as *const u8, byte_len) };

    for subkey in [
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders"),
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders"),
    ] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_WRITE, &mut hkey).is_ok() {
                let reg_type = if subkey
                    == w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders")
                {
                    REG_EXPAND_SZ
                } else {
                    REG_SZ
                };
                let _ = RegSetValueExW(
                    hkey,
                    PCWSTR(wide_name.as_ptr()),
                    Some(0),
                    reg_type,
                    Some(bytes),
                );
                let _ = RegCloseKey(hkey);
            }
        }
    }

    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

fn detect_junction(path: &Path) -> (bool, Option<PathBuf>) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (false, None);
    };
    let is_rp =
        meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
    if is_rp {
        let target = std::fs::read_link(path).ok();
        return (true, target);
    }
    (false, None)
}

/// Scans ALL Windows user profiles and every user's known shell folders + custom top-level folders.
pub fn start_scan_all_users_and_folders(tx: Sender<UserFilesEvent>) {
    std::thread::Builder::new()
        .name("user-folders-scan".into())
        .spawn(move || {
            let users = discover_windows_users();
            let mut all_folders: Vec<UserFolderInfo> = Vec::new();

            let skip_system = [
                "appdata",
                "application data",
                "cookies",
                "local settings",
                "my documents",
                "nethood",
                "printhood",
                "recent",
                "sendto",
                "start menu",
                "templates",
                "intelgraphicsprofiles",
                "ansel",
            ];

            for user in &users {
                let mut seen_names: HashSet<String> = HashSet::new();
                let profile = &user.profile_path;
                let mut user_folders: Vec<UserFolderInfo> = Vec::new();

                // 1. Standard Windows Shell Folders
                for def in KNOWN_SHELL_FOLDERS {
                    let orig = profile.join(def.default_sub);
                    let current = if user.is_current_user {
                        read_shell_folder_reg(def.reg_value)
                            .map(|raw| expand_env_percent(&raw, profile))
                            .unwrap_or_else(|| orig.clone())
                    } else {
                        orig.clone()
                    };

                    if !current.exists() && !orig.exists() {
                        continue;
                    }
                    seen_names.insert(def.default_sub.to_lowercase());
                    let (is_junction, junction_target) = detect_junction(&orig);
                    let effective_path = if user.is_current_user {
                        current
                    } else {
                        junction_target.clone().unwrap_or(current)
                    };

                    let _ = tx.send(UserFilesEvent::Progress(format!(
                        "Escaneando {} · {}...",
                        user.username, def.label
                    )));
                    let scan_path = if effective_path.exists() {
                        &effective_path
                    } else {
                        &orig
                    };
                    let (file_count, size_bytes) = measure_folder_stats(scan_path, 0, 5);

                    user_folders.push(UserFolderInfo {
                        username: user.username.clone(),
                        is_current_user: user.is_current_user,
                        name: def.default_sub.to_string(),
                        label: def.label.to_string(),
                        current_path: effective_path,
                        original_path: orig,
                        is_known_shell: true,
                        reg_value: if user.is_current_user {
                            Some(def.reg_value.to_string())
                        } else {
                            None
                        },
                        is_junction,
                        junction_target,
                        size_bytes,
                        file_count,
                        selected: matches!(
                            def.default_sub,
                            "Desktop" | "Documents" | "Downloads" | "Pictures" | "Videos" | "Music"
                        ),
                    });
                }

                // 2. Additional custom folders in each user's profile
                if let Ok(entries) = std::fs::read_dir(profile) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let low = name.to_lowercase();
                        if name.starts_with('.')
                            || seen_names.contains(&low)
                            || skip_system.iter().any(|&s| s == low)
                        {
                            continue;
                        }
                        let path = entry.path();
                        let Ok(meta) = std::fs::symlink_metadata(&path) else {
                            continue;
                        };
                        if !meta.is_dir() {
                            continue;
                        }
                        let (is_junction, junction_target) = detect_junction(&path);
                        let current = junction_target.clone().unwrap_or_else(|| path.clone());
                        let _ = tx.send(UserFilesEvent::Progress(format!(
                            "Escaneando {} · {}...",
                            user.username, name
                        )));
                        let (file_count, size_bytes) = measure_folder_stats(&current, 0, 5);

                        user_folders.push(UserFolderInfo {
                            username: user.username.clone(),
                            is_current_user: user.is_current_user,
                            name: name.clone(),
                            label: name,
                            current_path: current,
                            original_path: path,
                            is_known_shell: false,
                            reg_value: None,
                            is_junction,
                            junction_target,
                            size_bytes,
                            file_count,
                            selected: false,
                        });
                    }
                }

                user_folders.sort_by(|a, b| {
                    b.is_known_shell
                        .cmp(&a.is_known_shell)
                        .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                });
                all_folders.extend(user_folders);
            }

            let _ = tx.send(UserFilesEvent::FoldersScanned {
                users,
                folders: all_folders,
            });
        })
        .ok();
}

fn measure_folder_stats(dir: &Path, depth: usize, max_depth: usize) -> (usize, u64) {
    if depth > max_depth || !dir.is_dir() {
        return (0, 0);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            continue;
        }
        if meta.is_file() {
            files += 1;
            bytes += meta.len();
        } else if meta.is_dir() {
            let (f, b) = measure_folder_stats(&entry.path(), depth + 1, max_depth);
            files += f;
            bytes += b;
        }
    }
    (files, bytes)
}

/// Copies (backs up) all selected folders from selected users into `<dest_root>\RespaldoUsuarios_...\<username>\<folder_name>`.
pub fn start_backup_user_folders(
    folders: Vec<UserFolderInfo>,
    dest_root: PathBuf,
    tx: Sender<UserFilesEvent>,
) {
    std::thread::Builder::new()
        .name("user-files-backup".into())
        .spawn(move || {
            let now = Local::now();
            let session_dir =
                dest_root.join(format!("RespaldoUsuarios_{}", now.format("%Y%m%d_%H%M")));
            if let Err(e) = std::fs::create_dir_all(&session_dir) {
                let _ = tx.send(UserFilesEvent::Error(format!(
                    "No se pudo crear la carpeta destino: {e}"
                )));
                return;
            }

            let mut history_entries = Vec::new();
            let mut ok_count = 0usize;
            let selected: Vec<_> = folders.into_iter().filter(|f| f.selected).collect();
            let total = selected.len();

            for (idx, folder) in selected.into_iter().enumerate() {
                let src = &folder.current_path;
                let dst = session_dir.join(&folder.username).join(&folder.name);
                let _ = tx.send(UserFilesEvent::Progress(format!(
                    "Respaldando ({}/{total}): {} · {}...",
                    idx + 1,
                    folder.username,
                    folder.label
                )));
                let _ = tx.send(UserFilesEvent::Log(format!(
                    "[COPIA] {} -> {}",
                    src.display(),
                    dst.display()
                )));

                let code = run_robocopy(src, &dst, false);
                let success = code < 8;
                if success {
                    ok_count += 1;
                }
                let summary = if success {
                    format!("Respaldo OK ({})", format_bytes_human(folder.size_bytes))
                } else {
                    format!("Error en copia (robocopy código {code})")
                };
                history_entries.push(UserFilesHistoryEntry {
                    timestamp: now.format("%Y-%m-%d %H:%M").to_string(),
                    action: "Respaldo".into(),
                    folder_name: format!("{} / {}", folder.username, folder.label),
                    source_path: src.display().to_string(),
                    target_path: dst.display().to_string(),
                    success,
                    summary,
                });
            }

            let _ = tx.send(UserFilesEvent::ActionFinished {
                history_entries,
                summary: format!(
                    "Respaldo finalizado: {ok_count}/{total} carpetas copiadas en {}",
                    session_dir.display()
                ),
            });
        })
        .ok();
}

/// Moves selected folders from selected users to `<dest_root>\<username>\<folder_name>`
/// and links them back via Windows Known Shell Folders registry (for current user) and NTFS Directory Junction (`mklink /J`).
pub fn start_move_and_link_user_folders(
    folders: Vec<UserFolderInfo>,
    dest_root: PathBuf,
    create_junction: bool,
    tx: Sender<UserFilesEvent>,
) {
    std::thread::Builder::new()
        .name("user-files-move".into())
        .spawn(move || {
            if let Err(e) = std::fs::create_dir_all(&dest_root) {
                let _ = tx.send(UserFilesEvent::Error(format!(
                    "No se pudo acceder a la carpeta destino: {e}"
                )));
                return;
            }

            let now = Local::now();
            let mut history_entries = Vec::new();
            let mut ok_count = 0usize;
            let selected: Vec<_> = folders.into_iter().filter(|f| f.selected).collect();
            let total = selected.len();

            for (idx, folder) in selected.into_iter().enumerate() {
                let src = folder.current_path.clone();
                let orig = folder.original_path.clone();
                let dst = dest_root.join(&folder.username).join(&folder.name);

                if src
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&dst.to_string_lossy())
                {
                    let _ = tx.send(UserFilesEvent::Log(format!(
                        "[OMITIDA] {} / {} ya está en {}",
                        folder.username,
                        folder.label,
                        dst.display()
                    )));
                    continue;
                }

                let _ = tx.send(UserFilesEvent::Progress(format!(
                    "Moviendo y vinculando ({}/{total}): {} · {}...",
                    idx + 1,
                    folder.username,
                    folder.label
                )));
                let _ = tx.send(UserFilesEvent::Log(format!(
                    "[MOVER] {} -> {}",
                    src.display(),
                    dst.display()
                )));

                let _ = std::fs::create_dir_all(&dst);
                let code = run_robocopy(&src, &dst, true);
                if code >= 8 {
                    let msg = format!("Error al mover (robocopy código {code})");
                    let _ = tx.send(UserFilesEvent::Log(format!(
                        "[ERR] {} / {}: {msg}",
                        folder.username, folder.label
                    )));
                    history_entries.push(UserFilesHistoryEntry {
                        timestamp: now.format("%Y-%m-%d %H:%M").to_string(),
                        action: "Mover + Vincular".into(),
                        folder_name: format!("{} / {}", folder.username, folder.label),
                        source_path: src.display().to_string(),
                        target_path: dst.display().to_string(),
                        success: false,
                        summary: msg,
                    });
                    continue;
                }

                let mut linked_modes = Vec::new();
                if folder.is_current_user
                    && let Some(ref reg_val) = folder.reg_value
                    && write_shell_folder_reg(reg_val, &dst).is_ok()
                {
                    linked_modes.push("Registro Shell");
                }

                // Always create NTFS junction for other users or custom folders, and when toggled for current user
                let need_junction =
                    create_junction || !folder.is_known_shell || !folder.is_current_user;
                if need_junction {
                    if orig.exists() || detect_junction(&orig).0 {
                        let _ = Command::new("cmd.exe")
                            .args(["/C", "rmdir"])
                            .arg(&orig)
                            .creation_flags(CREATE_NO_WINDOW)
                            .status();
                    }
                    if !orig.exists() {
                        let mk_ok = Command::new("cmd.exe")
                            .args(["/C", "mklink", "/J"])
                            .arg(&orig)
                            .arg(&dst)
                            .creation_flags(CREATE_NO_WINDOW)
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false);
                        if mk_ok {
                            linked_modes.push("Junction NTFS");
                        } else {
                            let _ = tx.send(UserFilesEvent::Log(format!(
                                "[AVISO] No se pudo crear Junction en {} (posible archivo en uso).",
                                orig.display()
                            )));
                        }
                    } else {
                        let _ = tx.send(UserFilesEvent::Log(format!(
                            "[AVISO] {} aún contiene archivos en uso.",
                            orig.display()
                        )));
                    }
                }

                ok_count += 1;
                let link_desc = if linked_modes.is_empty() {
                    "Movida".to_string()
                } else {
                    format!("Vinculada ({})", linked_modes.join(" + "))
                };
                history_entries.push(UserFilesHistoryEntry {
                    timestamp: now.format("%Y-%m-%d %H:%M").to_string(),
                    action: "Mover + Vincular".into(),
                    folder_name: format!("{} / {}", folder.username, folder.label),
                    source_path: src.display().to_string(),
                    target_path: dst.display().to_string(),
                    success: true,
                    summary: format!("{link_desc} · {}", format_bytes_human(folder.size_bytes)),
                });
            }

            let _ = tx.send(UserFilesEvent::ActionFinished {
                history_entries,
                summary: format!(
                    "Migración completada: {ok_count}/{total} carpetas movidas y vinculadas en {}",
                    dest_root.display()
                ),
            });
        })
        .ok();
}

/// Restores a moved/linked user folder back to its original `%USERPROFILE%\<name>` location.
pub fn start_restore_user_folder(folder: UserFolderInfo, tx: Sender<UserFilesEvent>) {
    std::thread::Builder::new()
        .name("user-files-restore".into())
        .spawn(move || {
            let now = Local::now();
            let orig = folder.original_path.clone();
            let src = folder
                .junction_target
                .clone()
                .unwrap_or(folder.current_path.clone());

            let _ = tx.send(UserFilesEvent::Progress(format!(
                "Restaurando {} / {}...",
                folder.username, folder.label
            )));

            if detect_junction(&orig).0 {
                let _ = Command::new("cmd.exe")
                    .args(["/C", "rmdir"])
                    .arg(&orig)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            }
            let _ = std::fs::create_dir_all(&orig);

            let code = if !src
                .to_string_lossy()
                .eq_ignore_ascii_case(&orig.to_string_lossy())
                && src.is_dir()
            {
                run_robocopy(&src, &orig, true)
            } else {
                0
            };

            let success = code < 8;
            if success
                && folder.is_current_user
                && let Some(ref reg_val) = folder.reg_value
            {
                let _ = write_shell_folder_reg(reg_val, &orig);
            }

            let entry = UserFilesHistoryEntry {
                timestamp: now.format("%Y-%m-%d %H:%M").to_string(),
                action: "Restaurar".into(),
                folder_name: format!("{} / {}", folder.username, folder.label),
                source_path: src.display().to_string(),
                target_path: orig.display().to_string(),
                success,
                summary: if success {
                    "Carpeta restaurada a su perfil original".into()
                } else {
                    format!("Error al restaurar (código {code})")
                },
            };

            let _ = tx.send(UserFilesEvent::ActionFinished {
                history_entries: vec![entry],
                summary: if success {
                    format!(
                        "{} / {} restaurada a {}",
                        folder.username,
                        folder.label,
                        orig.display()
                    )
                } else {
                    format!("No se pudo restaurar {} / {}", folder.username, folder.label)
                },
            });
        })
        .ok();
}

fn run_robocopy(src: &Path, dst: &Path, move_files: bool) -> i32 {
    let mut cmd = Command::new("robocopy.exe");
    cmd.arg(src).arg(dst);
    if move_files {
        cmd.args(["/E", "/MOVE"]);
    } else {
        cmd.arg("/E");
    }
    cmd.args([
        "/COPY:DAT",
        "/R:1",
        "/W:1",
        "/MT:8",
        "/NFL",
        "/NDL",
        "/NP",
        "/NJH",
        "/NJS",
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW)
        .status()
        .ok()
        .and_then(|s| s.code())
        .unwrap_or(16)
}
