use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use smallvec::smallvec;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, SelectObject,
};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    PIPE_ACCESS_INBOUND, WriteFile,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
    IFileOpenDialog, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, SIGDN_FILESYSPATH,
    ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CallWindowProcW, DefWindowProcW, DestroyIcon, EnumWindows, GWL_EXSTYLE,
    GWLP_WNDPROC, GetIconInfo, GetWindowLongPtrW, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, ICONINFO,
    IMAGE_ICON, IsWindowVisible, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MB_ICONERROR, MB_OK,
    MessageBoxW, SW_RESTORE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    ShowWindow, WM_NCCALCSIZE, WM_SETICON, WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

const SINGLE_INSTANCE_MUTEX: PCWSTR = w!("Local\\WinInstallOptimizer_SingleInstance_v1");
const FOCUS_PIPE_NAME: PCWSTR = w!("\\\\.\\pipe\\WinInstallOptimizer_FocusPipe_v1");

pub fn to_wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn str_to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Checks if the current process has elevated Administrator privileges.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Ensures the application runs with Administrator privileges.
/// Returns `true` if already elevated and ready to proceed; `false` if relaunched or cancelled.
pub fn ensure_elevated_or_relaunch() -> bool {
    if is_elevated() {
        return true;
    }

    let Ok(exe_path) = std::env::current_exe() else {
        return false;
    };
    let args: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a
            }
        })
        .collect();
    let args_joined = args.join(" ");

    let exe_w = to_wide(exe_path.as_os_str());
    let args_w = str_to_wide(&args_joined);

    unsafe {
        let res: HINSTANCE = ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe_w.as_ptr()),
            if args_joined.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args_w.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            MessageBoxW(
                None,
                w!("Esta aplicación requiere permisos de Administrador para instalar aplicaciones de forma desatendida y optimizar la memoria y servicios de Windows."),
                w!("Permisos elevados requeridos - WinInstallOptimizer"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    false
}

pub struct SingleInstanceGuard {
    _mutex: HANDLE,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self._mutex);
        }
    }
}

/// Acquires the single-instance mutex. If another instance is already running,
/// notifies it to bring its window to the front and returns `None`.
pub fn acquire_single_instance(focus_requested: Arc<AtomicBool>) -> Option<SingleInstanceGuard> {
    unsafe {
        let mutex = CreateMutexW(None, false, SINGLE_INSTANCE_MUTEX).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            notify_existing_instance();
            return None;
        }

        std::thread::Builder::new()
            .name("ipc-focus-listener".into())
            .spawn(move || loop {
                let pipe = CreateNamedPipeW(
                    FOCUS_PIPE_NAME,
                    PIPE_ACCESS_INBOUND,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    4,
                    64,
                    64,
                    0,
                    None,
                );
                if pipe.is_invalid() {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    continue;
                }
                let connected = ConnectNamedPipe(pipe, None).is_ok();
                if connected {
                    focus_requested.store(true, Ordering::SeqCst);
                    focus_window_by_title("WinInstallOptimizer");
                    let _ = DisconnectNamedPipe(pipe);
                }
                let _ = CloseHandle(pipe);
            })
            .ok();

        Some(SingleInstanceGuard { _mutex: mutex })
    }
}

fn notify_existing_instance() {
    unsafe {
        if let Ok(pipe) = CreateFileW(
            FOCUS_PIPE_NAME,
            0x40000000, // GENERIC_WRITE
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            let msg = b"FOCUS\n";
            let mut written = 0u32;
            let _ = WriteFile(pipe, Some(msg), Some(&mut written), None);
            let _ = CloseHandle(pipe);
        }
    }
    focus_window_by_title("WinInstallOptimizer");
}

struct EnumTarget {
    pid: u32,
    title_exact: String,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let target = &mut *(lparam.0 as *mut EnumTarget);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut win_pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
        if target.pid != 0 && win_pid != target.pid {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == target.title_exact {
                target.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
}

unsafe extern "system" fn enum_any_pid_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let target = &mut *(lparam.0 as *mut EnumTarget);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == target.title_exact {
                target.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
}

pub fn find_own_window_by_title(title: &str) -> Option<HWND> {
    let mut target = EnumTarget {
        pid: std::process::id(),
        title_exact: title.to_string(),
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_window_proc), LPARAM(&mut target as *mut _ as isize));
    }
    target.found
}

