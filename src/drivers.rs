use crate::models::{DriverBackupRecord, DriverItemInfo};
use chrono::Local;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub enum DriverEvent {
    Progress(String),
    Log(String),
    InstalledLoaded(Vec<DriverItemInfo>),
    BackupDone(DriverBackupRecord),
    RestoreDone {
        summary: String,
    },
    Error(String),
}

pub fn default_driver_backup_root() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile)
            .join("Documents")
            .join("WinInstallOptimizer_DriversBackup")
    } else {
        PathBuf::from("C:\\WinInstallOptimizer_DriversBackup")
    }
}

/// Starts a background scan of all installed third-party drivers via `pnputil.exe /enum-drivers`.
pub fn start_list_installed_drivers(tx: Sender<DriverEvent>) {
    std::thread::Builder::new()
        .name("drivers-enum".into())
        .spawn(move || {
            let _ = tx.send(DriverEvent::Progress(
                "Escaneando controladores instalados de terceros...".into(),
            ));
            let output = Command::new("pnputil.exe")
                .args(["/enum-drivers"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            match output {
                Ok(out) => {
                    let text = String::from_utf8_lossy(&out.stdout);
                    let list = parse_pnputil_enum_drivers(&text);
                    let _ = tx.send(DriverEvent::InstalledLoaded(list));
                }
                Err(e) => {
                    let _ = tx.send(DriverEvent::Error(format!(
                        "No se pudo ejecutar pnputil.exe: {e}"
                    )));
                }
            }
        })
        .ok();
}

/// Parses `pnputil /enum-drivers` output supporting both English and Spanish Windows locales.
pub fn parse_pnputil_enum_drivers(raw: &str) -> Vec<DriverItemInfo> {
    let mut drivers = Vec::new();
    let mut cur = DriverItemInfo::default();

    let flush = |cur: &mut DriverItemInfo, out: &mut Vec<DriverItemInfo>| {
        if !cur.published_name.is_empty() || !cur.original_name.is_empty() {
            if cur.original_name.is_empty() {
                cur.original_name = cur.published_name.clone();
            }
            if cur.class_name.is_empty() {
                cur.class_name = "Dispositivo".into();
            }
            out.push(std::mem::take(cur));
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut cur, &mut drivers);
            continue;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim().to_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }

        if key.contains("published name") || key.contains("nombre publicado") {
            if !cur.published_name.is_empty() {
                flush(&mut cur, &mut drivers);
            }
            cur.published_name = val.to_string();
        } else if key.contains("original name") || key.contains("nombre original") {
            cur.original_name = val.to_string();
        } else if key.contains("provider name")
            || key.contains("nombre del proveedor")
            || key.contains("proveedor")
        {
            cur.provider = val.to_string();
        } else if key.contains("class name") || key.contains("nombre de clase") {
            cur.class_name = val.to_string();
        } else if key.contains("driver version")
            || key.contains("versión del controlador")
            || key.contains("version del controlador")
        {
            // Often formatted as "12/01/2025 32.0.15.6614"
            if let Some((date_part, ver_part)) = val.split_once(' ') {
                cur.date = date_part.trim().to_string();
                cur.version = ver_part.trim().to_string();
            } else {
                cur.version = val.to_string();
            }
        }
    }
    flush(&mut cur, &mut drivers);

    drivers.sort_by(|a, b| {
        a.class_name
            .to_lowercase()
            .cmp(&b.class_name.to_lowercase())
            .then_with(|| {
                a.original_name
                    .to_lowercase()
                    .cmp(&b.original_name.to_lowercase())
            })
    });
    drivers
}

/// Exports all installed third-party drivers into a timestamped subfolder inside `base_dir`
/// using `pnputil.exe /export-driver * "<target>"`, saving a JSON manifest for history.
pub fn start_backup_drivers(
    base_dir: PathBuf,
    installed_snapshot: Vec<DriverItemInfo>,
    tx: Sender<DriverEvent>,
) {
    std::thread::Builder::new()
        .name("drivers-backup".into())
        .spawn(move || {
            let now = Local::now();
            let folder_name = format!("DriversBackup_{}", now.format("%Y%m%d_%H%M%S"));
            let target_dir = base_dir.join(&folder_name);

            if let Err(e) = std::fs::create_dir_all(&target_dir) {
                let _ = tx.send(DriverEvent::Error(format!(
                    "No se pudo crear la carpeta de respaldo: {e}"
                )));
                return;
            }

            let _ = tx.send(DriverEvent::Progress(format!(
                "Exportando controladores a {}...",
                target_dir.display()
            )));
            let _ = tx.send(DriverEvent::Log(format!(
                "[RESPALDO] Destino: {}",
                target_dir.display()
            )));

            // If we didn't have a snapshot yet, grab one quickly
            let drivers_list = if installed_snapshot.is_empty() {
                Command::new("pnputil.exe")
                    .args(["/enum-drivers"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map(|o| parse_pnputil_enum_drivers(&String::from_utf8_lossy(&o.stdout)))
                    .unwrap_or_default()
            } else {
                installed_snapshot
            };

            let mut child = match Command::new("pnputil.exe")
                .args(["/export-driver", "*"])
                .arg(&target_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(DriverEvent::Error(format!(
                        "Error al iniciar pnputil.exe: {e}"
                    )));
                    return;
                }
            };

            let mut exported_count = 0usize;
            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout);
                let mut buf = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut buf) {
                    if n == 0 {
                        break;
                    }
                    let line = String::from_utf8_lossy(&buf).trim().to_string();
                    buf.clear();
                    if line.is_empty() {
                        continue;
                    }
                    let low = line.to_lowercase();
                    if low.contains("exported successfully")
                        || low.contains("exportado correctamente")
                    {
                        exported_count += 1;
                    }
                    if low.contains("exporting")
                        || low.contains("exportando")
                        || low.contains("exported")
                        || low.contains("exportado")
                        || low.contains("total")
                    {
                        let _ = tx.send(DriverEvent::Progress(line.clone()));
                        let _ = tx.send(DriverEvent::Log(line));
                    }
                }
            }

            let status = child.wait();
            let inf_count = count_inf_files(&target_dir);
            let total_size_bytes = dir_size_bytes(&target_dir);
            let final_count = if exported_count > 0 {
                exported_count
            } else if inf_count > 0 {
                inf_count
            } else {
                drivers_list.len()
            };

            if final_count == 0 && !status.map(|s| s.success()).unwrap_or(false) {
                let _ = tx.send(DriverEvent::Error(
                    "No se exportaron controladores. Verifica permisos de administrador y espacio en disco."
                        .into(),
                ));
                return;
            }

            let record = DriverBackupRecord {
                id: format!(
                    "drv-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                ),
                timestamp: now.format("%Y-%m-%d %H:%M").to_string(),
                backup_dir: target_dir.clone(),
                driver_count: final_count,
                total_size_bytes,
                label: folder_name,
                drivers: drivers_list,
            };

            // Save manifest inside the backup folder so it can be re-imported on a fresh Windows install
            let manifest_path = target_dir.join("drivers_manifest.json");
            if let Ok(json) = serde_json::to_string_pretty(&record) {
                let _ = std::fs::write(manifest_path, json);
            }

            let _ = tx.send(DriverEvent::BackupDone(record));
        })
        .ok();
}

