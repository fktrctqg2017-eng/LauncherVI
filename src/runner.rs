use crate::debug_log::{DebugLogger, strip_ansi};
use crate::hardware::{self, HardwareSnapshot};
use crate::optimizers::{self, OptimizerAction};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Decodes a single line from a child process, trying UTF-8 first and falling back to Windows OEM CP (e.g. CP866).
fn decode_console_bytes(raw: &[u8]) -> String {
    let trimmed = raw.strip_suffix(b"\n").unwrap_or(raw);
    let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
    if let Ok(utf8) = std::str::from_utf8(trimmed) {
        return utf8.to_owned();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};
        if !trimmed.is_empty()
            && let Ok(src_len) = i32::try_from(trimmed.len())
        {
            // SAFETY: querying length and decoding into pre-allocated UTF-16 buffer of that exact size.
            unsafe {
                let wlen = MultiByteToWideChar(CP_OEMCP, 0, trimmed.as_ptr(), src_len, std::ptr::null_mut(), 0);
                if wlen > 0 {
                    let mut wide = vec![0u16; wlen as usize];
                    let written = MultiByteToWideChar(CP_OEMCP, 0, trimmed.as_ptr(), src_len, wide.as_mut_ptr(), wlen);
                    if written > 0 {
                        return String::from_utf16_lossy(&wide[..written as usize]);
                    }
                }
            }
        }
    }
    String::from_utf8_lossy(trimmed).into_owned()
}

fn spawn_pipe_reader<R: Read + Send + 'static>(pipe: Option<R>, console: SharedConsole) -> Option<thread::JoinHandle<()>> {
    pipe.map(|stream| {
        thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut buf = Vec::with_capacity(512);
            while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
                console.push_line(decode_console_bytes(&buf));
                buf.clear();
            }
        })
    })
}

fn push_output_lines(console: &SharedConsole, bytes: &[u8]) {
    for line in bytes.split(|&b| b == b'\n') {
        let decoded = decode_console_bytes(line);
        if !decoded.trim().is_empty() {
            console.push_line(decoded);
        }
    }
}

#[derive(Clone, Debug)]
pub struct TaskOutput {
    pub running: bool,
    pub title: String,
    pub exit_code: Option<i32>,
    pub lines: VecDeque<String>,
}

impl Default for TaskOutput {
    fn default() -> Self {
        Self {
            running: false,
            title: String::new(),
            exit_code: None,
            lines: VecDeque::with_capacity(600),
        }
    }
}

#[derive(Clone, Default)]
pub struct SharedConsole {
    inner: Arc<Mutex<TaskOutput>>,
    logger: Option<DebugLogger>,
}

