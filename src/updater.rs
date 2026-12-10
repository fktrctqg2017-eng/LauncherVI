use crate::debug_log::DebugLogger;
use serde::{Deserialize, Serialize};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OtaChannel {
    #[default]
    Stable,
    Beta,
}

impl OtaChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Стабильные (Stable)",
            Self::Beta => "Beta и тесты",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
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
    #[serde(default)]
    pub sha256: Option<String>,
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
    pub expected_sha256: Option<String>,
    pub is_prerelease: bool,
}

#[derive(Clone, Debug)]
pub struct AvailableKernelUpdate {
    pub version: String,
    pub zip_url: String,
    pub zip_name: String,
    pub zip_size: u64,
    pub expected_zip_sha256: Option<String>,
    pub expected_extreme_sha256: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum KernelUpdatePhase {
    #[default]
    Idle,
    Available,
    Downloading,
    Installed,
    Failed,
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
    pub kernel_phase: KernelUpdatePhase,
    pub kernel_message: String,
    pub kernel_available: Option<AvailableKernelUpdate>,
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
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        matches!(
            g.phase,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::ApplyingRestart
        ) || matches!(g.kernel_phase, KernelUpdatePhase::Downloading)
    }

    pub fn check_async(
        &self,
        channel: OtaChannel,
        game_dir: Option<PathBuf>,
        logger: DebugLogger,
        silent_if_offline: bool,
    ) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(g.phase, UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::ApplyingRestart) {
                return;
            }
            g.phase = UpdatePhase::Checking;
            g.message = format!("Проверка обновлений ({})...", channel.label());
        }

        let state = self.inner.clone();
        thread::spawn(move || {
            let local_extreme_sha = game_dir
                .as_deref()
                .map(|d| d.join("Extreme.exe"))
                .filter(|p| p.is_file())
                .and_then(|p| crate::security::sha256_file_hex(&p));
            logger.info(&format!(
                "OTA: проверка релизов github.com/{OTA_GITHUB_REPO} [канал: {}] (текущая v{APP_VERSION})",
                channel.label()
            ));
            let apply_kernel = |g: &mut UpdaterSnapshot, kernel: Option<AvailableKernelUpdate>| {
                if matches!(g.kernel_phase, KernelUpdatePhase::Downloading) {
                    return;
                }
                match kernel {
                    Some(k) => {
                        let up_to_date = local_extreme_sha.as_deref().is_some_and(|local| {
                            k.expected_extreme_sha256
                                .as_deref()
                                .is_some_and(|remote| local.eq_ignore_ascii_case(remote.trim()))
                        });
                        if up_to_date {
                            g.kernel_available = None;
                            g.kernel_phase = KernelUpdatePhase::Idle;
                            g.kernel_message = format!("Ядро Extreme.exe актуально (v{})", k.version);
                        } else {
                            g.kernel_message = format!(
                                "Доступно ядро v{} ({}, {:.1} МБ)",
                                k.version,
                                k.zip_name,
                                k.zip_size as f64 / (1024.0 * 1024.0)
                            );
                            g.kernel_available = Some(k);
                            g.kernel_phase = KernelUpdatePhase::Available;
                        }
                    }
                    None => {
                        g.kernel_available = None;
                        g.kernel_phase = KernelUpdatePhase::Idle;
                        g.kernel_message.clear();
                    }
                }
            };
            match fetch_latest_release(channel) {
                Ok(outcome) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    match outcome {
                        ReleaseCheckOutcome::UpToDate { notice, kernel } => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = notice;
                            g.message = format!("Установлена актуальная версия v{APP_VERSION}");
                            apply_kernel(&mut g, kernel);
                            logger.info(&g.message);
                        }
                        ReleaseCheckOutcome::UpdateAvailable(upd, kernel) => {
                            g.developer_notice = upd.developer_notice.clone();
                            g.message = format!("Доступно обновление v{} (текущая v{APP_VERSION})", upd.version);
                            logger.info(&g.message);
                            g.available = Some(*upd);
                            g.phase = UpdatePhase::Available;
                            apply_kernel(&mut g, kernel);
                        }
                        ReleaseCheckOutcome::DisabledByDeveloper { notice } => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = notice;
                            g.message = "OTA отключено разработчиком в удалённой конфигурации".to_owned();
                            apply_kernel(&mut g, None);
                            logger.info(&g.message);
                        }
                        ReleaseCheckOutcome::NoReleasesYet => {
                            g.phase = UpdatePhase::UpToDate;
                            g.available = None;
                            g.developer_notice = None;
                            g.message = format!("Репозиторий {OTA_GITHUB_REPO} подключён (релизов пока нет)");
                            apply_kernel(&mut g, None);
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

    pub fn install_kernel_async(&self, game_dir: PathBuf, logger: DebugLogger) {
        let Some(upd) = self.inner.lock().unwrap_or_else(|e| e.into_inner()).kernel_available.clone() else {
            return;
        };
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(g.kernel_phase, KernelUpdatePhase::Downloading) {
                return;
            }
            g.kernel_phase = KernelUpdatePhase::Downloading;
            g.kernel_message = format!(
                "Скачивание {} ({:.1} МБ)...",
                upd.zip_name,
                upd.zip_size as f64 / (1024.0 * 1024.0)
            );
        }

        let state = self.inner.clone();
        thread::spawn(move || {
            logger.info(&format!("OTA Kernel: загрузка {}", upd.zip_url));
            match perform_kernel_update(&upd, &game_dir) {
                Ok(()) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.kernel_available = None;
                    g.kernel_phase = KernelUpdatePhase::Installed;
                    g.kernel_message = format!("Ядро v{} и шейдеры установлены в Game", upd.version);
                    logger.info(&g.kernel_message);
                }
                Err(err) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.kernel_phase = KernelUpdatePhase::Failed;
                    g.kernel_message = format!("Ошибка установки ядра: {err}");
                    logger.error(&format!("OTA Kernel failed: {err}"));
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
    UpToDate { notice: Option<String>, kernel: Option<AvailableKernelUpdate> },
    UpdateAvailable(Box<AvailableUpdate>, Option<AvailableKernelUpdate>),
    DisabledByDeveloper { notice: Option<String> },
    NoReleasesYet,
}

fn fetch_latest_release(channel: OtaChannel) -> Result<ReleaseCheckOutcome, String> {
    let url = match channel {
        OtaChannel::Stable => format!("https://api.github.com/repos/{OTA_GITHUB_REPO}/releases/latest"),
        OtaChannel::Beta => format!("https://api.github.com/repos/{OTA_GITHUB_REPO}/releases?per_page=10"),
    };
    fetch_release_from_api_url_for_channel(&url, APP_VERSION, channel)
}

#[cfg(test)]
fn fetch_release_from_api_url(url: &str, current_version: &str) -> Result<ReleaseCheckOutcome, String> {
    fetch_release_from_api_url_for_channel(url, current_version, OtaChannel::Stable)
}

fn pick_candidate_release(json_text: &str, channel: OtaChannel) -> Result<Option<GitHubRelease>, String> {
    let releases: Vec<GitHubRelease> = if let Ok(list) = serde_json::from_str::<Vec<GitHubRelease>>(json_text) {
        list
    } else {
        vec![serde_json::from_str::<GitHubRelease>(json_text).map_err(|e| format!("JSON релизов: {e}"))?]
    };

    let filtered = releases.into_iter().filter(|r| {
        !r.draft && (channel == OtaChannel::Beta || !r.prerelease)
    });

    Ok(filtered.max_by(|a, b| {
        let va = a.tag_name.trim_start_matches(['v', 'V']).trim();
        let vb = b.tag_name.trim_start_matches(['v', 'V']).trim();
        if is_newer_version(va, vb) {
            std::cmp::Ordering::Greater
        } else if is_newer_version(vb, va) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }))
}

fn fetch_release_from_api_url_for_channel(
    url: &str,
    current_version: &str,
    channel: OtaChannel,
) -> Result<ReleaseCheckOutcome, String> {
    let json_text = match http_get_text(url) {
        Ok(txt) => txt,
        Err(e) if e.contains("404") => return Ok(ReleaseCheckOutcome::NoReleasesYet),
        Err(e) => return Err(e),
    };
    let Some(release) = pick_candidate_release(&json_text, channel)? else {
        return Ok(ReleaseCheckOutcome::UpToDate { notice: None, kernel: None });
    };

    // Optional remote control file uploaded alongside release assets on GitHub
    let mut ctrl = OtaRemoteControl {
        enabled: true,
        notice: None,
        min_version: None,
        sha256: None,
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
    let checksums_body = fetch_checksums_body(&release.assets);
    let kernel = pick_kernel_zip_asset(&release.assets).map(|zip_asset| AvailableKernelUpdate {
        version: remote_ver.clone(),
        zip_url: zip_asset.browser_download_url.clone(),
        zip_name: zip_asset.name.clone(),
        zip_size: zip_asset.size,
        expected_zip_sha256: checksums_body
            .as_deref()
            .and_then(|b| parse_checksum_for_asset(b, &zip_asset.name)),
        expected_extreme_sha256: checksums_body
            .as_deref()
            .and_then(|b| parse_checksum_for_asset(b, "Extreme.exe")),
    });

    if !is_newer_version(&remote_ver, current_version) {
        return Ok(ReleaseCheckOutcome::UpToDate { notice: ctrl.notice, kernel });
    }

    let exe_asset = pick_exe_asset(&release.assets)
        .ok_or_else(|| "В релизе GitHub не найден .exe файл".to_owned())?;

    let expected_sha256 = resolve_expected_sha256_from_body(&ctrl, checksums_body.as_deref(), &exe_asset.name);

    let force_recommended = ctrl
        .min_version
        .as_deref()
        .is_some_and(|min_v| is_newer_version(min_v, current_version));

    Ok(ReleaseCheckOutcome::UpdateAvailable(
        Box::new(AvailableUpdate {
            version: remote_ver,
            download_url: exe_asset.browser_download_url.clone(),
            asset_name: exe_asset.name.clone(),
            asset_size: exe_asset.size,
            notes: release.body.unwrap_or_default().trim().to_owned(),
            developer_notice: ctrl.notice,
            force_recommended,
            expected_sha256,
            is_prerelease: release.prerelease,
        }),
        kernel,
    ))
}

fn is_valid_sha256_hex(s: &str) -> bool {
    let t = s.trim();
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_checksum_for_asset(text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        let rest: String = parts.collect::<Vec<_>>().join(" ").to_ascii_lowercase();
        if rest.is_empty() || rest.contains(&target) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn fetch_checksums_body(assets: &[GitHubAsset]) -> Option<String> {
    let checksum_asset = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower == "checksums.txt" || lower == "sha256sums.txt" || lower == "sha256.txt"
    })?;
    http_get_text(&checksum_asset.browser_download_url).ok()
}

fn resolve_expected_sha256_from_body(
    ctrl: &OtaRemoteControl,
    checksums_body: Option<&str>,
    asset_name: &str,
) -> Option<String> {
    if let Some(raw) = ctrl.sha256.as_deref()
        && is_valid_sha256_hex(raw)
    {
        return Some(raw.trim().to_ascii_lowercase());
    }
    checksums_body.and_then(|body| parse_checksum_for_asset(body, asset_name))
}

fn pick_kernel_zip_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("ExtremeKernel_by_lirika.zip"))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with(".zip") && lower.contains("extremekernel")
            })
        })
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