/// Automatically reinstalls all `.inf` drivers found recursively under `backup_dir`
/// using `pnputil.exe /add-driver "<dir>\*.inf" /subdirs /install`.
pub fn start_restore_drivers(backup_dir: PathBuf, tx: Sender<DriverEvent>) {
    std::thread::Builder::new()
        .name("drivers-restore".into())
        .spawn(move || {
            if !backup_dir.is_dir() {
                let _ = tx.send(DriverEvent::Error(format!(
                    "La carpeta de respaldo no existe: {}",
                    backup_dir.display()
                )));
                return;
            }

            let inf_total = count_inf_files(&backup_dir);
            if inf_total == 0 {
                let _ = tx.send(DriverEvent::Error(
                    "No se encontraron archivos .inf en la carpeta seleccionada.".into(),
                ));
                return;
            }

            let pattern = format!("{}\\*.inf", backup_dir.display().to_string().trim_end_matches('\\'));
            let _ = tx.send(DriverEvent::Progress(format!(
                "Reinstalando {inf_total} paquetes .inf desde {}...",
                backup_dir.display()
            )));
            let _ = tx.send(DriverEvent::Log(format!(
                "[REINSTALAR] Ejecutando pnputil /add-driver \"{pattern}\" /subdirs /install"
            )));

            let mut child = match Command::new("pnputil.exe")
                .args(["/add-driver", &pattern, "/subdirs", "/install"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(DriverEvent::Error(format!(
                        "Error al iniciar pnputil.exe: {e}"
                    )));
                    return;
                }
            };

            let mut installed = 0usize;
            let mut skipped = 0usize;
            let mut failed = 0usize;

            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout);
                let mut buf = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut buf) {
                    if n == 0 {
                        break;
                    }
                    let line = String::from_utf8_lossy(&buf).trim().to_string();
                    buf.clear();
                    if line.is_empty() {
                        continue;
                    }
                    let low = line.to_lowercase();
                    if low.contains("already exists") || low.contains("ya existe") {
                        skipped += 1;
                    } else if low.contains("added successfully")
                        || low.contains("installed")
                        || low.contains("instalado")
                        || low.contains("agregado correctamente")
                    {
                        installed += 1;
                    } else if low.contains("failed") || low.contains("error") {
                        failed += 1;
                    }
                    let _ = tx.send(DriverEvent::Progress(line.clone()));
                    let _ = tx.send(DriverEvent::Log(line));
                }
            }

            let _ = child.wait();
            let summary = format!(
                "Reinstalación finalizada ({inf_total} paquetes): {installed} instalados/agregados, {skipped} ya presentes, {failed} con aviso"
            );
            let _ = tx.send(DriverEvent::RestoreDone { summary });
        })
        .ok();
}

