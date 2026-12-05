use crate::debug_log::DebugLogger;
use serde::Deserialize;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Developer-controlled GitHub repository (`owner/repo`). Cannot be altered by end users in UI.
pub const OTA_GITHUB_REPO: &str = match option_env!("EXTREME_OTA_REPO") {
    Some(r) => r,
    None => "fktrctqg2017-eng/LauncherVI",
};

#[derive(Clone, Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Clone, Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// Optional remote control file uploaded by developer as `ota-control.json` in a GitHub Release.
#[derive(Clone, Debug, Deserialize)]
pub struct OtaRemoteControl {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub notice: Option<String>,
    #[serde(default)]
    pub min_version: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug)]
pub struct AvailableUpdate {
    pub version: String,
    pub download_url: String,
    pub asset_name: String,
    pub asset_size: u64,
    pub notes: String,
    pub developer_notice: Option<String>,
    pub force_recommended: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    ApplyingRestart,
    Failed,
}

#[derive(Clone, Debug, Default)]
pub struct UpdaterSnapshot {
    pub phase: UpdatePhase,
    pub message: String,
    pub available: Option<AvailableUpdate>,
    pub developer_notice: Option<String>,
}

#[derive(Clone, Default)]
pub struct SharedUpdater {
    inner: Arc<Mutex<UpdaterSnapshot>>,
}

impl SharedUpdater {
    pub fn snapshot(&self) -> UpdaterSnapshot {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.inner.lock().unwrap_or_else(|e| e.into_inner()).phase,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::ApplyingRestart
        )
    }

    pub fn check_async(&self, logger: DebugLogger, silent_if_offline: bool) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(g.phase, UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::ApplyingRestart) {
                return;
            }
            g.phase = UpdatePhase::Checking;
            g.message = "Проверка обновлений на GitHub...".to_owned();
        }

        let state = self.inner.clone();
        thread::spawn(move || {
            logger.info(&format!("OTA: проверка релизов github.com/{OTA_GITHUB_REPO} (текущая v{APP_VERSION})"));
            match fetch_latest_release() {
                Ok(outcome) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    match outcome {
                        ReleaseCheckOutcome::UpToDate { notice } => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = notice;
                            g.message = format!("Установлена актуальная версия v{APP_VERSION}");
                            logger.info(&g.message);
                        }
                        ReleaseCheckOutcome::UpdateAvailable(upd) => {
                            g.developer_notice = upd.developer_notice.clone();
                            g.message = format!("Доступно обновление v{} (текущая v{APP_VERSION})", upd.version);
                            logger.info(&g.message);
                            g.available = Some(upd);
                            g.phase = UpdatePhase::Available;
                        }
                        ReleaseCheckOutcome::DisabledByDeveloper { notice } => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = notice;
                            g.message = "OTA отключено разработчиком в удалённой конфигурации".to_owned();
                            logger.info(&g.message);
                        }
                        ReleaseCheckOutcome::NoReleasesYet => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = None;
                            g.message = format!("Репозиторий {OTA_GITHUB_REPO} подключён (релизов пока нет)");
                            logger.info(&g.message);
                        }
                    }
                }
                Err(err) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    if silent_if_offline {
                        g.phase = UpdatePhase::Idle;
                        g.message.clear();
                    } else {
                        g.phase = UpdatePhase::Failed;
                        g.message = format!("Не удалось проверить обновления: {err}");
                    }
                    logger.warn(&format!("OTA check error: {err}"));
                }
            }
        });
    }

    pub fn download_and_install_async(&self, logger: DebugLogger) {
        let Some(upd) = self.inner.lock().unwrap_or_else(|e| e.into_inner()).available.clone() else {
            return;
        };
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(g.phase, UpdatePhase::Downloading | UpdatePhase::ApplyingRestart) {
                return;
            }
            g.phase = UpdatePhase::Downloading;
            g.message = format!("Скачивание {} ({:.1} МБ)...", upd.asset_name, upd.asset_size as f64 / (1024.0 * 1024.0));
        }

        let state = self.inner.clone();
        thread::spawn(move || {
            logger.info(&format!("OTA: загрузка {}", upd.download_url));
            match perform_self_update(&upd) {
                Ok(()) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.phase = UpdatePhase::ApplyingRestart;
                    g.message = "Обновление загружено — перезапуск лаунчера...".to_owned();
                    logger.info("OTA: бинарник проверен, запускается перезапуск с заменой exe");
                }
                Err(err) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.phase = UpdatePhase::Available;
                    g.message = format!("Ошибка загрузки обновления: {err}");
                    logger.error(&format!("OTA download failed: {err}"));
                }
            }
        });
    }
}