pub(crate) fn verify_downloaded_binary(path: &Path, expected_sha256: Option<&str>) -> Result<(), String> {
    verify_pe_executable(path)?;
    if let Some(expected) = expected_sha256 {
        let actual = crate::security::sha256_file_hex(path)
            .ok_or_else(|| "Не удалось вычислить SHA-256 загруженного файла".to_owned())?;
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(format!(
                "SHA-256 загруженного файла ({actual}) не совпадает с ожидаемым ({})",
                expected.trim().to_ascii_lowercase()
            ));
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("readdir {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("entry: {e}"))?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            std::fs::copy(&p, &target).map_err(|e| format!("copy {}: {e}", target.display()))?;
        }
    }
    Ok(())
}

fn is_game_process_running() -> bool {
    use sysinfo::{ProcessesToUpdate, RefreshKind, System};
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) else {
        return false;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    sys.processes().values().any(|p| {
        let n = p.name().to_string_lossy().to_ascii_lowercase();
        matches!(
            n.as_str(),
            "extreme.exe" | "game_scarlett_master.exe" | "darner.exe" | "extremeutility.exe" | "victory.exe"
        )
    })
}

fn perform_kernel_update(upd: &AvailableKernelUpdate, game_dir: &Path) -> Result<(), String> {
    if is_game_process_running() {
        return Err("Закройте запущенную игру перед обновлением ядра".into());
    }
    let tmp_zip = std::env::temp_dir().join("ExtremeKernel_ota.zip");
    let stage_dir = std::env::temp_dir().join("ExtremeKernel_ota_stage");
    let _ = std::fs::remove_file(&tmp_zip);
    let _ = std::fs::remove_dir_all(&stage_dir);

    let result = (|| -> Result<(), String> {
        http_download_file(&upd.zip_url, &tmp_zip)?;
        if let Some(expected_zip) = upd.expected_zip_sha256.as_deref() {
            let actual_zip = crate::security::sha256_file_hex(&tmp_zip)
                .ok_or_else(|| "Не удалось вычислить SHA-256 архива ядра".to_owned())?;
            if !actual_zip.eq_ignore_ascii_case(expected_zip.trim()) {
                return Err(format!(
                    "SHA-256 архива ({actual_zip}) не совпадает с ожидаемым ({})",
                    expected_zip.trim().to_ascii_lowercase()
                ));
            }
        }

        let ps_cmd = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            tmp_zip.display().to_string().replace('\'', "''"),
            stage_dir.display().to_string().replace('\'', "''"),
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Expand-Archive: {e}"))?;
        if !status.success() {
            return Err(format!("Ошибка распаковки архива (код {})", status.code().unwrap_or(-1)));
        }

        let staged_exe = stage_dir.join("Extreme.exe");
        if !staged_exe.is_file() {
            return Err("В архиве не найден Extreme.exe".into());
        }
        verify_downloaded_binary(&staged_exe, upd.expected_extreme_sha256.as_deref())?;

        std::fs::copy(&staged_exe, game_dir.join("Extreme.exe"))
            .map_err(|e| format!("Замена Extreme.exe: {e}"))?;
        let staged_shaders = stage_dir.join("shader-replace");
        if staged_shaders.is_dir() {
            copy_dir_recursive(&staged_shaders, &game_dir.join("shader-replace"))?;
        }
        let staged_d3d12 = stage_dir.join("D3D12");
        if staged_d3d12.is_dir() {
            copy_dir_recursive(&staged_d3d12, &game_dir.join("D3D12"))?;
        }
        Ok(())
    })();

    let _ = std::fs::remove_file(&tmp_zip);
    let _ = std::fs::remove_dir_all(&stage_dir);
    result
}