impl SharedConsole {
    pub fn with_logger(logger: DebugLogger) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TaskOutput::default())),
            logger: Some(logger),
        }
    }

    pub fn snapshot(&self) -> TaskOutput {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).running
    }

    pub fn push_line(&self, line: String) {
        let clean = strip_ansi(&line).into_owned();
        if let Some(ref l) = self.logger {
            l.game_output(&clean);
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.lines.len() >= 600 {
            g.lines.pop_front();
        }
        g.lines.push_back(clean);
    }

    pub fn start_task(&self, title: &str) {
        if let Some(ref l) = self.logger {
            l.info(&format!("Старт задачи: {title}"));
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.running = true;
        g.title = title.to_owned();
        g.exit_code = None;
        g.lines.clear();
        g.lines.push_back(format!(">>> {title}"));
    }

    pub fn finish_task(&self, code: Option<i32>, msg: Option<String>) {
        if let Some(ref l) = self.logger {
            let txt = msg.as_deref().unwrap_or("завершено");
            if code.unwrap_or(-1) == 0 {
                l.info(txt);
            } else {
                l.warn(txt);
            }
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.running = false;
        g.exit_code = code;
        if let Some(m) = msg {
            if g.lines.len() >= 600 {
                g.lines.pop_front();
            }
            g.lines.push_back(m);
        }
    }
}

/// Runs a synchronous CLI subcommand of `darner.exe` or a PowerShell script and streams output to `console`.
pub fn spawn_logged_command(
    console: SharedConsole,
    title: String,
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    envs: Vec<(String, String)>,
    hidden: bool,
) {
    console.start_task(&title);
    if let Some(ref l) = console.logger {
        l.info(&format!("Команда: {} {}", program.display(), args.join(" ")));
    }
    thread::spawn(move || {
        let mut cmd = Command::new(&program);
        cmd.args(&args)
            .current_dir(&cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        if hidden {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                let t_out = spawn_pipe_reader(child.stdout.take(), console.clone());
                let t_err = spawn_pipe_reader(child.stderr.take(), console.clone());
                let status = child.wait();
                if let Some(h) = t_out { let _ = h.join(); }
                if let Some(h) = t_err { let _ = h.join(); }
                let code = status.as_ref().ok().and_then(|s| s.code());
                let summary = match status {
                    Ok(s) => format!("<<< Завершено (код {})", s.code().unwrap_or(-1)),
                    Err(e) => format!("<<< Ошибка ожидания процесса: {e}"),
                };
                console.finish_task(code, Some(summary));
            }
            Err(e) => {
                let msg = format!("<<< Не удалось запустить {}: {e}", program.display());
                console.finish_task(Some(-1), Some(msg));
            }
        }
    });
}

/// Launches the game cleanly in the background with high-resolution timer & optional Deep Session Optimization.
/// Returns a shared atomic game PID (`0` = preparing/not spawned yet, `u32::MAX` = failed/exited, `>0` = live child PID).
#[allow(clippy::too_many_arguments)]
pub fn spawn_game_session(
    console: SharedConsole,
    engine_exe: PathBuf,
    game_dir: PathBuf,
    play_args: Vec<String>,
    envs: Vec<(String, String)>,
    optimize_dir: Option<PathBuf>,
    deep_optimize: bool,
    apply_nv_profile: bool,
    hw: HardwareSnapshot,
) -> Arc<AtomicU32> {
    let exe_name = engine_exe.file_name().and_then(|n| n.to_str()).unwrap_or("Extreme.exe");
    let is_extreme = exe_name.eq_ignore_ascii_case("extreme.exe") || exe_name.eq_ignore_ascii_case("larp.exe");
    let display_engine = if is_extreme {
        "Extreme (@lirika)"
    } else if exe_name.eq_ignore_ascii_case("darner.exe") || exe_name.eq_ignore_ascii_case("extremeutility.exe") {
        "ExtremeUtility"
    } else {
        exe_name
    };
    let sub = play_args.first().map(String::as_str).unwrap_or("play");
    let title = format!("Запуск {} ({})", display_engine, sub);
    console.start_task(&title);
    if let Some(ref l) = console.logger {
        l.info(&format!("Старт игровой сессии: {} (deep_optimize={deep_optimize}, nv_profile={apply_nv_profile})", engine_exe.display()));
    }
    let game_pid = Arc::new(AtomicU32::new(0));
    let pid_slot = Arc::clone(&game_pid);
    thread::spawn(move || {
        if apply_nv_profile {
            let mut nv_cmd = Command::new(&engine_exe);
            nv_cmd.arg("nv-profile");
            if is_extreme {
                nv_cmd.args(["--mb", "2048"]);
            }
            let _ = nv_cmd
                .current_dir(&game_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
        // Apply Session Boost: prefer local Optimize_System.ps1 if present, else use built-in universal optimizer.
        let mut used_disk_opt = false;
        let mut used_builtin_opt = false;
        if deep_optimize {
            let trimmed = hardware::trim_background_memory();
            if trimmed > 0 {
                console.push_line(format!("Встроенный Extreme Boost: сжата память ({trimmed} процессов), таймер 1 мс, высокий приоритет."));
            }
            let disk_script = optimize_dir.as_ref().map(|d| d.join("Optimize_System.ps1")).filter(|p| p.is_file());
            if let Some(opt_script) = disk_script {
                console.push_line("Применение Optimize_System.ps1 -SessionMode...".into());
                if let Ok(out) = Command::new("powershell.exe")
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&opt_script)
                    .arg("-SessionMode")
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    used_disk_opt = true;
                    push_output_lines(&console, &out.stdout);
                }
            } else if let Ok((prog, args, cwd)) = optimizers::build_optimizer_command(
                OptimizerAction::SessionOptimize,
                Some(&game_dir),
                &hw,
            ) {
                console.push_line("Применение встроенного ExtremeUtility Session Optimizer...".into());
                if let Ok(out) = Command::new(prog)
                    .args(&args)
                    .current_dir(&cwd)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    used_builtin_opt = true;
                    push_output_lines(&console, &out.stdout);
                }
            }
        }

        // Enable 1 ms multimedia timer for the launch monitor duration (auto-paired endPeriod on exit).
        // SAFETY: winmm timeBeginPeriod/timeEndPeriod with constant 1 ms period is balanced below.
        unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) };

        console.push_line(format!("Команда: {} {}", engine_exe.display(), play_args.join(" ")));
        let mut cmd = Command::new(&engine_exe);
        cmd.args(&play_args)
            .current_dir(&game_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        // Strip legacy global VIctory env vars so stale system settings (e.g. VICTORY_OVERLAY=0)
        // never suppress or desync CptnTrainer / Extreme.exe unless explicitly requested in `envs`.
        for stale in ["VICTORY_OVERLAY", "VICTORY_BORDERLESS", "VICTORY_MENU_OPEN", "VICTORY_FPS_CAP"] {
            cmd.env_remove(stale);
        }
        if !envs.is_empty() {
            cmd.envs(envs);
        }

        let result = match cmd.spawn() {
            Ok(mut child) => {
                pid_slot.store(child.id(), Ordering::Release);
                if deep_optimize {
                    // Use ABOVE_NORMAL rather than HIGH so D3D shader compiler threads do not preempt OS/pagefile I/O.
                    // SAFETY: child.as_raw_handle() is a live Windows process handle until child.wait() consumes it.
                    unsafe {
                        windows_sys::Win32::System::Threading::SetPriorityClass(
                            child.as_raw_handle() as _,
                            windows_sys::Win32::System::Threading::ABOVE_NORMAL_PRIORITY_CLASS,
                        );
                    }
                }
                let t_out = spawn_pipe_reader(child.stdout.take(), console.clone());
                let t_err = spawn_pipe_reader(child.stderr.take(), console.clone());
                let status = child.wait();
                pid_slot.store(u32::MAX, Ordering::Release);
                if let Some(h) = t_out { let _ = h.join(); }
                if let Some(h) = t_err { let _ = h.join(); }
                status
            }
            Err(e) => {
                pid_slot.store(u32::MAX, Ordering::Release);
                // SAFETY: paired with timeBeginPeriod(1) above.
                unsafe { windows_sys::Win32::Media::timeEndPeriod(1) };
                console.finish_task(Some(-1), Some(format!("<<< Ошибка запуска: {e}")));
                return;
            }
        };

        // SAFETY: paired with timeBeginPeriod(1) above.
        unsafe { windows_sys::Win32::Media::timeEndPeriod(1) };

        if used_disk_opt
            && let Some(opt_dir) = optimize_dir.as_ref()
        {
            let restore_script = opt_dir.join("Restore_System.ps1");
            if restore_script.is_file() {
                console.push_line("Восстановление служб и питания Windows (Restore_System.ps1)...".into());
                let _ = Command::new("powershell.exe")
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&restore_script)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            }
        } else if used_builtin_opt
            && let Ok((prog, args, cwd)) = optimizers::build_optimizer_command(
                OptimizerAction::SessionRestore,
                None,
                &HardwareSnapshot::default(),
            )
        {
            console.push_line("Восстановление служб Windows (Extreme Session Restore)...".into());
            let _ = Command::new(prog)
                .args(&args)
                .current_dir(&cwd)
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }

        let code = result.as_ref().ok().and_then(|s| s.code());
        if code.is_some_and(|c| c != 0) {
            let crash_log = crate::detect::darner_home().join(r"data\7952987A\crashes.log");
            if let Ok(raw) = std::fs::read_to_string(&crash_log) {
                let tail: Vec<&str> = raw.lines().rev().take(14).collect();
                if !tail.is_empty() {
                    console.push_line("=== Подробности из crashes.log (последний сбой) ===".into());
                    for line in tail.into_iter().rev() {
                        console.push_line(format!("  {line}"));
                    }
                }
            }
        }
        let summary = match result {
            Ok(s) => format!("<<< Сессия завершена (код {})", s.code().unwrap_or(0)),
            Err(e) => format!("<<< Ошибка: {e}"),
        };
        console.finish_task(code, Some(summary));
    });
    game_pid
}

pub fn open_in_explorer(path: &Path) {
    let target = if path.exists() {
        path
    } else {
        path.parent().unwrap_or(Path::new("."))
    };
    let _ = Command::new("explorer.exe").arg(target).spawn();
}

/// Opens a URL in the user's default browser via Windows ShellExecuteW.
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = url.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are NUL-terminated for the duration of ShellExecuteW.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