enum ReleaseCheckOutcome {
    UpToDate { notice: Option<String> },
    UpdateAvailable(AvailableUpdate),
    DisabledByDeveloper { notice: Option<String> },
    NoReleasesYet,
}

fn fetch_latest_release() -> Result<ReleaseCheckOutcome, String> {
    let url = format!("https://api.github.com/repos/{OTA_GITHUB_REPO}/releases/latest");
    fetch_release_from_api_url(&url, APP_VERSION)
}

fn fetch_release_from_api_url(url: &str, current_version: &str) -> Result<ReleaseCheckOutcome, String> {
    let json_text = match http_get_text(url) {
        Ok(txt) => txt,
        Err(e) if e.contains("404") => return Ok(ReleaseCheckOutcome::NoReleasesYet),
        Err(e) => return Err(e),
    };
    let release: GitHubRelease = serde_json::from_str(&json_text).map_err(|e| format!("JSON релизов: {e}"))?;
    if release.draft {
        return Ok(ReleaseCheckOutcome::UpToDate { notice: None });
    }

    // Optional remote control file uploaded alongside release assets on GitHub
    let mut ctrl = OtaRemoteControl {
        enabled: true,
        notice: None,
        min_version: None,
    };
    if let Some(ctrl_asset) = release.assets.iter().find(|a| a.name.eq_ignore_ascii_case("ota-control.json"))
        && let Ok(ctrl_raw) = http_get_text(&ctrl_asset.browser_download_url)
        && let Ok(parsed) = serde_json::from_str::<OtaRemoteControl>(&ctrl_raw)
    {
        ctrl = parsed;
    }

    if !ctrl.enabled {
        return Ok(ReleaseCheckOutcome::DisabledByDeveloper { notice: ctrl.notice });
    }

    let remote_ver = release.tag_name.trim_start_matches(['v', 'V']).trim().to_owned();
    if !is_newer_version(&remote_ver, current_version) {
        return Ok(ReleaseCheckOutcome::UpToDate { notice: ctrl.notice });
    }

    let exe_asset = pick_exe_asset(&release.assets)
        .ok_or_else(|| "В релизе GitHub не найден .exe файл".to_owned())?;

    let force_recommended = ctrl
        .min_version
        .as_deref()
        .is_some_and(|min_v| is_newer_version(min_v, current_version));

    Ok(ReleaseCheckOutcome::UpdateAvailable(AvailableUpdate {
        version: remote_ver,
        download_url: exe_asset.browser_download_url.clone(),
        asset_name: exe_asset.name.clone(),
        asset_size: exe_asset.size,
        notes: release.body.unwrap_or_default().trim().to_owned(),
        developer_notice: ctrl.notice,
        force_recommended,
    }))
}

fn pick_exe_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("LauncherGTAVI.exe"))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
}

fn http_get_text(url: &str) -> Result<String, String> {
    let out = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "6",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: LauncherGTAVI-OTA/1.0",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            format!("HTTP код {}", out.status.code().unwrap_or(-1))
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn http_download_file(url: &str, dest: &Path) -> Result<(), String> {
    let status = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "10",
            "--max-time",
            "180",
            "-H",
            "User-Agent: LauncherGTAVI-OTA/1.0",
            "-o",
        ])
        .arg(dest)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("curl.exe download: {e}"))?;

    if !status.success() {
        return Err(format!("Ошибка загрузки (код {})", status.code().unwrap_or(-1)));
    }
    Ok(())
}

fn verify_pe_executable(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("stat: {e}"))?;
    if meta.len() < 256 * 1024 {
        return Err("Скачанный файл слишком мал или повреждён".into());
    }
    let mut f = std::fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).map_err(|e| format!("read header: {e}"))?;
    if &magic != b"MZ" {
        return Err("Файл не является исполняемым PE-модулем Windows".into());
    }
    Ok(())
}

fn perform_self_update(upd: &AvailableUpdate) -> Result<(), String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let tmp_exe = cur_exe.with_extension("exe.ota_tmp");
    let _ = std::fs::remove_file(&tmp_exe);

    http_download_file(&upd.download_url, &tmp_exe)?;
    if let Err(e) = verify_pe_executable(&tmp_exe) {
        let _ = std::fs::remove_file(&tmp_exe);
        return Err(e);
    }

    spawn_replace_and_restart(&cur_exe, &tmp_exe)?;
    Ok(())
}

