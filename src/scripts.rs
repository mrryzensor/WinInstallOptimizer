use crate::models::ScriptLanguage;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ExampleScript {
    pub id: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub language: ScriptLanguage,
    pub code: &'static str,
}

pub fn example_scripts() -> Vec<ExampleScript> {
    vec![
        ExampleScript {
            id: "fix-wu",
            category: "Solución de problemas",
            title: "Reparar Windows Update",
            description: "Detiene servicios de actualización, limpia SoftwareDistribution y reinicia servicios.",
            language: ScriptLanguage::PowerShell,
            code: r#"# Reparar caché y servicios de Windows Update (Administrador)
Write-Host "Deteniendo servicios de Windows Update..." -ForegroundColor Cyan
Stop-Service -Name wuauserv, cryptSvc, bits, msiserver -Force -ErrorAction SilentlyContinue

$sd = "$env:SystemRoot\SoftwareDistribution"
if (Test-Path $sd) {
    Write-Host "Limpiando caché en $sd..." -ForegroundColor Yellow
    Remove-Item "$sd\Download\*" -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "Iniciando servicios nuevamente..." -ForegroundColor Cyan
Start-Service -Name cryptSvc, bits, wuauserv, msiserver -ErrorAction SilentlyContinue
Write-Host "Windows Update reparado correctamente." -ForegroundColor Green"#,
        },
        ExampleScript {
            id: "fix-dism-sfc",
            category: "Solución de problemas",
            title: "Reparar Sistema (DISM + SFC)",
            description: "Verifica y repara archivos corruptos de Windows usando DISM y SFC /scannow.",
            language: ScriptLanguage::PowerShell,
            code: r#"# Verificación y reparación de imagen y archivos de Windows
Write-Host "Ejecutando DISM /RestoreHealth..." -ForegroundColor Cyan
DISM.exe /Online /Cleanup-Image /RestoreHealth

Write-Host "Ejecutando SFC /scannow..." -ForegroundColor Cyan
sfc.exe /scannow
Write-Host "Análisis completado." -ForegroundColor Green"#,
        },
        ExampleScript {
            id: "fix-net",
            category: "Solución de problemas",
            title: "Reiniciar Red y DNS",
            description: "Limpia caché DNS, renueva IP y restablece Winsock y TCP/IP.",
            language: ScriptLanguage::Batch,
            code: r#"@echo off
echo Limpiando cache DNS y restableciendo pila de red...
ipconfig /flushdns
netsh winsock reset
netsh int ip reset
echo Listo. Algunos cambios de Winsock aplican tras reiniciar."#,
        },
        ExampleScript {
            id: "opt-temp",
            category: "Optimización",
            title: "Limpiar Temporales y Caché",
            description: "Elimina archivos temporales del usuario, Windows\\Temp y Prefetch antiguo.",
            language: ScriptLanguage::PowerShell,
            code: r#"# Limpieza segura de archivos temporales
$targets = @($env:TEMP, "$env:SystemRoot\Temp")
foreach ($dir in $targets) {
    if (Test-Path $dir) {
        Write-Host "Limpiando $dir..." -ForegroundColor Cyan
        Get-ChildItem -Path $dir -Force -ErrorAction SilentlyContinue |
            Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    }
}
Write-Host "Limpieza de temporales finalizada." -ForegroundColor Green"#,
        },
        ExampleScript {
            id: "opt-power",
            category: "Optimización",
            title: "Plan Máximo Rendimiento",
            description: "Habilita y activa el plan de energía Alto/Máximo Rendimiento en Windows.",
            language: ScriptLanguage::Batch,
            code: r#"@echo off
echo Activando plan de Alto Rendimiento...
powercfg -duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61 >nul 2>&1
powercfg -setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c
echo Plan de energia actualizado."#,
        },
        ExampleScript {
            id: "task-clean",
            category: "Programación de tareas",
            title: "Programar Limpieza Semanal",
            description: "Crea una tarea programada cada domingo a las 03:00 AM para limpiar temporales.",
            language: ScriptLanguage::PowerShell,
            code: r#"# Crear tarea programada semanal de limpieza de temporales
$action = New-ScheduledTaskAction -Execute "powershell.exe" -Argument "-NoProfile -WindowStyle Hidden -Command `"Remove-Item '$env:TEMP\*' -Recurse -Force -ErrorAction SilentlyContinue`""
$trigger = New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At 3am
Register-ScheduledTask -TaskName "WinInstallOptimizer_LimpiezaSemanal" -Action $action -Trigger $trigger -RunLevel Highest -Force
Write-Host "Tarea programada 'WinInstallOptimizer_LimpiezaSemanal' creada." -ForegroundColor Green"#,
        },
        ExampleScript {
            id: "task-list",
            category: "Programación de tareas",
            title: "Listar Tareas Activas",
            description: "Muestra las tareas programadas habilitadas fuera de la carpeta Microsoft.",
            language: ScriptLanguage::PowerShell,
            code: r#"# Listar tareas programadas activas de terceros
Get-ScheduledTask | Where-Object { $_.State -ne 'Disabled' -and $_.TaskPath -notlike '\Microsoft\*' } |
    Select-Object TaskName, State, TaskPath | Format-Table -AutoSize"#,
        },
    ]
}

#[derive(Clone, Debug)]
pub enum ScriptRunEvent {
    Output(String),
    Finished(i32),
    Error(String),
}

/// Executes a PowerShell or Batch script directly with the app's elevated Administrator privileges,
/// streaming stdout/stderr lines in real time.
pub fn run_script_streaming(
    code: String,
    lang: ScriptLanguage,
    cancel_flag: Arc<AtomicBool>,
    on_event: impl Fn(ScriptRunEvent) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("script-runner".into())
        .spawn(move || {
            let clean_code = crate::ai::strip_markdown_code_fences(&code);
            let dir = std::env::temp_dir().join("WinInstallOptimizer_scripts");
            let _ = std::fs::create_dir_all(&dir);
            let script_path = dir.join(format!("run_script.{}", lang.extension()));
            let file_content = match lang {
                ScriptLanguage::PowerShell => format!("\u{FEFF}{clean_code}"),
                ScriptLanguage::Batch => clean_code,
            };
            if let Err(e) = std::fs::write(&script_path, file_content.as_bytes()) {
                on_event(ScriptRunEvent::Error(format!(
                    "No se pudo guardar script temporal: {e}"
                )));
                return;
            }

            let mut cmd = match lang {
                ScriptLanguage::PowerShell => {
                    let mut c = Command::new("powershell.exe");
                    c.args(["-STA", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                        .arg(&script_path);
                    c
                }
                ScriptLanguage::Batch => {
                    let mut c = Command::new("cmd.exe");
                    c.arg("/C").arg(&script_path);
                    c
                }
            };

            let mut child = match cmd
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    on_event(ScriptRunEvent::Error(format!(
                        "Error al iniciar intérprete: {e}"
                    )));
                    return;
                }
            };

            let (line_tx, line_rx) = std::sync::mpsc::channel::<String>();

            if let Some(stdout) = child.stdout.take() {
                let tx = line_tx.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stdout);
                    let mut buf = Vec::new();
                    while let Ok(n) = reader.read_until(b'\n', &mut buf) {
                        if n == 0 {
                            break;
                        }
                        let text = String::from_utf8_lossy(&buf)
                            .trim_end_matches(&['\r', '\n'][..])
                            .to_string();
                        let _ = tx.send(text);
                        buf.clear();
                    }
                });
            }

            if let Some(stderr) = child.stderr.take() {
                let tx = line_tx.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stderr);
                    let mut buf = Vec::new();
                    while let Ok(n) = reader.read_until(b'\n', &mut buf) {
                        if n == 0 {
                            break;
                        }
                        let text = String::from_utf8_lossy(&buf)
                            .trim_end_matches(&['\r', '\n'][..])
                            .to_string();
                        if !text.trim().is_empty() {
                            let _ = tx.send(format!("[ERR] {text}"));
                        }
                        buf.clear();
                    }
                });
            }
            drop(line_tx);

            loop {
                if cancel_flag.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    on_event(ScriptRunEvent::Output(
                        "[Ejecución cancelada por el usuario]".into(),
                    ));
                    on_event(ScriptRunEvent::Finished(-1));
                    return;
                }
                match line_rx.recv_timeout(std::time::Duration::from_millis(120)) {
                    Ok(line) => on_event(ScriptRunEvent::Output(line)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }

            let code = child
                .wait()
                .ok()
                .and_then(|s| s.code())
                .unwrap_or(0);
            on_event(ScriptRunEvent::Finished(code));
        })
        .ok();
}
