use crate::runner::SharedConsole;
use crate::security::sha256_file_hex;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const TRAINER_DIR_NAME: &str = "CptnTrainer";
pub const TRAINER_DISABLED_DIR_NAME: &str = "CptnTrainer.disabled";
pub const INJECTOR_EXE_NAME: &str = "CptnTrainer-Injector.exe";
pub const TRAINER_DLL_NAME: &str = "CptnTrainer.dll";

const EMBEDDED_INJECTOR: &[u8] = include_bytes!("../assets/trainer/CptnTrainer-Injector.exe");
const EMBEDDED_DLL: &[u8] = include_bytes!("../assets/trainer/CptnTrainer.dll");

#[derive(Clone, Debug, Default)]
pub struct TrainerStatus {
    pub installed: bool,
    pub disabled_backup: bool,
    pub install_dir: Option<PathBuf>,
    pub source_dir: Option<PathBuf>,
    pub injector_bytes: u64,
    pub dll_bytes: u64,
    pub injector_sha256: Option<String>,
    pub dll_sha256: Option<String>,
}

impl TrainerStatus {
    pub fn injector_exe(&self) -> Option<PathBuf> {
        self.install_dir
            .as_ref()
            .map(|d| d.join(INJECTOR_EXE_NAME))
            .filter(|p| p.is_file())
    }
}

pub fn has_valid_trainer_pair(dir: &Path) -> bool {
    dir.join(INJECTOR_EXE_NAME).is_file() && dir.join(TRAINER_DLL_NAME).is_file()
}

fn check_pe_magic(path: &Path) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).map_err(|e| format!("read {}: {e}", path.display()))?;
    if &magic != b"MZ" {
        return Err(format!("Файл {} не является корректным PE-бинарником", path.display()));
    }
    Ok(())
}

/// Discovers a valid `CptnTrainer` folder (`CptnTrainer-Injector.exe` + `CptnTrainer.dll`).
pub fn find_trainer_source(game_dir: Option<&Path>, configured_source: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(gdir) = game_dir {
        candidates.push(gdir.join(TRAINER_DISABLED_DIR_NAME));
        candidates.push(gdir.join(TRAINER_DIR_NAME));
        if let Some(parent) = gdir.parent() {
            candidates.push(parent.join(TRAINER_DIR_NAME));
        }
    }
    if let Some(cfg_src) = configured_source {
        candidates.push(cfg_src.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join(TRAINER_DIR_NAME));
        candidates.push(exe_dir.to_path_buf());
    }
    candidates.push(PathBuf::from(r"D:\Downloads\CptnTrainer"));
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let up = PathBuf::from(profile);
        candidates.push(up.join("Downloads").join(TRAINER_DIR_NAME));
        candidates.push(up.join("Desktop").join(TRAINER_DIR_NAME));
    }
    candidates.into_iter().find(|c| has_valid_trainer_pair(c))
}

pub fn inspect_trainer(game_dir: Option<&Path>, configured_source: Option<&Path>) -> TrainerStatus {
    let mut st = TrainerStatus::default();
    if let Some(gdir) = game_dir {
        let active_dir = gdir.join(TRAINER_DIR_NAME);
        let disabled_dir = gdir.join(TRAINER_DISABLED_DIR_NAME);
        st.disabled_backup = has_valid_trainer_pair(&disabled_dir);

        if has_valid_trainer_pair(&active_dir) {
            let inj = active_dir.join(INJECTOR_EXE_NAME);
            let dll = active_dir.join(TRAINER_DLL_NAME);
            st.installed = true;
            st.injector_bytes = std::fs::metadata(&inj).map(|m| m.len()).unwrap_or(0);
            st.dll_bytes = std::fs::metadata(&dll).map(|m| m.len()).unwrap_or(0);
            st.injector_sha256 = sha256_file_hex(&inj);
            st.dll_sha256 = sha256_file_hex(&dll);
            st.install_dir = Some(active_dir);
        }
    }
    st.source_dir = find_trainer_source(game_dir, configured_source);
    st
}

