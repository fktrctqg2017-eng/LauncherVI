use std::path::Path;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FALSE, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA,
    TerminateProcess,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct HardwareSnapshot {
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_threads: usize,
    pub cpu_usage_pct: f32,
    pub gpu_name: String,
    pub gpu_vendor: GpuVendor,
    pub gpu_vram_gb: f64,
    pub ram_total_gb: f64,
    pub ram_used_gb: f64,
    pub ram_free_gb: f64,
    pub swap_total_gb: f64,
    pub swap_used_gb: f64,
    pub is_admin: bool,
    pub running_game: Option<(u32, String)>,
    pub game_drive_free_gb: Option<f64>,
    pub c_drive_free_gb: Option<f64>,
}

pub struct HardwareMonitor {
    sys: Option<System>,
    is_admin: bool,
    gpu_name: String,
    gpu_vendor: GpuVendor,
    gpu_vram_gb: f64,
    last_game_free_gb: Option<f64>,
    last_c_free_gb: Option<f64>,
}

impl HardwareMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        )
        .or_else(|_| System::new())
        .ok();
        if let Some(ref mut s) = sys {
            s.refresh_cpu_all();
        }
        let (gpu_name, gpu_vendor, gpu_vram_gb) = detect_primary_gpu();
        Self {
            sys,
            is_admin: check_is_admin(),
            gpu_name,
            gpu_vendor,
            gpu_vram_gb,
            last_game_free_gb: None,
            last_c_free_gb: None,
        }
    }

    pub fn sample(&mut self, game_dir: Option<&Path>) -> HardwareSnapshot {
        self.sample_with_disks(game_dir, true)
    }

    pub fn sample_fast(&mut self) -> HardwareSnapshot {
        self.sample_with_disks(None, false)
    }

    pub fn sample_with_disks(&mut self, game_dir: Option<&Path>, refresh_disks: bool) -> HardwareSnapshot {
        if refresh_disks {
            if let Some(gd) = game_dir {
                self.last_game_free_gb = free_space_gb(gd);
            }
            self.last_c_free_gb = free_space_gb(Path::new(r"C:\"));
        }
        let Some(ref mut sys) = self.sys else {
            return HardwareSnapshot {
                gpu_name: self.gpu_name.clone(),
                gpu_vendor: self.gpu_vendor,
                gpu_vram_gb: self.gpu_vram_gb,
                is_admin: self.is_admin,
                game_drive_free_gb: self.last_game_free_gb,
                c_drive_free_gb: self.last_c_free_gb,
                ..Default::default()
            };
        };
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());

        let cpu_brand = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_owned())
            .unwrap_or_else(|| "CPU".to_owned());
        let physical_cores = System::physical_core_count().unwrap_or_else(|_| (sys.cpus().len() / 2).max(1));
        let logical_threads = sys.cpus().len().max(1);
        let cpu_usage_pct = sys.global_cpu_usage();

        let to_gb = |b: u64| b as f64 / (1024.0 * 1024.0 * 1024.0);
        let ram_total_gb = to_gb(sys.total_memory());
        let ram_used_gb = to_gb(sys.used_memory());
        let ram_free_gb = (ram_total_gb - ram_used_gb).max(0.0);
        let swap_total_gb = to_gb(sys.total_swap());
        let swap_used_gb = to_gb(sys.used_swap());

        let mut running_game = None;
        for (pid, proc_) in sys.processes() {
            let name = proc_.name().to_string_lossy().to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "extreme.exe" | "larp.exe" | "extremeutility.exe" | "darner.exe" | "victory.exe" | "game_scarlett_master.exe"
            ) {
                running_game = Some((pid.as_u32(), proc_.name().to_string_lossy().into_owned()));
                break;
            }
        }

        HardwareSnapshot {
            cpu_brand,
            physical_cores,
            logical_threads,
            cpu_usage_pct,
            gpu_name: self.gpu_name.clone(),
            gpu_vendor: self.gpu_vendor,
            gpu_vram_gb: self.gpu_vram_gb,
            ram_total_gb,
            ram_used_gb,
            ram_free_gb,
            swap_total_gb,
            swap_used_gb,
            is_admin: self.is_admin,
            running_game,
            game_drive_free_gb: self.last_game_free_gb,
            c_drive_free_gb: self.last_c_free_gb,
        }
    }
}

pub fn parse_gpu_vendor(name: &str) -> GpuVendor {
    let low = name.to_ascii_lowercase();
    if low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx") {
        GpuVendor::Nvidia
    } else if low.contains("amd") || low.contains("radeon") {
        GpuVendor::Amd
    } else if low.contains("intel") || low.contains("arc") || low.contains("uhd") || low.contains("iris") {
        GpuVendor::Intel
    } else {
        GpuVendor::Other
    }
}