fn perform_self_update(upd: &AvailableUpdate) -> Result<(), String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let tmp_exe = cur_exe.with_extension("exe.ota_tmp");
    let _ = std::fs::remove_file(&tmp_exe);

    http_download_file(&upd.download_url, &tmp_exe)?;
    if let Err(e) = verify_downloaded_binary(&tmp_exe, upd.expected_sha256.as_deref()) {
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

/// Compares dot-separated numeric versions with semver prerelease ordering (`2.0.0 > 2.0.0-beta.1 > 2.0.0-alpha.1 > 1.0.9`).
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    fn split_ver(s: &str) -> (Vec<u64>, Option<String>) {
        let trimmed = s.trim().trim_start_matches(['v', 'V']);
        let without_build = trimmed.split('+').next().unwrap_or("");
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) => (c, Some(p.to_ascii_lowercase())),
            None => (without_build, None),
        };
        let mut nums: Vec<u64> = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect();
        while nums.len() > 1 && nums.last() == Some(&0) {
            nums.pop();
        }
        (nums, pre)
    }

    let (mut r_nums, r_pre) = split_ver(remote);
    let (mut c_nums, c_pre) = split_ver(current);
    let len = r_nums.len().max(c_nums.len());
    r_nums.resize(len, 0);
    c_nums.resize(len, 0);
    if r_nums != c_nums {
        return r_nums > c_nums;
    }
    match (r_pre, c_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => false,
        (Some(rp), Some(cp)) => rp > cp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_minor_bumps() {
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(is_newer_version("v1.10.0", "1.2.9"));
        assert!(is_newer_version("2.0", "1.9.9"));
        assert!(is_newer_version("2.0.0", "2.0.0-beta.1"));
        assert!(is_newer_version("2.0.0-beta.2", "2.0.0-beta.1"));
        assert!(!is_newer_version("2.0.0-beta.1", "2.0.0"));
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
        let ReleaseCheckOutcome::UpdateAvailable(upd, _) = outcome else {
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

    #[test]
    fn beta_channel_picks_prerelease_and_sha256_verification_rejects_mismatch() {
        let list_json = r#"[
            {"tag_name": "v2.0.0-beta.4", "draft": false, "prerelease": true, "assets": [
                {"name": "LauncherGTAVI.exe", "browser_download_url": "https://example.com/b4.exe", "size": 9000000}
            ]},
            {"tag_name": "v1.0.6", "draft": false, "prerelease": false, "assets": [
                {"name": "LauncherGTAVI.exe", "browser_download_url": "https://example.com/106.exe", "size": 8000000}
            ]}
        ]"#;

        let stable = pick_candidate_release(list_json, OtaChannel::Stable).unwrap().unwrap();
        assert_eq!(stable.tag_name, "v1.0.6");
        let beta = pick_candidate_release(list_json, OtaChannel::Beta).unwrap().unwrap();
        assert_eq!(beta.tag_name, "v2.0.0-beta.4");
        assert!(beta.prerelease);

        let sums = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef  Other.exe\n\
                    aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa *LauncherGTAVI.exe\n";
        assert_eq!(
            parse_checksum_for_asset(sums, "LauncherGTAVI.exe").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );

        let tmp = std::env::temp_dir().join("ota_sha_check_test.exe");
        let mut pe = vec![0u8; 260 * 1024];
        pe[0] = b'M';
        pe[1] = b'Z';
        std::fs::write(&tmp, &pe).unwrap();
        let real_hash = crate::security::sha256_file_hex(&tmp).unwrap();
        assert!(verify_downloaded_binary(&tmp, Some(&real_hash)).is_ok());
        assert!(verify_downloaded_binary(&tmp, Some("0000000000000000000000000000000000000000000000000000000000000000")).is_err());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn picks_kernel_zip_asset_and_parses_extreme_checksums() {
        let json = r#"{
            "tag_name": "v2.1.0",
            "draft": false,
            "assets": [
                {"name": "checksums.txt", "browser_download_url": "https://example.com/checksums.txt", "size": 250},
                {"name": "LauncherGTAVI.exe", "browser_download_url": "https://example.com/LauncherGTAVI.exe", "size": 15800000},
                {"name": "ExtremeKernel_by_lirika.zip", "browser_download_url": "https://example.com/ExtremeKernel_by_lirika.zip", "size": 21000000}
            ]
        }"#;
        let rel: GitHubRelease = serde_json::from_str(json).unwrap();
        let kernel = pick_kernel_zip_asset(&rel.assets).unwrap();
        assert_eq!(kernel.name, "ExtremeKernel_by_lirika.zip");

        let sums = "\
            9e90b48de925181a6d19ba1aa57185f839714e5a33cb177b1f5153c299c47f42  LauncherGTAVI.exe\n\
            7a0c0c3997ee7f71a49152785af8b236040a31cb0f109b72c2f2a2a356a4b811  Extreme.exe\n\
            a76970a376d2f700d15dd7d568ce98a9bc542baa5823038b7f7009b9b331d3f2  ExtremeKernel_by_lirika.zip\n";
        assert_eq!(
            parse_checksum_for_asset(sums, "Extreme.exe").as_deref(),
            Some("7a0c0c3997ee7f71a49152785af8b236040a31cb0f109b72c2f2a2a356a4b811")
        );
        assert_eq!(
            parse_checksum_for_asset(sums, &kernel.name).as_deref(),
            Some("a76970a376d2f700d15dd7d568ce98a9bc542baa5823038b7f7009b9b331d3f2")
        );
    }
}