/// Stages `CptnTrainer-Injector.exe` and `CptnTrainer.dll` into `<game_dir>/CptnTrainer/`.
pub fn activate_trainer(game_dir: &Path, source_dir: &Path) -> Result<PathBuf, String> {
    if !has_valid_trainer_pair(source_dir) {
        return Err(format!(
            "В папке {} нет пары {INJECTOR_EXE_NAME} + {TRAINER_DLL_NAME}",
            source_dir.display()
        ));
    }
    let install_dir = game_dir.join(TRAINER_DIR_NAME);
    std::fs::create_dir_all(&install_dir).map_err(|e| format!("mkdir {}: {e}", install_dir.display()))?;

    for name in [INJECTOR_EXE_NAME, TRAINER_DLL_NAME] {
        let src = source_dir.join(name);
        let dst = install_dir.join(name);
        check_pe_magic(&src)?;
        if src != dst {
            std::fs::copy(&src, &dst).map_err(|e| format!("copy {name}: {e}"))?;
        }
        check_pe_magic(&dst)?;
    }

    let disabled_dir = game_dir.join(TRAINER_DISABLED_DIR_NAME);
    if source_dir == disabled_dir && disabled_dir.exists() {
        let _ = std::fs::remove_dir_all(&disabled_dir);
    }

    Ok(install_dir)
}

/// Extracts and installs the CptnTrainer binaries embedded directly inside the launcher executable.
pub fn activate_embedded_trainer(game_dir: &Path) -> Result<PathBuf, String> {
    let disabled_dir = game_dir.join(TRAINER_DISABLED_DIR_NAME);
    if has_valid_trainer_pair(&disabled_dir) {
        return activate_trainer(game_dir, &disabled_dir);
    }
    if !EMBEDDED_INJECTOR.starts_with(b"MZ") || !EMBEDDED_DLL.starts_with(b"MZ") {
        return Err("Встроенный пакет CptnTrainer повреждён".into());
    }
    let install_dir = game_dir.join(TRAINER_DIR_NAME);
    std::fs::create_dir_all(&install_dir).map_err(|e| format!("mkdir {}: {e}", install_dir.display()))?;
    for (name, bytes) in [
        (INJECTOR_EXE_NAME, EMBEDDED_INJECTOR),
        (TRAINER_DLL_NAME, EMBEDDED_DLL),
    ] {
        let dst = install_dir.join(name);
        std::fs::write(&dst, bytes).map_err(|e| format!("write {name}: {e}"))?;
        check_pe_magic(&dst)?;
    }
    Ok(install_dir)
}

/// Safely deactivates CptnTrainer by moving `<game_dir>/CptnTrainer` into `<game_dir>/CptnTrainer.disabled`.
pub fn deactivate_trainer(game_dir: &Path) -> Result<(), String> {
    let active_dir = game_dir.join(TRAINER_DIR_NAME);
    if !active_dir.exists() {
        return Ok(());
    }
    let disabled_dir = game_dir.join(TRAINER_DISABLED_DIR_NAME);
    if disabled_dir.exists() {
        std::fs::remove_dir_all(&disabled_dir)
            .map_err(|e| format!("Очистка старого бэкапа {}: {e}", disabled_dir.display()))?;
    }
    if std::fs::rename(&active_dir, &disabled_dir).is_err() {
        std::fs::create_dir_all(&disabled_dir).map_err(|e| format!("mkdir {}: {e}", disabled_dir.display()))?;
        for name in [INJECTOR_EXE_NAME, TRAINER_DLL_NAME] {
            let src = active_dir.join(name);
            if src.is_file() {
                std::fs::copy(&src, disabled_dir.join(name))
                    .map_err(|e| format!("backup {name}: {e}"))?;
            }
        }
        std::fs::remove_dir_all(&active_dir)
            .map_err(|e| format!("Не удалось убрать папку {}: {e} (возможно файл занят запущенной игрой)", active_dir.display()))?;
    }
    Ok(())
}

/// Permanently removes both active and `.disabled` trainer copies inside the game folder.
pub fn purge_trainer_completely(game_dir: &Path) -> Result<(), String> {
    for name in [TRAINER_DIR_NAME, TRAINER_DISABLED_DIR_NAME] {
        let dir = game_dir.join(name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .map_err(|e| format!("Удаление {}: {e}", dir.display()))?;
        }
    }
    Ok(())
}

