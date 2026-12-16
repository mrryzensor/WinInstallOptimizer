use crate::models::{SystemMetricsPoint, SystemTelemetry};
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIFactory1,
};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::{
    GetSystemInfo, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{PCWSTR, s, w};

#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Reads primary system drive (`%SystemDrive%\`, fallback `C:\`) storage capacity: `(used_percent, used_gb, total_gb)`.
fn read_system_disk_capacity() -> (f32, f32, f32) {
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let root = format!("{sys_drive}\\");
    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let mut total_bytes = 0u64;
    let mut total_free_bytes = 0u64;
    unsafe {
        if GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            None,
            Some(&mut total_bytes),
            Some(&mut total_free_bytes),
        )
        .is_ok()
            && total_bytes > 0
        {
            let used_bytes = total_bytes.saturating_sub(total_free_bytes);
            let total_gb = total_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
            let used_gb = used_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
            let pct = ((used_bytes as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32;
            return (pct, used_gb, total_gb);
        }
    }
    (0.0, 0.0, 0.0)
}

/// Queries user keyboard/mouse idle duration in seconds via `user32!GetLastInputInfo`.
fn read_user_idle_seconds() -> u64 {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }
    type GetLastInputInfoFn = unsafe extern "system" fn(*mut LastInputInfo) -> i32;

    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return 0;
        };
        let Some(proc) = GetProcAddress(user32, s!("GetLastInputInfo")) else {
            return 0;
        };
        let func: GetLastInputInfoFn = std::mem::transmute(proc);
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        if func(&mut info) != 0 {
            let now_tick = GetTickCount64() as u32;
            let elapsed_ms = now_tick.wrapping_sub(info.dw_time);
            return (elapsed_ms / 1000) as u64;
        }
    }
    0
}

fn read_cpu_info() -> (String, usize) {
    let mut sys_info = SYSTEM_INFO::default();
    unsafe {
        GetSystemInfo(&mut sys_info);
    }
    let cores = sys_info.dwNumberOfProcessors.max(1) as usize;

    let mut name = String::from("Procesador x64");
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let mut buf = [0u16; 256];
            let mut size = (buf.len() * 2) as u32;
            if RegGetValueW(
                hkey,
                None,
                w!("ProcessorNameString"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
            .is_ok()
            {
                let len = (size as usize / 2).saturating_sub(1);
                let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
                if !s.is_empty() {
                    name = s;
                }
            }
            let _ = RegCloseKey(hkey);
        }
    }

    (name, cores)
}

fn read_primary_gpu_info() -> (String, f32) {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return ("GPU Integrada / Dedicada".into(), 0.0);
        };
        let mut best_name = String::from("Adaptador de Pantalla");
        let mut best_vram = 0usize;
        let mut idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            idx += 1;
            let adapter: IDXGIAdapter1 = adapter;
            if let Ok(desc) = adapter.GetDesc1() {
                if (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0 {
                    continue;
                }
                let end = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..end])
                    .trim()
                    .to_string();
                if desc.DedicatedVideoMemory >= best_vram {
                    best_vram = desc.DedicatedVideoMemory;
                    if !name.is_empty() {
                        best_name = name;
                    }
                }
            }
        }
        let vram_gb = best_vram as f32 / (1024.0 * 1024.0 * 1024.0);
        (best_name, vram_gb)
    }
}

struct PdhSampler {
    query: PDH_HQUERY,
    disk_time: PDH_HCOUNTER,
    disk_read: PDH_HCOUNTER,
    disk_write: PDH_HCOUNTER,
    gpu_util: PDH_HCOUNTER,
    gpu_mem: PDH_HCOUNTER,
}

impl PdhSampler {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let mut disk_time = PDH_HCOUNTER::default();
            let mut disk_read = PDH_HCOUNTER::default();
            let mut disk_write = PDH_HCOUNTER::default();
            let mut gpu_util = PDH_HCOUNTER::default();
            let mut gpu_mem = PDH_HCOUNTER::default();

            let _ = PdhAddEnglishCounterW(
                query,
                w!("\\PhysicalDisk(_Total)\\% Disk Time"),
                0,
                &mut disk_time,
            );
            let _ = PdhAddEnglishCounterW(
                query,
                w!("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
                0,
                &mut disk_read,
            );
            let _ = PdhAddEnglishCounterW(
                query,
                w!("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
                0,
                &mut disk_write,
            );
            let _ = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"),
                0,
                &mut gpu_util,
            );
            let _ = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut gpu_mem,
            );

            let _ = PdhCollectQueryData(query);
            Some(Self {
                query,
                disk_time,
                disk_read,
                disk_write,
                gpu_util,
                gpu_mem,
            })
        }
    }

    fn sample(&self) -> (f32, f32, f32, f32, f32) {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return (0.0, 0.0, 0.0, 0.0, 0.0);
            }
            let disk_pct = read_single_double(self.disk_time).clamp(0.0, 100.0) as f32;
            let read_mb = (read_single_double(self.disk_read) / (1024.0 * 1024.0)).max(0.0) as f32;
            let write_mb =
                (read_single_double(self.disk_write) / (1024.0 * 1024.0)).max(0.0) as f32;
            let gpu_pct = sum_counter_array_double(self.gpu_util).clamp(0.0, 100.0) as f32;
            let vram_used_gb =
                (sum_counter_array_double(self.gpu_mem) / (1024.0 * 1024.0 * 1024.0)).max(0.0)
                    as f32;

            (disk_pct, read_mb, write_mb, gpu_pct, vram_used_gb)
        }
    }
}

