use crate::detect::darner_home;
use crate::security::sha256_file_hex;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModKind {
    Archive,
    Library,
    ConfigOrScript,
    ToolExe,
}

impl ModKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Archive => "RPF-пакет",
            Self::Library => "DLL / ASI",
            Self::ConfigOrScript => "Конфиг / INI",
            Self::ToolExe => "Утилита (.exe)",
        }
    }

    pub fn is_executable_code(&self) -> bool {
        matches!(self, Self::Library | Self::ToolExe)
    }
}

#[derive(Clone, Debug)]
pub struct UserModEntry {
    pub display_name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub size_bytes: u64,
    pub kind: ModKind,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct RuntimeComponentsStatus {
    pub d3d12_core_present: bool,
    pub dlss_present: bool,
    pub fsr_present: bool,
    pub mfg_unlocker_present: bool,
    pub pad_proxy_present: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AddonsOverview {
    pub mods_dir: Option<PathBuf>,
    pub mods_dir_exists: bool,
    pub components: RuntimeComponentsStatus,
    pub mods: Vec<UserModEntry>,
    pub external_tools: Vec<UserModEntry>,
}

fn classify_mod_name(lower_name: &str) -> Option<(ModKind, bool)> {
    let (clean, enabled) = if let Some(stripped) = lower_name.strip_suffix(".disabled") {
        (stripped, false)
    } else {
        (lower_name, true)
    };

    let kind = if clean.ends_with(".rpf") {
        ModKind::Archive
    } else if clean.ends_with(".dll") || clean.ends_with(".asi") {
        ModKind::Library
    } else if clean.ends_with(".ini") || clean.ends_with(".json") || clean.ends_with(".cfg") || clean.ends_with(".xml") {
        ModKind::ConfigOrScript
    } else if clean.ends_with(".exe") {
        ModKind::ToolExe
    } else {
        return None;
    };
    Some((kind, enabled))
}

/// Scans built-in runtime add-ons (D3D12, DLSS, FSR, MFG, PadProxy) and user files in `Game/mods`.
pub fn inspect_addons(game_dir: Option<&Path>) -> AddonsOverview {
    let mut out = AddonsOverview::default();
    let home = darner_home();

    if let Some(gdir) = game_dir {
        let mods_dir = gdir.join("mods");
        out.mods_dir_exists = mods_dir.is_dir();
        out.mods_dir = Some(mods_dir.clone());

        let sl_rel = Path::new("nvidia-sdk").join("Streamline").join("bin").join("x64").join("sl.interposer.dll");
        let larp_home = home.parent().map(|p| p.join("larp"));
        let has_dlss_in = |dir: &Path| {
            dir.join("nvngx_dlss.dll").is_file()
                || dir.join("nvngx_dlssg.dll").is_file()
                || dir.join("sl.interposer.dll").is_file()
        };
        let has_fsr_in = |dir: &Path| dir.join("amd_fidelityfx_loader_dx12.dll").is_file();
        out.components.d3d12_core_present = gdir.join("D3D12").join("D3D12Core.dll").is_file();
        out.components.dlss_present = has_dlss_in(gdir)
            || has_dlss_in(&gdir.join("dlss"))
            || has_dlss_in(&gdir.join("streamline"))
            || gdir.join(&sl_rel).is_file()
            || home.join(&sl_rel).is_file()
            || has_dlss_in(&home.join("streamline"))
            || has_dlss_in(&home.join("dlss"))
            || larp_home.as_ref().is_some_and(|p| has_dlss_in(&p.join("dlss")) || has_dlss_in(&p.join("streamline")));
        out.components.fsr_present = has_fsr_in(&gdir.join("fsr"))
            || has_fsr_in(&gdir.join("amd-fsr"))
            || has_fsr_in(&gdir.join("fidelityfx"))
            || has_fsr_in(&home.join("fsr"))
            || has_fsr_in(&home.join("amd-fsr"))
            || has_fsr_in(&home.join("fidelityfx"))
            || larp_home.as_ref().is_some_and(|p| has_fsr_in(&p.join("fsr")));
        out.components.mfg_unlocker_present = gdir.join("mfg-unlocker").is_dir()
            || gdir.join("mfg_unlocker").is_dir()
            || gdir.join("MFGUnlocker.dll").is_file()
            || home.join("mfg-unlocker").is_dir()
            || home.join("mfg").is_dir()
            || home.join("mfg_unlocker").is_dir();
        out.components.pad_proxy_present = gdir.join("xinput1_4.dll").is_file();

        if mods_dir.is_dir()
            && let Ok(entries) = std::fs::read_dir(&mods_dir)
        {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let raw_name = entry.file_name().to_string_lossy().into_owned();
                let lower = raw_name.to_ascii_lowercase();
                let Some((kind, enabled)) = classify_mod_name(&lower) else {
                    continue;
                };
                let display_name = if !enabled {
                    raw_name[..raw_name.len().saturating_sub(".disabled".len())].to_owned()
                } else {
                    raw_name
                };
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let sha256 = (size_bytes <= 64 * 1024 * 1024).then(|| sha256_file_hex(&p)).flatten();
                out.mods.push(UserModEntry {
                    display_name,
                    path: p,
                    enabled,
                    size_bytes,
                    kind,
                    sha256,
                });
            }
            out.mods.sort_by(|a, b| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()));
        }

        // Detect optional third-party community utility exes placed in Game/ (excluding core game/launcher/engines).
        if let Ok(entries) = std::fs::read_dir(gdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().into_owned();
                let lower = fname.to_ascii_lowercase();
                if !lower.ends_with(".exe")
                    || matches!(
                        lower.as_str(),
                        "extreme.exe"
                            | "larp.exe"
                            | "darner.exe"
                            | "extremeutility.exe"
                            | "victory.exe"
                            | "game_scarlett_master.exe"
                            | "launchergtavi.exe"
                            | "huilov.exe"
                    )
                {
                    continue;
                }
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let sha256 = (size_bytes <= 64 * 1024 * 1024).then(|| sha256_file_hex(&p)).flatten();
                out.external_tools.push(UserModEntry {
                    display_name: fname,
                    path: p,
                    enabled: true,
                    size_bytes,
                    kind: ModKind::ToolExe,
                    sha256,
                });
            }
            out.external_tools.sort_by(|a, b| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()));
        }
    }

    out
}