fn spawn_replace_and_restart(cur_exe: &Path, tmp_exe: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let bat_path: PathBuf = std::env::temp_dir().join(format!("launchergtavi_ota_{pid}.cmd"));
    let bak_exe = cur_exe.with_extension("exe.bak");
    let script = format!(
        "@echo off\r\n\
         chcp 65001 >nul\r\n\
         set /a tries=0\r\n\
         :wait\r\n\
         set /a tries+=1\r\n\
         tasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul\r\n\
         if not errorlevel 1 (\r\n\
             if %tries% GEQ 30 goto swap\r\n\
             ping -n 2 127.0.0.1 >nul\r\n\
             goto wait\r\n\
         )\r\n\
         :swap\r\n\
         move /y \"{cur}\" \"{bak}\" >nul 2>&1\r\n\
         move /y \"{tmp}\" \"{cur}\" >nul 2>&1\r\n\
         if exist \"{tmp}\" (\r\n\
             ping -n 2 127.0.0.1 >nul\r\n\
             move /y \"{cur}\" \"{bak}\" >nul 2>&1\r\n\
             move /y \"{tmp}\" \"{cur}\" >nul 2>&1\r\n\
         )\r\n\
         if exist \"{cur}\" start \"\" \"{cur}\"\r\n\
         del \"%~f0\" >nul 2>&1\r\n",
        pid = pid,
        cur = cur_exe.display(),
        bak = bak_exe.display(),
        tmp = tmp_exe.display(),
    );
    std::fs::write(&bat_path, script).map_err(|e| format!("write updater script: {e}"))?;

    Command::new("cmd.exe")
        .args(["/c", &bat_path.display().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("spawn updater: {e}"))?;

    Ok(())
}

/// Compares dot-separated numeric versions (ignores leading `v` and trailing `-beta` tags).
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("");
        core.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect()
    };
    let mut r = parse(remote);
    let mut c = parse(current);
    let len = r.len().max(c.len());
    r.resize(len, 0);
    c.resize(len, 0);
    r > c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_minor_bumps() {
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(is_newer_version("v1.10.0", "1.2.9"));
        assert!(is_newer_version("2.0", "1.9.9"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.9", "1.0.0"));
    }

    #[test]
    fn parses_github_release_and_prefers_launcher_gtavi_asset() {
        let json = r#"{
            "tag_name": "v1.2.0",
            "draft": false,
            "body": "Оптимизация под новые GPU",
            "assets": [
                {"name": "checksums.txt", "browser_download_url": "https://example.com/c.txt", "size": 120},
                {"name": "OtherTool.exe", "browser_download_url": "https://example.com/other.exe", "size": 500000},
                {"name": "LauncherGTAVI.exe", "browser_download_url": "https://example.com/LauncherGTAVI.exe", "size": 9200000}
            ]
        }"#;
        let rel: GitHubRelease = serde_json::from_str(json).unwrap();
        let asset = pick_exe_asset(&rel.assets).unwrap();
        assert_eq!(asset.name, "LauncherGTAVI.exe");
    }

    #[test]
    fn rejects_non_pe_download_file() {
        let tmp = std::env::temp_dir().join("ota_bad_pe_test.exe");
        std::fs::write(&tmp, vec![b'H'; 300 * 1024]).unwrap();
        assert!(verify_pe_executable(&tmp).is_err());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn ota_http_download_and_pe_verification_end_to_end() {
        use std::io::Write;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let srv_base = base.clone();

        let srv = thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 1024];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&req_buf[..n]);
                if req.starts_with("GET /releases/latest") {
                    let body = format!(
                        r#"{{"tag_name":"v1.0.1","draft":false,"body":"Тестовый патч","assets":[{{"name":"ota-control.json","browser_download_url":"{srv_base}/ota-control.json","size":60}},{{"name":"LauncherGTAVI.exe","browser_download_url":"{srv_base}/LauncherGTAVI.exe","size":307200}}]}}"#
                    );
                    let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.starts_with("GET /ota-control.json") {
                    let body = r#"{"enabled":true,"notice":"Патч v1.0.1 готов","min_version":"1.0.1"}"#;
                    let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    let mut pe = vec![0u8; 300 * 1024];
                    pe[0] = b'M';
                    pe[1] = b'Z';
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", pe.len());
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&pe);
                }
            }
        });

        let outcome = fetch_release_from_api_url(&format!("{base}/releases/latest"), "1.0.0").unwrap();
        let ReleaseCheckOutcome::UpdateAvailable(upd) = outcome else {
            panic!("expected UpdateAvailable");
        };
        assert_eq!(upd.version, "1.0.1");
        assert!(upd.force_recommended);
        assert_eq!(upd.developer_notice.as_deref(), Some("Патч v1.0.1 готов"));

        let dl_path = std::env::temp_dir().join("ota_e2e_valid_pe_test.exe");
        http_download_file(&upd.download_url, &dl_path).unwrap();
        verify_pe_executable(&dl_path).unwrap();
        let _ = std::fs::remove_file(&dl_path);
        let _ = srv.join();
    }
}