/// Checks whether `CptnTrainer.dll` (or `victory_trainer.dll`) is already loaded inside `pid`.
pub fn is_trainer_loaded_in_pid(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
        TH32CS_SNAPMODULE32,
    };

    if pid == 0 {
        return false;
    }
    // SAFETY: Toolhelp snapshot of modules inside `pid`, bounded iteration.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return false;
        }
        let mut me: MODULEENTRY32W = std::mem::zeroed();
        me.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut found = false;
        if Module32FirstW(snap, &mut me) != 0 {
            loop {
                let len = me.szModule.iter().position(|&c| c == 0).unwrap_or(me.szModule.len());
                let name = String::from_utf16_lossy(&me.szModule[..len]).to_ascii_lowercase();
                if name == "cptntrainer.dll" || name == "victory_trainer.dll" {
                    found = true;
                    break;
                }
                if Module32NextW(snap, &mut me) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Finds a running process matching `target` (either a numeric PID or executable filename).
fn find_target_pid(target: &str) -> Option<u32> {
    if let Ok(pid) = target.trim().parse::<u32>() {
        return (pid != 0).then_some(pid);
    }
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let needle = target.trim().to_ascii_lowercase();
    // SAFETY: process enumeration snapshot.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut matched = None;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                let exe = String::from_utf16_lossy(&pe.szExeFile[..len]).to_ascii_lowercase();
                if exe == needle {
                    matched = Some(pe.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        matched
    }
}

/// Returns true if OS process `pid` is still alive (`STILL_ACTIVE`).
pub fn is_pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 || pid == u32::MAX {
        return false;
    }
    // SAFETY: read-only process status query for `pid`, handle always closed.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE as u32
    }
}

/// Reads the presented-frame counter published by `Extreme.exe` into `Local\VICToryProbe-<pid>`.
/// Returns `0` when the mapping does not exist yet or no frame has been presented.
pub fn probe_victory_frames(pid: u32) -> u64 {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Memory::{
        FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
    };

    if pid == 0 || pid == u32::MAX {
        return 0;
    }
    let name: Vec<u16> = format!("Local\\VICToryProbe-{pid}\0").encode_utf16().collect();
    // SAFETY: read-only view of an existing shared mapping (`0x20` bytes minimum).
    unsafe {
        let mapping = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
        if mapping.is_null() {
            return 0;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0x20);
        let frames = if view.Value.is_null() {
            0
        } else {
            let f = std::ptr::read_unaligned((view.Value as *const u8).add(8).cast::<u64>());
            let _ = UnmapViewOfFile(view);
            f
        };
        let _ = CloseHandle(mapping);
        frames
    }
}

/// Returns true once the swapchain `Meter::frame` loop has updated the window caption with live FPS telemetry.
fn is_caption_presenting(title: &str) -> bool {
    let lc = title.to_ascii_lowercase();
    lc.contains(" | ") && lc.contains("fps")
}

/// Returns `(window_visible, presenting_caption_ready)` for the game's non-console window inside `pid`.
fn probe_game_window_readiness(pid: u32, require_fps_caption: bool) -> (bool, bool) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_STYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect,
        GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, WS_CAPTION,
    };

    struct ProbeState {
        pid: u32,
        require_fps_caption: bool,
        visible: bool,
        ready: bool,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `lparam` points to stack-pinned `ProbeState` for the synchronous `EnumWindows` call.
        let st = unsafe { &mut *(lparam as *mut ProbeState) };
        let mut wpid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut wpid) };
        if wpid != st.pid || unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut cls = [0u16; 64];
        let clen = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) }.max(0) as usize;
        let cls_name = String::from_utf16_lossy(&cls[..clen]);
        if matches!(cls_name.as_str(), "ConsoleWindowClass" | "VICTRY" | "IME" | "MSCTFIME UI") {
            return 1;
        }
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetWindowRect(hwnd, &mut rc) } == 0 {
            return 1;
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 320 || h < 200 {
            return 1;
        }
        st.visible = true;
        let mut title_buf = [0u16; 256];
        let tlen = unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) }.max(0) as usize;
        let title = String::from_utf16_lossy(&title_buf[..tlen]);
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        let borderless_applied = (style & WS_CAPTION) == 0;
        // Injecting into Extreme before the first swapchain Present freezes `sgaWindowClass` black on `Americas`.
        if is_caption_presenting(&title)
            || (!st.require_fps_caption && cls_name == "sgaWindowClass" && borderless_applied)
        {
            st.ready = true;
            return 0;
        }
        1
    }

    let mut st = ProbeState { pid, require_fps_caption, visible: false, ready: false };
    // SAFETY: `st` lives on the stack for the duration of synchronous `EnumWindows`.
    unsafe { EnumWindows(Some(visit), (&raw mut st) as isize) };
    (st.visible, st.ready)
}