fn is_virtual_display_adapter(low: &str) -> bool {
    low.contains("microsoft basic")
        || low.contains("parsec")
        || low.contains("spacedesk")
        || low.contains("virtual")
        || low.contains("indirect")
        || low.contains("idd")
        || low.contains("citrix")
        || low.contains("luminon")
}

/// Reads all Windows Display class adapters from HKLM and picks the physical gaming GPU with highest VRAM.
pub fn detect_primary_gpu() -> (String, GpuVendor, f64) {
    let mut best_name = String::new();
    let mut best_vendor = GpuVendor::Other;
    let mut best_bytes = 0u64;
    let mut best_virtual = true;

    for idx in 0..=24 {
        let subkey = format!(
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{{4d36e968-e325-11ce-bfc1-08002be10318}}\\{idx:04}\0"
        );
        let wide_key: Vec<u16> = subkey.encode_utf16().collect();
        let mut hkey: HKEY = std::ptr::null_mut();
        // SAFETY: `wide_key` is NUL-terminated; `hkey` is closed via RegCloseKey below on success.
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide_key.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
            continue;
        }
        let desc = read_reg_string(hkey, "DriverDesc").unwrap_or_default();
        let bytes = read_reg_vram_bytes(hkey, "HardwareInformation.qwMemorySize")
            .or_else(|| read_reg_vram_bytes(hkey, "HardwareInformation.MemorySize"))
            .unwrap_or(0);
        // SAFETY: valid open HKEY handle.
        unsafe { RegCloseKey(hkey) };

        let desc_low = desc.to_ascii_lowercase();
        if desc.is_empty() || desc_low.contains("microsoft basic") {
            continue;
        }
        let is_virtual = is_virtual_display_adapter(&desc_low);
        let vendor = parse_gpu_vendor(&desc);
        let prefer = if best_name.is_empty() {
            true
        } else if best_virtual && !is_virtual {
            true
        } else if !best_virtual && is_virtual {
            false
        } else {
            bytes > best_bytes
        };
        if prefer {
            best_name = desc;
            best_vendor = vendor;
            best_bytes = bytes;
            best_virtual = is_virtual;
        }
    }

    if best_name.is_empty() {
        best_name = "GPU не определён".to_owned();
    }
    let vram_gb = best_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    (best_name, best_vendor, vram_gb)
}

fn read_reg_string(hkey: HKEY, name: &str) -> Option<String> {
    let wide_name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut len = 512u32;
    let mut buf = vec![0u8; len as usize];
    // SAFETY: `wide_name` is NUL-terminated and `buf` has capacity `len`.
    let rc = unsafe { RegQueryValueExW(hkey, wide_name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buf.as_mut_ptr(), &mut len) };
    if rc != ERROR_SUCCESS || len < 2 {
        return None;
    }
    let u16s: Vec<u16> = buf[..len as usize]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&ch| ch != 0)
        .collect();
    Some(String::from_utf16_lossy(&u16s).trim().to_owned())
}

fn read_reg_vram_bytes(hkey: HKEY, name: &str) -> Option<u64> {
    let wide_name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut len = 16u32;
    let mut buf = [0u8; 16];
    // SAFETY: `wide_name` is NUL-terminated and `buf` holds up to 16 bytes.
    let rc = unsafe { RegQueryValueExW(hkey, wide_name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buf.as_mut_ptr(), &mut len) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    match len {
        8 => Some(u64::from_le_bytes(buf[..8].try_into().ok()?)),
        4 => Some(u32::from_le_bytes(buf[..4].try_into().ok()?) as u64),
        _ => None,
    }
}

fn free_space_gb(path: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    let existing = path.ancestors().find(|p| p.exists())?;
    let wide: Vec<u16> = existing.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is NUL-terminated and `free` is an initialized stack variable.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then(|| free as f64 / (1024.0 * 1024.0 * 1024.0))
}

pub fn check_is_admin() -> bool {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: GetCurrentProcess() pseudo-handle is always valid; token is closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut out_len = 0u32;
    // SAFETY: `elevation` buffer matches `size_of::<TOKEN_ELEVATION>()`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut out_len,
        )
    };
    // SAFETY: valid token handle opened above.
    unsafe { CloseHandle(token) };
    ok != 0 && elevation.TokenIsElevated != 0
}