/// Imports an existing backup folder (e.g. from a USB drive or secondary disk) into history.
pub fn inspect_existing_backup_dir(dir: &Path) -> Result<DriverBackupRecord, String> {
    if !dir.is_dir() {
        return Err("La ruta seleccionada no es una carpeta válida.".into());
    }
    let manifest_path = dir.join("drivers_manifest.json");
    if manifest_path.is_file()
        && let Ok(text) = std::fs::read_to_string(&manifest_path)
        && let Ok(mut rec) = serde_json::from_str::<DriverBackupRecord>(&text)
    {
        rec.backup_dir = dir.to_path_buf();
        if rec.total_size_bytes == 0 {
            rec.total_size_bytes = dir_size_bytes(dir);
        }
        return Ok(rec);
    }

    let inf_count = count_inf_files(dir);
    if inf_count == 0 {
        return Err("Esta carpeta no contiene archivos .inf de controladores.".into());
    }
    let size = dir_size_bytes(dir);
    let label = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Respaldo importado")
        .to_string();

    Ok(DriverBackupRecord {
        id: format!(
            "drv-imp-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        ),
        timestamp: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        backup_dir: dir.to_path_buf(),
        driver_count: inf_count,
        total_size_bytes: size,
        label,
        drivers: Vec::new(),
    })
}

fn count_inf_files(dir: &Path) -> usize {
    let mut count = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let p = entry.path();
            if meta.is_dir() {
                stack.push(p);
            } else if meta.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("inf"))
            {
                count += 1;
            }
        }
    }
    count
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut sum = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                sum += meta.len();
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pnputil_output_english_and_spanish() {
        let sample = r#"
Microsoft PnP Utility

Published Name:     oem12.inf
Original Name:      nv_dispi.inf
Provider Name:      NVIDIA
Class Name:         Display
Driver Version:     11/10/2026 32.0.15.7200

Nombre publicado:   oem44.inf
Nombre original:    rt640x64.inf
Nombre del proveedor: Realtek
Nombre de clase:    Net
Versión del controlador: 05/01/2026 10.72.524.2026
"#;
        let parsed = parse_pnputil_enum_drivers(sample);
        assert_eq!(parsed.len(), 2);
        assert!(parsed.iter().any(|d| d.published_name == "oem12.inf" && d.provider == "NVIDIA"));
        assert!(parsed.iter().any(|d| d.published_name == "oem44.inf" && d.provider == "Realtek"));
    }
}