pub fn focus_window_by_title(title: &str) {
    let hwnd = find_own_window_by_title(title).or_else(|| {
        let mut target = EnumTarget {
            pid: 0,
            title_exact: title.to_string(),
            found: None,
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_any_pid_window_proc),
                LPARAM(&mut target as *mut _ as isize),
            );
        }
        target.found
    });

    if let Some(hwnd) = hwnd {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

static ORIG_WIDGET_WNDPROC: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn widget_frameless_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        // Return 0 with unmodified NCCALCSIZE_PARAMS::rgrc[0] so the entire window
        // is pure client area with zero 1-2px non-client top strip on Windows 11.
        return LRESULT(0);
    }
    let orig = ORIG_WIDGET_WNDPROC.load(Ordering::Relaxed);
    unsafe {
        if orig != 0 {
            let proc_fn: WNDPROC = std::mem::transmute(orig);
            CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

pub fn configure_widget_window(title: &str, topmost: bool, tool_window: bool) {
    if let Some(hwnd) = find_own_window_by_title(title) {
        unsafe {
            let cur_proc = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
            let my_proc = widget_frameless_wndproc as *const () as isize;
            let mut need_frame_refresh = false;
            if cur_proc != my_proc {
                let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, my_proc);
                if prev != 0 && prev != my_proc {
                    ORIG_WIDGET_WNDPROC.store(prev, Ordering::Relaxed);
                }
                need_frame_refresh = true;
            }

            if tool_window {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                let new_ex = (ex & !(WS_EX_APPWINDOW.0 as i32)) | (WS_EX_TOOLWINDOW.0 as i32);
                SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
            }
            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner_pref as *const _ as *const _,
                std::mem::size_of_val(&corner_pref) as u32,
            );
            let border_none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border_none as *const _ as *const _,
                std::mem::size_of_val(&border_none) as u32,
            );

            let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let flags = if need_frame_refresh {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED
            } else {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE
            };
            let _ = SetWindowPos(hwnd, Some(insert_after), 0, 0, 0, 0, flags);
        }
    }
}

/// Opens the native Windows folder picker (`IFileOpenDialog`) on a dedicated STA thread
/// so COM initialization always succeeds cleanly even when launched from async worker pools.
pub fn pick_folders_native(owner_title: &str) -> Vec<PathBuf> {
    let owner = find_own_window_by_title(owner_title);
    let owner_raw = owner.map(|h| h.0 as isize).unwrap_or(0);

    std::thread::spawn(move || unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = hr.is_ok();

        let mut picked = Vec::new();
        if let Ok(dialog) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_ALL)
        {
            if let Ok(opts) = dialog.GetOptions() {
                let _ = dialog.SetOptions(
                    opts | FOS_PICKFOLDERS
                        | FOS_ALLOWMULTISELECT
                        | FOS_FORCEFILESYSTEM
                        | FOS_PATHMUSTEXIST,
                );
            }
            let title_w = str_to_wide("Seleccionar carpetas con instaladores");
            let _ = dialog.SetTitle(PCWSTR(title_w.as_ptr()));

            let owner_hwnd = if owner_raw != 0 {
                Some(HWND(owner_raw as *mut _))
            } else {
                None
            };
            if dialog.Show(owner_hwnd).is_ok()
                && let Ok(results) = dialog.GetResults()
                && let Ok(count) = results.GetCount()
            {
                for i in 0..count {
                    if let Ok(item) = results.GetItemAt(i)
                        && let Ok(name_ptr) = item.GetDisplayName(SIGDN_FILESYSPATH)
                    {
                        if let Ok(path_str) = name_ptr.to_string() {
                            picked.push(PathBuf::from(path_str));
                        }
                        CoTaskMemFree(Some(name_ptr.0 as *const _));
                    }
                }
            }
        }

        if did_init {
            CoUninitialize();
        }
        picked
    })
    .join()
    .unwrap_or_default()
}

/// Extracts the associated Windows Shell icon (32x32) for an installer file and converts it
/// directly into a GPUI `RenderImage` (BGRA format).
pub fn extract_file_icon_render_image(path: &Path) -> Option<Arc<RenderImage>> {
    let wide = to_wide(path.as_os_str());
    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;

        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &mut icon_info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let result = extract_bgra_from_icon_info(&icon_info);

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor.into());
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask.into());
        }
        let _ = DestroyIcon(hicon);

        result.map(|(w, h, bgra)| {
            let buf = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(w, h, bgra)
                .expect("valid icon dimensions");
            let frame = Frame::new(buf);
            Arc::new(RenderImage::new(smallvec![frame]))
        })
    }
}