/// Toggles a user mod on/off cleanly by adding or stripping the `.disabled` suffix.
pub fn toggle_mod_enabled(entry: &UserModEntry) -> Result<PathBuf, String> {
    let fname = entry
        .path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Некорректное имя файла мода".to_owned())?;
    let target_name = if entry.enabled {
        format!("{fname}.disabled")
    } else if let Some(stripped) = fname.strip_suffix(".disabled") {
        stripped.to_owned()
    } else {
        return Ok(entry.path.clone());
    };
    let target_path = entry.path.with_file_name(target_name);
    if target_path.exists() {
        return Err(format!("Файл {} уже существует", target_path.display()));
    }
    std::fs::rename(&entry.path, &target_path).map_err(|e| format!("rename: {e}"))?;
    Ok(target_path)
}

/// Safely copies a mod file from disk into `<game_dir>/mods/`, returning destination path and optional SHA-256.
pub fn install_mod_file(game_dir: &Path, src: &Path) -> Result<(PathBuf, Option<String>, ModKind), String> {
    let fname = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Некорректное имя файла".to_owned())?;
    let lower = fname.to_ascii_lowercase();
    let Some((kind, _)) = classify_mod_name(&lower) else {
        return Err("Поддерживаются только .rpf, .dll, .asi, .ini, .json, .cfg, .xml и .exe файлы".into());
    };
    let mods_dir = ensure_mods_dir(game_dir)?;
    let dest = mods_dir.join(fname);
    std::fs::copy(src, &dest).map_err(|e| format!("Не удалось скопировать мод: {e}"))?;
    let sha = sha256_file_hex(&dest);
    Ok((dest, sha, kind))
}

pub fn ensure_mods_dir(game_dir: &Path) -> Result<PathBuf, String> {
    let mods_dir = game_dir.join("mods");
    std::fs::create_dir_all(&mods_dir).map_err(|e| format!("mkdir {}: {e}", mods_dir.display()))?;
    Ok(mods_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_scans_and_toggles_user_mods_safely() {
        let root = std::env::temp_dir().join("gta6_launcher_addons_test");
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Game");
        std::fs::create_dir_all(game.join("D3D12")).unwrap();
        std::fs::write(game.join("D3D12").join("D3D12Core.dll"), b"d3d12").unwrap();
        std::fs::write(game.join("custom_helper.exe"), b"helper").unwrap();
        std::fs::write(game.join("ExtremeUtility.exe"), b"core").unwrap();

        let src_mod = root.join("BetterWeather.rpf");
        std::fs::write(&src_mod, b"RPF_TEST_CONTENT").unwrap();
        let (dest, sha, kind) = install_mod_file(&game, &src_mod).unwrap();
        assert_eq!(kind, ModKind::Archive);
        assert!(sha.is_some());
        assert!(dest.is_file());

        let overview = inspect_addons(Some(&game));
        assert!(overview.mods_dir_exists);
        assert!(overview.components.d3d12_core_present);
        assert_eq!(overview.mods.len(), 1);
        assert!(overview.mods[0].enabled);
        assert_eq!(overview.external_tools.len(), 1);
        assert_eq!(overview.external_tools[0].display_name, "custom_helper.exe");

        let disabled_path = toggle_mod_enabled(&overview.mods[0]).unwrap();
        assert!(disabled_path.to_string_lossy().ends_with(".disabled"));

        let overview2 = inspect_addons(Some(&game));
        assert_eq!(overview2.mods.len(), 1);
        assert!(!overview2.mods[0].enabled);
        assert_eq!(overview2.mods[0].display_name, "BetterWeather.rpf");

        let enabled_path = toggle_mod_enabled(&overview2.mods[0]).unwrap();
        assert_eq!(enabled_path, dest);

        let _ = std::fs::remove_dir_all(&root);
    }
}
