use crate::detect::{CacheStats, darner_home};
use crate::hardware::HardwareSnapshot;
use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Strips ANSI CSI (`ESC [ ...`) and 2-byte ESC sequences so console output stays readable in `debug.log` and UI.
pub fn strip_ansi(input: &str) -> Cow<'_, str> {
    if !input.as_bytes().contains(&0x1b) {
        return Cow::Borrowed(input);
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut copy_from = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            out.push_str(&input[copy_from..i]);
            i += 1;
            if i < bytes.len() && bytes[i] == b'[' {
                i += 1;
                while i < bytes.len() && !(0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
            } else if i < bytes.len() {
                i += 1;
            }
            copy_from = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&input[copy_from..]);
    Cow::Owned(out)
}

/// Resolves `debug.log` next to `LauncherGTAVI.exe` if writable, else in `%LOCALAPPDATA%\darner\debug.log`.
pub fn resolve_debug_log_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let probe = dir.join(".debug_write_probe");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return dir.join("debug.log");
        }
    }
    darner_home().join("debug.log")
}

struct DebugLogInner {
    enabled: bool,
    path: PathBuf,
    file: Option<File>,
    started: Instant,
}

#[derive(Clone)]
pub struct DebugLogger {
    inner: Arc<Mutex<DebugLogInner>>,
}

impl DebugLogger {
    /// Creates the logger; when `enabled == true`, clears/truncates previous `debug.log` cleanly.
    pub fn init(path: PathBuf, enabled: bool, version: &str) -> Self {
        let mut inner = DebugLogInner {
            enabled,
            path,
            file: None,
            started: Instant::now(),
        };
        if enabled {
            inner.open_fresh(version);
        }
        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).path.clone()
    }

    pub fn set_enabled(&self, enabled: bool, version: &str) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.enabled == enabled {
            return;
        }
        g.enabled = enabled;
        if enabled {
            if g.file.is_none() {
                g.open_append(version);
            }
            g.write_raw("INFO", "debug.log включён пользователем в настройках");
        } else {
            g.write_raw("INFO", "debug.log отключён пользователем в настройках");
            g.file = None;
        }
    }

    pub fn info(&self, msg: &str) {
        self.write_line("INFO", msg);
    }

    pub fn warn(&self, msg: &str) {
        self.write_line("WARN", msg);
    }

    pub fn error(&self, msg: &str) {
        self.write_line("ERROR", msg);
    }

    pub fn game_output(&self, line: &str) {
        self.write_line("GAME", line);
    }

    pub fn log_hardware(&self, hw: &HardwareSnapshot, cache: &CacheStats, game_dir: Option<&Path>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !g.enabled {
            return;
        }
        g.write_raw("HW", "=== Конфигурация ПК и состояние кэша ===");
        g.write_raw("HW", &format!("CPU: {} ({}C / {}T)", hw.cpu_brand, hw.physical_cores, hw.logical_threads));
        g.write_raw(
            "HW",
            &format!("GPU: {} ({:?}, {:.2} ГБ VRAM)", hw.gpu_name, hw.gpu_vendor, hw.gpu_vram_gb),
        );
        g.write_raw(
            "HW",
            &format!(
                "RAM: {:.2}/{:.2} ГБ (свободно {:.2} ГБ) | Swap: {:.2}/{:.2} ГБ | Админ: {}",
                hw.ram_used_gb, hw.ram_total_gb, hw.ram_free_gb, hw.swap_used_gb, hw.swap_total_gb, hw.is_admin
            ),
        );
        let game_drive = hw
            .game_drive_free_gb
            .map(|gb| format!("{gb:.1} ГБ"))
            .unwrap_or_else(|| "—".to_owned());
        g.write_raw(
            "HW",
            &format!(
                "Путь игры: {} | Диск C свободен: {:.1} ГБ | Игровой диск: {}",
                game_dir.map(|p| p.display().to_string()).unwrap_or_else(|| "<не задан>".into()),
                hw.c_drive_free_gb.unwrap_or(0.0),
                game_drive,
            ),
        );
        g.write_raw(
            "HW",
            &format!(
                "Кэш: shaders={} ({:.1} МБ) | lib={:.1} МБ | warmed={} | DLSS={} FSR={} | логов={}",
                cache.shader_files,
                cache.shader_bytes as f64 / (1024.0 * 1024.0),
                cache.library_bytes as f64 / (1024.0 * 1024.0),
                cache.current_exe_warmed,
                cache.dlss_ready,
                cache.fsr_ready,
                cache.log_count
            ),
        );
    }

    fn write_line(&self, level: &str, msg: &str) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.enabled {
            g.write_raw(level, msg);
        }
    }
}

impl DebugLogInner {
    fn open_fresh(&mut self, version: &str) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(file) = File::create(&self.path) {
            self.file = Some(file);
            self.write_raw("BOOT", &format!("LauncherGTAVI {version} by @uslirika — журнал очищен при запуске"));
        }
    }

    fn open_append(&mut self, version: &str) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&self.path) {
            self.file = Some(file);
            self.write_raw("BOOT", &format!("LauncherGTAVI {version} — запись возобновлена"));
        }
    }

    fn write_raw(&mut self, level: &str, msg: &str) {
        let Some(ref mut f) = self.file else {
            return;
        };
        let elapsed = self.started.elapsed();
        let secs = elapsed.as_secs();
        let ms = elapsed.subsec_millis();
        let clean = strip_ansi(msg);
        let _ = writeln!(f, "[+{secs:>4}.{ms:03}s] [{level:<5}] {clean}");
        let _ = f.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_csi_colors_and_keeps_utf8() {
        let raw = "\x1b[2m2026-12-04T16:06:45Z\x1b[0m \x1b[32m INFO\x1b[0m Тест игры: ОК";
        assert_eq!(strip_ansi(raw).as_ref(), "2026-12-04T16:06:45Z  INFO Тест игры: ОК");
        assert!(matches!(strip_ansi("plain text"), Cow::Borrowed(_)));
    }

    #[test]
    fn truncates_on_init_and_respects_disable() {
        let path = std::env::temp_dir().join("extreme_launcher_debug_log_test.log");
        std::fs::write(&path, "OLD_STALE_DATA\n").unwrap();

        let logger = DebugLogger::init(path.clone(), true, "v1.0.0");
        logger.info("hello_world");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(!content.contains("OLD_STALE_DATA"));
        assert!(content.contains("hello_world"));

        logger.set_enabled(false, "v1.0.0");
        logger.error("should_not_appear");
        let after_disable = std::fs::read_to_string(&path).unwrap();
        assert!(!after_disable.contains("should_not_appear"));
        let _ = std::fs::remove_file(&path);
    }
}