unsafe fn extract_bgra_from_icon_info(icon_info: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let hbm = if !icon_info.hbmColor.is_invalid() {
            icon_info.hbmColor
        } else {
            icon_info.hbmMask
        };

        let mut bmp = BITMAP::default();
        if GetObjectW(
            hbm.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut _),
        ) == 0
        {
            return None;
        }

        let w = bmp.bmWidth.max(1) as u32;
        let h = if !icon_info.hbmColor.is_invalid() {
            bmp.bmHeight.abs().max(1) as u32
        } else {
            (bmp.bmHeight.abs() / 2).max(1) as u32
        };

        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down BGRA
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let old = SelectObject(hdc, hbm.into());
        let lines = GetDIBits(
            hdc,
            hbm,
            0,
            h,
            Some(pixels.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        SelectObject(hdc, old);

        if lines == 0 {
            let _ = DeleteDC(hdc);
            return None;
        }

        // Check if alpha channel is completely zero (legacy icon without alpha channel)
        let has_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
        if !has_alpha && !icon_info.hbmMask.is_invalid() {
            let mut mask_pixels = vec![0u8; (w * h * 4) as usize];
            let mut mask_bmi = bmi;
            let old_m = SelectObject(hdc, icon_info.hbmMask.into());
            let m_lines = GetDIBits(
                hdc,
                icon_info.hbmMask,
                0,
                h,
                Some(mask_pixels.as_mut_ptr() as *mut _),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            );
            SelectObject(hdc, old_m);
            if m_lines > 0 {
                for (px, mpx) in pixels.chunks_exact_mut(4).zip(mask_pixels.chunks_exact(4)) {
                    px[3] = if mpx[0] > 127 { 0 } else { 255 };
                }
            } else {
                for px in pixels.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        }

        let _ = DeleteDC(hdc);
        Some((w, h, pixels))
    }
}

#[allow(dead_code)]
pub fn _pwstr_helper(_p: PWSTR) {}

/// Opens a URL in the default Windows browser safely on a background thread.
pub fn open_url(url: &str) {
    let url_owned = url.to_string();
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd.exe")
            .args(["/C", "start", "", &url_owned])
            .creation_flags(0x0800_0000)
            .spawn();
    });
}

/// Applies the embedded PE `RT_GROUP_ICON` (resource ID 1) onto the main GPUI window's HWND
/// via `WM_SETICON` (`ICON_BIG` & `ICON_SMALL`) so the Windows Taskbar and Alt+Tab show our custom icon.
pub fn apply_app_window_icon_async() {
    let pid = std::process::id();
    std::thread::spawn(move || {
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            unsafe {
                let mut target = EnumTarget {
                    pid,
                    title_exact: "WinInstallOptimizer".into(),
                    found: None,
                };
                let _ = EnumWindows(
                    Some(enum_window_proc),
                    LPARAM(&mut target as *mut _ as isize),
                );
                if let Some(hwnd) = target.found {
                    if let Ok(hmod) = GetModuleHandleW(None) {
                        let hinst = HINSTANCE(hmod.0);
                        // Ordinal resource ID 1 -> MAKEINTRESOURCEW(1)
                        let res_id = PCWSTR(1usize as *const u16);
                        if let Ok(big) =
                            LoadImageW(Some(hinst), res_id, IMAGE_ICON, 64, 64, LR_SHARED)
                        {
                            let _ = SendMessageW(
                                hwnd,
                                WM_SETICON,
                                Some(WPARAM(ICON_BIG as usize)),
                                Some(LPARAM(big.0 as isize)),
                            );
                        }
                        if let Ok(small) = LoadImageW(
                            Some(hinst),
                            res_id,
                            IMAGE_ICON,
                            24,
                            24,
                            LR_SHARED | LR_DEFAULTSIZE,
                        ) {
                            let _ = SendMessageW(
                                hwnd,
                                WM_SETICON,
                                Some(WPARAM(ICON_SMALL as usize)),
                                Some(LPARAM(small.0 as isize)),
                            );
                        }
                    }
                    break;
                }
            }
        }
    });
}
