# WinInstallOptimizer

Aplicación desktop para Windows desarrollada en **Rust + GPUI** enfocada en:

1. **Instalación desatendida de aplicaciones**
   - Escaneo progresivo por carpetas (`.exe`, `.msi`, `.msix`, `.appx`, `.bat`, `.cmd`, `.ps1`) con extracción nativa de iconos.
   - Detección automática de instaladores (MSI, Inno Setup, NSIS, InstallShield, WiX Burn, Squirrel, VC++/.NET) y comodines silenciosos editables.
   - Ordenamiento de cola, ejecución simultánea de instaladores no-MSI con serialización automática para MSI, y detección de apertura de navegador al finalizar.

2. **Monitor de métricas en tiempo real y optimizador de RAM**
   - Gráficas nativas en GPU de **CPU, GPU, RAM y Disco** en tiempo real (barra HUD siempre visible + vista detallada).
   - Limpieza de RAM en un clic (`EmptyWorkingSet` + `NtSetSystemInformation`).

3. **Optimizador guiado de sistema con reversión completa**
   - Cuestionario interactivo para ajustar servicios, tareas programadas e inicio de Windows según el uso real del equipo.
   - Respaldo automático del estado original antes de aplicar cambios y restauración en cualquier momento.

4. **Widget HUD flotante configurable**
   - Ventana flotante arrastrable y redimensionable sin marco, con modo compacto, métricas configurables y acceso rápido a optimización de RAM y modo avanzado.

## Compilación local (Windows)

Requiere Rust estable (`x86_64-pc-windows-msvc`) y Windows 10/11 SDK (`fxc.exe` en `PATH` para `release`):

```powershell
$fxcDir = (Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\fxc.exe" | Sort-Object FullName -Descending | Select-Object -First 1).DirectoryName
$env:PATH = "$fxcDir;$env:PATH"
cargo test
cargo build --release
```