impl Drop for PdhSampler {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

unsafe fn read_single_double(counter: PDH_HCOUNTER) -> f64 {
    if counter.is_invalid() {
        return 0.0;
    }
    let mut val = PDH_FMT_COUNTERVALUE::default();
    unsafe {
        if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut val) == 0 {
            val.Anonymous.doubleValue
        } else {
            0.0
        }
    }
}

unsafe fn sum_counter_array_double(counter: PDH_HCOUNTER) -> f64 {
    if counter.is_invalid() {
        return 0.0;
    }
    let mut buf_size = 0u32;
    let mut item_count = 0u32;
    // First call retrieves required buffer size
    unsafe {
        let _ = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            None,
        );
    }
    if buf_size == 0 || item_count == 0 {
        return 0.0;
    }
    let mut buffer = vec![0u8; buf_size as usize];
    let items_ptr = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
    unsafe {
        if PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            Some(items_ptr),
        ) != 0
        {
            return 0.0;
        }
        let slice = std::slice::from_raw_parts(items_ptr, item_count as usize);
        let mut sum = 0.0f64;
        for item in slice {
            if item.FmtValue.CStatus == 0 {
                sum += item.FmtValue.Anonymous.doubleValue;
            }
        }
        sum
    }
}

pub fn start_telemetry_sampler(
    shared: Arc<RwLock<SystemTelemetry>>,
    stop_flag: Arc<AtomicBool>,
) {
    std::thread::Builder::new()
        .name("telemetry-sampler".into())
        .spawn(move || {
            let (cpu_name, core_count) = read_cpu_info();
            let (gpu_name, vram_total_gb) = read_primary_gpu_info();
            let pdh = PdhSampler::new();

            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            unsafe {
                let _ = GlobalMemoryStatusEx(&mut mem);
            }
            let ram_total_gb = mem.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0);

            {
                let mut guard = shared.write();
                guard.cpu_name = cpu_name;
                guard.gpu_name = gpu_name;
                guard.core_count = core_count;
                guard.ram_total_gb = ram_total_gb;
            }

            let mut prev_idle = 0u64;
            let mut prev_kernel = 0u64;
            let mut prev_user = 0u64;
            unsafe {
                let (mut idle, mut kernel, mut user) =
                    (FILETIME::default(), FILETIME::default(), FILETIME::default());
                if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                    prev_idle = filetime_to_u64(idle);
                    prev_kernel = filetime_to_u64(kernel);
                    prev_user = filetime_to_u64(user);
                }
            }

            std::thread::sleep(Duration::from_millis(850));

            while !stop_flag.load(Ordering::Relaxed) {
                let cpu_percent = unsafe {
                    let (mut idle, mut kernel, mut user) =
                        (FILETIME::default(), FILETIME::default(), FILETIME::default());
                    if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                        let i = filetime_to_u64(idle);
                        let k = filetime_to_u64(kernel);
                        let u = filetime_to_u64(user);
                        let di = i.saturating_sub(prev_idle);
                        let dk = k.saturating_sub(prev_kernel);
                        let du = u.saturating_sub(prev_user);
                        prev_idle = i;
                        prev_kernel = k;
                        prev_user = u;
                        let total = dk + du;
                        if total > 0 {
                            let busy = total.saturating_sub(di);
                            ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                };

                let (ram_percent, ram_used_gb, ram_total_gb_cur, ram_standby_mb) = unsafe {
                    let mut m = MEMORYSTATUSEX {
                        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                        ..Default::default()
                    };
                    let _ = GlobalMemoryStatusEx(&mut m);
                    let total_gb = m.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0);
                    let avail_gb = m.ullAvailPhys as f32 / (1024.0 * 1024.0 * 1024.0);
                    let used_gb = (total_gb - avail_gb).max(0.0);

                    let mut perf = PERFORMANCE_INFORMATION {
                        cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
                        ..Default::default()
                    };
                    let standby_mb = if GetPerformanceInfo(&mut perf, perf.cb).is_ok() {
                        (perf.SystemCache as f64 * perf.PageSize as f64 / (1024.0 * 1024.0)) as f32
                    } else {
                        0.0
                    };
                    (m.dwMemoryLoad as f32, used_gb, total_gb, standby_mb)
                };

                let (disk_percent, disk_read_mb_s, disk_write_mb_s, gpu_percent, vram_used_gb) =
                    if let Some(ref sampler) = pdh {
                        sampler.sample()
                    } else {
                        (0.0, 0.0, 0.0, 0.0, 0.0)
                    };

                let (sys_disk_used_percent, sys_disk_used_gb, sys_disk_total_gb) =
                    read_system_disk_capacity();
                let idle_seconds = read_user_idle_seconds();

                let point = SystemMetricsPoint {
                    cpu_percent,
                    gpu_percent,
                    ram_percent,
                    ram_used_gb,
                    ram_total_gb: ram_total_gb_cur,
                    ram_standby_mb,
                    disk_percent,
                    disk_read_mb_s,
                    disk_write_mb_s,
                    vram_used_gb,
                    vram_total_gb,
                    sys_disk_used_percent,
                    sys_disk_used_gb,
                    sys_disk_total_gb,
                    idle_seconds,
                };

                {
                    let mut guard = shared.write();
                    guard.latest = point;
                    if guard.history.len() >= 60 {
                        guard.history.pop_front();
                    }
                    guard.history.push_back(point);
                }

                std::thread::sleep(Duration::from_millis(900));
            }
        })
        .ok();
}