/// Launches an executable with Administrator (UAC) elevation and optional arguments.
pub fn launch_exe_elevated(exe: &std::path::Path, args: &str, dir: Option<&std::path::Path>) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let params_wide: Option<Vec<u16>> = if args.is_empty() {
        None
    } else {
        Some(args.encode_utf16().chain([0]).collect())
    };
    let dir_wide: Option<Vec<u16>> = dir.map(|d| d.as_os_str().encode_wide().chain([0]).collect());
    let params_ptr = params_wide.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    let dir_ptr = dir_wide.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    // SAFETY: all wide strings are NUL-terminated and live through the synchronous ShellExecuteW call.
    let rc = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params_ptr, dir_ptr, SW_SHOWNORMAL) };
    if (rc as isize) <= 32 {
        return Err(format!("Отмена или ошибка UAC (код {})", rc as isize));
    }
    Ok(())
}

/// Relaunches the current launcher executable with Administrator (UAC) elevation.
pub fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    launch_exe_elevated(&exe, "", None)
}

/// Trims working sets across idle background processes safely (non-critical processes).
pub fn trim_background_memory() -> usize {
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) else {
        return 0;
    };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let my_pid = std::process::id();
    let mut trimmed = 0usize;
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p <= 4 || p == my_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "extreme.exe" | "larp.exe" | "extremeutility.exe" | "darner.exe" | "victory.exe" | "game_scarlett_master.exe" | "dwm.exe" | "csrss.exe"
        ) {
            continue;
        }
        // SAFETY: OpenProcess returns null on protected processes; we close non-null handles immediately.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, FALSE, p) };
        if !handle.is_null() {
            // SAFETY: valid process handle with SET_QUOTA.
            if unsafe { K32EmptyWorkingSet(handle) } != 0 {
                trimmed += 1;
            }
            // SAFETY: closing handle opened above.
            unsafe { CloseHandle(handle) };
        }
    }
    trimmed
}

/// Force-kills any running GTA 6 / Darner / VIctory processes.
pub fn kill_running_game() -> usize {
    let Ok(mut sys) = System::new() else {
        return 0;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut killed = 0usize;
    for (pid, proc_) in sys.processes() {
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "extreme.exe"
                | "larp.exe"
                | "extremeutility.exe"
                | "darner.exe"
                | "victory.exe"
                | "game_scarlett_master.exe"
                | "cptntrainer-injector.exe"
        ) {
            // SAFETY: OpenProcess with TERMINATE right for the matching pid.
            let handle = unsafe { OpenProcess(0x0001, FALSE, pid.as_u32()) };
            if !handle.is_null() {
                // SAFETY: valid handle with PROCESS_TERMINATE.
                if unsafe { TerminateProcess(handle, 1) } != 0 {
                    killed += 1;
                }
                // SAFETY: valid handle.
                unsafe { CloseHandle(handle) };
            }
        }
    }
    killed
}

/// Parses the NVIDIA RTX generation (e.g. `20`, `30`, `40`, `50`) from an adapter name.
pub fn parse_rtx_series(gpu_name: &str) -> Option<u32> {
    let low = gpu_name.to_ascii_lowercase();
    if low.contains("blackwell") {
        return Some(50);
    }
    let idx = low.find("rtx")?;
    let rest = low[idx + 3..].trim_start();
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.len() >= 4 {
        digits[..2].parse::<u32>().ok()
    } else if low.contains("rtx a") {
        Some(30)
    } else if low.contains("rtx") && low.contains("ada") {
        Some(40)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gpu_vendors_accurately() {
        assert_eq!(parse_gpu_vendor("NVIDIA GeForce RTX 5060"), GpuVendor::Nvidia);
        assert_eq!(parse_gpu_vendor("AMD Radeon RX 7800 XT"), GpuVendor::Amd);
        assert_eq!(parse_gpu_vendor("Intel(R) Arc(TM) A770 Graphics"), GpuVendor::Intel);
    }

    #[test]
    fn parses_rtx_series_from_adapter_names() {
        assert_eq!(parse_rtx_series("NVIDIA GeForce RTX 3060 Ti"), Some(30));
        assert_eq!(parse_rtx_series("NVIDIA GeForce RTX 4080 SUPER"), Some(40));
        assert_eq!(parse_rtx_series("NVIDIA GeForce RTX 5060 Laptop GPU"), Some(50));
        assert_eq!(parse_rtx_series("NVIDIA GeForce RTX 2070 SUPER"), Some(20));
        assert_eq!(parse_rtx_series("NVIDIA GeForce GTX 1650"), None);
        assert_eq!(parse_rtx_series("AMD Radeon RX 6700 XT"), None);
    }
}