/// Runs `CptnTrainer-Injector.exe <pid>` in the background after the game window + swapchain are ready.
/// When `tracked_pid` is `Some(slot)`, waits on the exact child PID spawned by `runner::spawn_game_session`
/// (`0` = pre-launch / `nv-profile` still running, `u32::MAX` = aborted/exited) so transient helper
/// invocations never trigger a false early abort.
pub fn inject_trainer_async(
    console: SharedConsole,
    injector_exe: PathBuf,
    target: String,
    delay_secs: u64,
    tracked_pid: Option<Arc<AtomicU32>>,
) {
    thread::spawn(move || {
        let require_fps_caption = target.to_ascii_lowercase().contains("extreme");
        let mut resolved_pid: Option<u32> = None;
        if delay_secs > 0 {
            console.push_line(format!(
                "CptnTrainer: ожидание готовности окна и рендера ({target})..."
            ));
            let started = std::time::Instant::now();
            let mut first_visible_at: Option<std::time::Instant> = None;
            let mut window_seen = false;
            loop {
                if let Some(ref slot) = tracked_pid {
                    let tracked = slot.load(Ordering::Acquire);
                    if tracked == u32::MAX {
                        console.push_line(
                            "CptnTrainer: процесс игры завершился до готовности окна — инъекция отменена.".into(),
                        );
                        return;
                    }
                    if tracked != 0 {
                        if !is_pid_alive(tracked) {
                            console.push_line(
                                "CptnTrainer: процесс игры завершился до готовности окна — инъекция отменена.".into(),
                            );
                            return;
                        }
                        resolved_pid = Some(tracked);
                    }
                } else {
                    match find_target_pid(&target) {
                        Some(pid) => {
                            resolved_pid = Some(pid);
                        }
                        None if resolved_pid.is_some() => {
                            console.push_line(
                                "CptnTrainer: процесс игры завершился до готовности окна — инъекция отменена.".into(),
                            );
                            return;
                        }
                        None => {}
                    }
                }

                if let Some(pid) = resolved_pid {
                    let (visible, caption_ready) = probe_game_window_readiness(pid, require_fps_caption);
                    let probe_ready = require_fps_caption && probe_victory_frames(pid) > 0;
                    if caption_ready || probe_ready {
                        window_seen = true;
                        // Brief settle so borderless swapchain present stabilizes before overlay creation.
                        thread::sleep(Duration::from_millis(1200));
                        break;
                    }
                    if visible {
                        window_seen = true;
                        let first = *first_visible_at.get_or_insert_with(std::time::Instant::now);
                        // On Darner/VIctory, allow a bounded fallback once the window has settled;
                        // on Extreme, never inject before the first swapchain Present (`caption_ready || probe_ready`)
                        // because early injection freezes `sgaWindowClass` black.
                        if !require_fps_caption && first.elapsed() >= Duration::from_secs(25) {
                            break;
                        }
                    }
                }
                if started.elapsed() >= Duration::from_secs(180) {
                    if !window_seen {
                        console.push_line(
                            "CptnTrainer: окно игры так и не появилось за 180 с — инъекция отменена во избежание зависания.".into(),
                        );
                    } else {
                        console.push_line(
                            "CptnTrainer: первый кадр рендера не появился за 180 с — автоинжект пропущен (нажмите «Внедрить в игру» позже).".into(),
                        );
                    }
                    return;
                }
                thread::sleep(Duration::from_millis(250));
            }
            if !window_seen {
                console.push_line(
                    "CptnTrainer: окно игры так и не появилось за 180 с — инъекция отменена во избежание зависания.".into(),
                );
                return;
            }
        } else {
            resolved_pid = find_target_pid(&target);
        }

        if let Some(pid) = resolved_pid
            && is_trainer_loaded_in_pid(pid)
        {
            console.push_line(format!(
                "CptnTrainer уже активен в процессе (PID {pid}). В игре нажмите F5 или RB + A."
            ));
            return;
        }

        let work_dir = injector_exe.parent().unwrap_or_else(|| Path::new("."));
        if let Err(e) = check_pe_magic(&injector_exe).and_then(|()| check_pe_magic(&work_dir.join(TRAINER_DLL_NAME))) {
            console.push_line(format!("CptnTrainer: ошибка проверки бинарников ({e})"));
            return;
        }

        let arg_target = resolved_pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| target.clone());
        let mut cmd = Command::new(&injector_exe);
        cmd.arg(&arg_target)
            .current_dir(work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        for stale in ["VICTORY_OVERLAY", "VICTORY_BORDERLESS", "VICTORY_MENU_OPEN", "VICTORY_FPS_CAP"] {
            cmd.env_remove(stale);
        }

        match cmd.spawn() {
            Ok(mut child) => {
                // Feed newline immediately so "Press Enter to close." exits cleanly without hanging.
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(b"\r\n");
                }
                match child.wait_with_output() {
                    Ok(out) => {
                        let combined = format!(
                            "{}\n{}",
                            String::from_utf8_lossy(&out.stdout),
                            String::from_utf8_lossy(&out.stderr)
                        );
                        for line in combined.lines() {
                            let tr = line.trim();
                            if !tr.is_empty() && !tr.eq_ignore_ascii_case("Press Enter to close.") {
                                console.push_line(format!("[CptnTrainer] {tr}"));
                            }
                        }
                        if out.status.success() {
                            console.push_line(
                                "CptnTrainer подключён! В игре нажмите F5 или RB + A на геймпаде.".to_owned(),
                            );
                        } else {
                            console.push_line(format!(
                                "CptnTrainer завершился с кодом {} (нажмите «Внедрить сейчас» после загрузки меню игры).",
                                out.status.code().unwrap_or(-1)
                            ));
                        }
                    }
                    Err(e) => {
                        console.push_line(format!("CptnTrainer: ошибка ожидания: {e}"));
                    }
                }
            }
            Err(e) => {
                console.push_line(format!(
                    "CptnTrainer: не удалось запустить {} ({e})",
                    injector_exe.display()
                ));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activates_inspects_and_safely_deactivates_trainer() {
        let root = std::env::temp_dir().join("gta6_launcher_trainer_test");
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src_cptn");
        let game = root.join("Game");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&game).unwrap();

        let mut pe = vec![0u8; 4096];
        pe[0] = b'M';
        pe[1] = b'Z';
        std::fs::write(src.join(INJECTOR_EXE_NAME), &pe).unwrap();
        std::fs::write(src.join(TRAINER_DLL_NAME), &pe).unwrap();

        let st0 = inspect_trainer(Some(&game), Some(&src));
        assert!(!st0.installed);
        assert_eq!(st0.source_dir.as_deref(), Some(src.as_path()));

        let install_dir = activate_trainer(&game, &src).unwrap();
        assert!(has_valid_trainer_pair(&install_dir));

        let st1 = inspect_trainer(Some(&game), Some(&src));
        assert!(st1.installed);
        assert!(st1.injector_sha256.is_some());
        assert!(st1.dll_sha256.is_some());

        deactivate_trainer(&game).unwrap();
        let st2 = inspect_trainer(Some(&game), Some(&src));
        assert!(!st2.installed);
        assert!(st2.disabled_backup);

        // Re-activating from disabled backup cleans `.disabled` and restores active install.
        let backup_src = st2.source_dir.clone().unwrap();
        assert!(backup_src.to_string_lossy().ends_with(TRAINER_DISABLED_DIR_NAME));
        activate_trainer(&game, &backup_src).unwrap();
        let st3 = inspect_trainer(Some(&game), Some(&src));
        assert!(st3.installed);
        assert!(!st3.disabled_backup);

        purge_trainer_completely(&game).unwrap();
        assert!(!game.join(TRAINER_DIR_NAME).exists());
        assert!(!game.join(TRAINER_DISABLED_DIR_NAME).exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extracts_embedded_trainer_without_external_folder() {
        let root = std::env::temp_dir().join("gta6_launcher_embedded_trainer_test");
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Game");
        std::fs::create_dir_all(&game).unwrap();

        let dir = activate_embedded_trainer(&game).unwrap();
        assert!(has_valid_trainer_pair(&dir));
        let st = inspect_trainer(Some(&game), None);
        assert!(st.installed);
        assert!(st.injector_bytes > 1_000_000);
        assert!(st.dll_bytes > 1_000_000);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_invalid_pids_cleanly() {
        assert!(!is_trainer_loaded_in_pid(0));
        assert!(!is_pid_alive(0));
        assert!(!is_pid_alive(u32::MAX));
        assert_eq!(probe_victory_frames(0), 0);
        assert_eq!(probe_victory_frames(u32::MAX), 0);
        assert_eq!(find_target_pid("0"), None);
        assert_eq!(find_target_pid("4242"), Some(4242));
        assert_eq!(find_target_pid("nonexistent_extreme_binary_999.exe"), None);
    }

    #[test]
    fn detects_presenting_caption_only_after_fps_appears() {
        assert!(!is_caption_presenting("Americas"));
        assert!(!is_caption_presenting("Extreme.exe"));
        assert!(is_caption_presenting("Americas | extreme by @lirika | 60 fps 16.7 ms/frame 14 draws/frame"));
    }
}
