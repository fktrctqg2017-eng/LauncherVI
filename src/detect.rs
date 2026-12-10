use crate::theme::ThemeSettings;
use crate::updater::OtaChannel;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineKind {
    Extreme,
    Darner,
    Victory,
}

fn default_bg_dim() -> f32 {
    0.78
}

fn default_true() -> bool {
    true
}

pub const CURRENT_CONFIG_SCHEMA: u32 = 12;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub game_dir: Option<PathBuf>,
    pub preferred_engine: Option<String>,
    pub selected_profile: String,
    pub deep_optimize_session: bool,
    pub apply_nv_profile_on_launch: bool,
    pub auto_sync_settings: bool,
    #[serde(default)]
    pub background_image: Option<PathBuf>,
    #[serde(default = "default_bg_dim")]
    pub background_dim: f32,
    #[serde(default = "default_true")]
    pub debug_log_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_calibrate_after_session: bool,
    #[serde(default = "default_true")]
    pub preserve_preload_on_update: bool,
    #[serde(default)]
    pub preserve_shaders_on_core_change: bool,
    #[serde(default)]
    pub theme: ThemeSettings,
    #[serde(default)]
    pub ota_channel: OtaChannel,
    #[serde(default)]
    pub expert_mode: bool,
    #[serde(default)]
    pub trainer_active: bool,
    #[serde(default = "default_true")]
    pub trainer_auto_inject: bool,
    #[serde(default)]
    pub trainer_source_dir: Option<PathBuf>,
    #[serde(default)]
    pub onboarding_done: bool,
    #[serde(default)]
    pub config_schema_version: u32,
}

impl LauncherConfig {
    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(cfg) = serde_json::from_str::<LauncherConfig>(&raw)
        {
            return cfg;
        }
        Self {
            game_dir: None,
            preferred_engine: None,
            selected_profile: "auto".to_owned(),
            deep_optimize_session: true,
            apply_nv_profile_on_launch: true,
            auto_sync_settings: true,
            background_image: None,
            background_dim: default_bg_dim(),
            debug_log_enabled: true,
            auto_calibrate_after_session: true,
            preserve_preload_on_update: true,
            preserve_shaders_on_core_change: false,
            theme: ThemeSettings::default(),
            ota_channel: OtaChannel::default(),
            expert_mode: false,
            trainer_active: false,
            trainer_auto_inject: true,
            trainer_source_dir: None,
            onboarding_done: false,
            config_schema_version: CURRENT_CONFIG_SCHEMA,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| format!("serialize: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("write {}: {e}", path.display()))
    }

    pub fn config_path() -> PathBuf {
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let portable = dir.join("gta6-launcher.json");
            if portable.is_file() {
                return portable;
            }
        }
        darner_home().join("gta6-launcher.json")
    }
}

pub fn darner_home() -> PathBuf {
    if let Ok(h) = std::env::var("DARNER_HOME")
        && !h.trim().is_empty()
    {
        return PathBuf::from(h);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("darner");
    }
    PathBuf::from(".")
}

pub fn victory_home() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("VIctory");
    }
    PathBuf::from(".")
}

pub fn extreme_home() -> PathBuf {
    if let Ok(d) = std::env::var("LARP_DATA_DIR")
        && !d.trim().is_empty()
    {
        let p = PathBuf::from(d);
        return p.parent().map_or_else(|| p.clone(), Path::to_path_buf);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("larp");
    }
    PathBuf::from(".")
}

#[derive(Clone, Debug, Default)]
pub struct CacheStats {
    pub shader_files: usize,
    pub shader_bytes: u64,
    pub known_pipelines_bytes: u64,
    pub library_bytes: u64,
    pub warmed_marks: usize,
    pub current_exe_warmed: bool,
    pub carried_over_core: bool,
    pub log_count: usize,
    pub log_bytes: u64,
    pub dlss_ready: bool,
    pub fsr_ready: bool,
    pub has_shader_replace: bool,
}

#[derive(Clone, Debug)]
pub struct DetectedInstallation {
    pub game_dir: PathBuf,
    pub root_dir: Option<PathBuf>,
    pub extreme_exe: Option<PathBuf>,
    pub darner_exe: Option<PathBuf>,
    pub victory_exe: Option<PathBuf>,
    pub title_exe: Option<PathBuf>,
    pub optimize_dir: Option<PathBuf>,
    pub settings_txt: PathBuf,
    pub bindings_ini: PathBuf,
    pub controls_ini: PathBuf,
    pub extreme_settings_ini: PathBuf,
    pub game_xml_darner: PathBuf,
    pub game_xml_victory: PathBuf,
}

impl DetectedInstallation {
    pub fn engine_exe(&self, kind: &EngineKind) -> Option<&Path> {
        match kind {
            EngineKind::Extreme => self
                .extreme_exe
                .as_deref()
                .or(self.darner_exe.as_deref())
                .or(self.victory_exe.as_deref()),
            EngineKind::Darner => self
                .darner_exe
                .as_deref()
                .or(self.extreme_exe.as_deref())
                .or(self.victory_exe.as_deref()),
            EngineKind::Victory => self
                .victory_exe
                .as_deref()
                .or(self.extreme_exe.as_deref())
                .or(self.darner_exe.as_deref()),
        }
    }

    pub fn is_valid(&self) -> bool {
        (self.extreme_exe.is_some() || self.darner_exe.is_some() || self.victory_exe.is_some())
            && self.title_exe.is_some()
    }

    /// Computes completeness score so multi-drive auto-detect prioritizes the richest install.
    pub fn quality_score(&self) -> u32 {
        let mut score = 0u32;
        if self.title_exe.is_some() {
            score += 40;
        }
        if self.extreme_exe.is_some() {
            score += 35;
        }
        if self.darner_exe.is_some() {
            score += 30;
        }
        if self.victory_exe.is_some() {
            score += 10;
        }
        if self.optimize_dir.is_some() {
            score += 10;
        }
        if self.settings_txt.is_file() {
            score += 5;
        }
        if self.bindings_ini.is_file() {
            score += 5;
        }
        score
    }
}

/// Checks if `dir` is a valid GTA 6 Recomp `Game/` directory or parent containing `Game/`.
pub fn validate_game_dir(dir: &Path) -> Option<PathBuf> {
    let has_engine = |d: &Path| {
        (d.join("Extreme.exe").is_file()
            || d.join("larp.exe").is_file()
            || d.join("ExtremeUtility.exe").is_file()
            || d.join("darner.exe").is_file()
            || d.join("victory.exe").is_file())
            && d.join("game_scarlett_master.exe").is_file()
    };
    if has_engine(dir) {
        return Some(dir.to_path_buf());
    }
    let nested = dir.join("Game");
    if has_engine(&nested) {
        return Some(nested);
    }
    None
}

/// Enumerates all mounted local fixed & removable Windows drives (`C:\`, `D:\`, ...).
pub fn list_local_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    // SAFETY: GetLogicalDrives takes no pointers and returns a 26-bit mask of active drives.
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for idx in 0..26u8 {
        if (mask & (1u32 << idx)) == 0 {
            continue;
        }
        let letter = (b'A' + idx) as char;
        let root_str = format!("{letter}:\\");
        let wide: Vec<u16> = root_str.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` is NUL-terminated.
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE {
            drives.push(PathBuf::from(root_str));
        }
    }
    drives
}

/// Returns true for Windows system/temp/dev folders that cannot host the game installation.
pub fn is_skipped_scan_dir(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    if low.starts_with('$') || (low.starts_with('.') && low != ".local") {
        return true;
    }
    matches!(
        low.as_str(),
        "windows"
            | "winsxs"
            | "system32"
            | "syswow64"
            | "programdata"
            | "system volume information"
            | "recovery"
            | "msocache"
            | "perflogs"
            | "node_modules"
            | "appdata"
            | "temp"
            | "tmp"
            | "cache"
            | "shaders"
            | "target"
            | "target-launcher"
            | "__pycache__"
            | "onedrivetemp"
            | "windowsapps"
    )
}

fn collect_priority_candidates(saved: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(s) = saved {
        out.push(s.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        out.push(exe_dir.to_path_buf());
        if let Some(p) = exe_dir.parent() {
            out.push(p.to_path_buf());
            out.push(p.join("Game"));
            if let Some(gp) = p.parent() {
                out.push(gp.join("Game"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.clone());
        out.push(cwd.join("Game"));
        if let Some(p) = cwd.parent() {
            out.push(p.join("Game"));
        }
    }

    // Saved paths inside darner-settings.txt
    let settings_file = darner_home().join("darner-settings.txt");
    if let Ok(raw) = std::fs::read_to_string(&settings_file) {
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                if k == "DARNER_MENU_CWD" && !v.is_empty() {
                    out.push(PathBuf::from(v));
                } else if k == "DARNER_MENU_EXE" && !v.is_empty()
                    && let Some(parent) = Path::new(v).parent()
                {
                    out.push(parent.to_path_buf());
                }
            }
        }
    }

    // Standard user directories on any Windows PC (localized/English compatible)
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let up = PathBuf::from(profile);
        for sub in ["Downloads", "Desktop", "Documents", "Games", "OneDrive\\Desktop"] {
            out.push(up.join(sub));
        }
    }
    for drive in list_local_drives() {
        for top in ["Games", "Игры", "Downloads", "Загрузки", "Repacks", "Torrents", "GTA6", "GTA 6", ""] {
            let p = if top.is_empty() { drive.clone() } else { drive.join(top) };
            if p.is_dir() {
                out.push(p.clone());
            }
        }
    }
    out
}

/// Fast startup auto-discovery across saved paths, relative paths, user folders, and all drive game roots.
pub fn auto_detect_game_dir(saved: Option<&Path>) -> Option<PathBuf> {
    let candidates = collect_priority_candidates(saved);
    for c in &candidates {
        if let Some(valid) = validate_game_dir(c) {
            return Some(valid);
        }
    }
    // Check 1 level deeper inside priority roots (e.g. D:\Games\GTA6_Recomp\Game)
    for base in candidates {
        let Ok(rd) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in rd.flatten().take(80) {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            if let Some(n) = p.file_name().and_then(|s| s.to_str())
                && is_skipped_scan_dir(n)
            {
                continue;
            }
            if let Some(valid) = validate_game_dir(&p) {
                return Some(valid);
            }
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct SmartScanState {
    pub scanning: bool,
    pub found: Vec<DetectedInstallation>,
    pub dirs_scanned: usize,
    pub elapsed_ms: u128,
    pub finished_once: bool,
}

#[derive(Clone, Default)]
pub struct SharedSmartScan {
    inner: Arc<Mutex<SmartScanState>>,
}

impl SharedSmartScan {
    pub fn snapshot(&self) -> SmartScanState {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_scanning(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).scanning
    }

    /// Launches a parallel multi-drive smart filesystem scan across all local PC drives.
    pub fn start_scan(&self, max_depth: usize) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.scanning {
                return;
            }
            g.scanning = true;
            g.found.clear();
            g.dirs_scanned = 0;
            g.elapsed_ms = 0;
        }

        let state = self.inner.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let mut roots = list_local_drives();
            if let Ok(up) = std::env::var("USERPROFILE") {
                let home = PathBuf::from(up);
                for sub in ["Desktop", "Downloads", "Documents"] {
                    let p = home.join(sub);
                    if p.is_dir() {
                        roots.push(p);
                    }
                }
            }

            let found_set = Arc::new(Mutex::new(BTreeSet::<PathBuf>::new()));
            let scanned_total = Arc::new(Mutex::new(0usize));

            let mut handles = Vec::new();
            for root in roots {
                let f_ref = found_set.clone();
                let s_ref = scanned_total.clone();
                handles.push(thread::spawn(move || {
                    let (hits, count) = scan_subtree_bfs(&root, max_depth);
                    if !hits.is_empty()
                        && let Ok(mut f) = f_ref.lock()
                    {
                        for h in hits {
                            f.insert(h);
                        }
                    }
                    if let Ok(mut s) = s_ref.lock() {
                        *s += count;
                    }
                }));
            }

            for h in handles {
                let _ = h.join();
            }

            let mut installs: Vec<DetectedInstallation> = found_set
                .lock()
                .map(|set| set.iter().map(|p| inspect_installation(p)).collect())
                .unwrap_or_default();
            installs.sort_by_key(|inst| std::cmp::Reverse(inst.quality_score()));

            let total_dirs = scanned_total.lock().map(|v| *v).unwrap_or(0);
            let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
            g.found = installs;
            g.dirs_scanned = total_dirs;
            g.elapsed_ms = started.elapsed().as_millis();
            g.scanning = false;
            g.finished_once = true;
        });
    }
}

/// Depth-bounded BFS scanner skipping OS/temp/build folders so full drives scan rapidly.
pub fn scan_subtree_bfs(root: &Path, max_depth: usize) -> (Vec<PathBuf>, usize) {
    let mut found = Vec::new();
    let mut visited = 0usize;
    let mut queue = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0usize));

    while let Some((dir, depth)) = queue.pop_front() {
        visited += 1;
        if let Some(valid) = validate_game_dir(&dir) {
            found.push(valid);
            continue;
        }
        if depth >= max_depth {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            if let Some(name) = p.file_name().and_then(|s| s.to_str())
                && is_skipped_scan_dir(name)
            {
                continue;
            }
            // Prioritize likely game folders slightly by putting them at front of queue
            let prioritized = p
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| {
                    let l = n.to_ascii_lowercase();
                    l.contains("gta") || l.contains("game") || l.contains("игр") || l.contains("recomp") || l.contains("darner") || l.contains("leonida")
                });
            if prioritized {
                queue.push_front((p, depth + 1));
            } else {
                queue.push_back((p, depth + 1));
            }
        }
    }
    (found, visited)
}

pub fn inspect_installation(game_dir: &Path) -> DetectedInstallation {
    let resolved = validate_game_dir(game_dir).unwrap_or_else(|| game_dir.to_path_buf());
    let root_dir = resolved.parent().map(Path::to_path_buf);
    let optimize_dir = root_dir
        .as_ref()
        .map(|r| r.join("Optimize"))
        .filter(|p| p.is_dir())
        .or_else(|| Some(resolved.join("Optimize")).filter(|p| p.is_dir()));
    let dhome = darner_home();
    let vhome = victory_home();

    let eu = resolved.join("ExtremeUtility.exe");
    let dr = resolved.join("darner.exe");
    let darner_exe = match (eu.is_file(), dr.is_file()) {
        (true, true) => {
            let eu_t = std::fs::metadata(&eu).and_then(|m| m.modified()).ok();
            let dr_t = std::fs::metadata(&dr).and_then(|m| m.modified()).ok();
            if dr_t > eu_t { Some(dr) } else { Some(eu) }
        }
        (true, false) => Some(eu),
        (false, true) => Some(dr),
        (false, false) => None,
    };

    let ext = resolved.join("Extreme.exe");
    let lrp = resolved.join("larp.exe");
    let extreme_exe = if ext.is_file() {
        Some(ext)
    } else if lrp.is_file() {
        Some(lrp)
    } else {
        None
    };

    DetectedInstallation {
        extreme_exe,
        darner_exe,
        victory_exe: Some(resolved.join("victory.exe")).filter(|p| p.is_file()),
        title_exe: Some(resolved.join("game_scarlett_master.exe")).filter(|p| p.is_file()),
        game_dir: resolved,
        root_dir,
        optimize_dir,
        settings_txt: dhome.join("darner-settings.txt"),
        bindings_ini: dhome.join("bindings.ini"),
        controls_ini: dhome.join("controls.ini"),
        extreme_settings_ini: dhome.join(r"data\7952987A\settings.ini"),
        game_xml_darner: dhome.join(r"data\7952987A\storage\settings\settings.xml"),
        game_xml_victory: vhome.join(r"data\7952987A\storage\settings\settings.xml"),
    }
}

pub fn collect_cache_stats(install: Option<&DetectedInstallation>) -> CacheStats {
    collect_cache_stats_at(&darner_home(), install)
}

pub fn collect_cache_stats_at(home: &Path, install: Option<&DetectedInstallation>) -> CacheStats {
    let mut stats = CacheStats::default();

    let (sf1, sb1) = count_dir_files(&home.join("cache").join("shaders"), 2);
    let (sf2, sb2) = count_dir_files(&home.join("cache-extreme").join("shaders"), 2);
    stats.shader_files = sf1 + sf2;
    stats.shader_bytes = sb1 + sb2;

    let pipe_dir = home.join("cache").join("pipelines");
    let pipe_ext_dir = home.join("cache-extreme").join("pipelines");
    if let Ok(meta) = std::fs::metadata(pipe_dir.join("known-pipelines.bin"))
        .or_else(|_| std::fs::metadata(pipe_ext_dir.join("known-pipelines.bin")))
    {
        stats.known_pipelines_bytes = meta.len();
    }
    let (_, pb1) = count_dir_files(&pipe_dir, 3);
    let (_, pb2) = count_dir_files(&pipe_ext_dir, 3);
    let pipe_bytes = pb1 + pb2;
    stats.library_bytes = pipe_bytes;
    let payload_bytes = pipe_bytes.saturating_sub(stats.known_pipelines_bytes);

    let warmed_dir = home.join("warmed");
    if let Ok(rd) = std::fs::read_dir(&warmed_dir) {
        let count = rd.flatten().filter(|e| e.path().is_file()).count();
        stats.warmed_marks = count;
    }
    // `preload --all / --used` writes the compiled host pipeline library without creating a file in `warmed/`.
    stats.current_exe_warmed = stats.warmed_marks > 0
        || (stats.shader_files >= 2000 && payload_bytes >= 32 * 1024 * 1024)
        || (stats.shader_files >= 500 && payload_bytes >= 8 * 1024 * 1024);

    let (log_count, log_bytes) = count_dir_files(&home.join("logs"), 1);
    stats.log_count = log_count;
    stats.log_bytes = log_bytes;

    let sl_rel = Path::new("nvidia-sdk").join("Streamline").join("bin").join("x64").join("sl.interposer.dll");
    let fsr_rel = Path::new("amd-fsr");
    stats.dlss_ready = home.join(&sl_rel).is_file()
        || install
            .and_then(|i| i.root_dir.as_ref().map(|r| r.join(&sl_rel).is_file()))
            .unwrap_or(false)
        || install.is_some_and(|i| i.game_dir.join(&sl_rel).is_file())
        || install.is_some_and(|i| i.game_dir.join("dlss").is_dir());
    stats.fsr_ready = home.join(fsr_rel).is_dir()
        || install.is_some_and(|i| i.game_dir.join(fsr_rel).is_dir())
        || install.is_some_and(|i| i.game_dir.join("amd_fidelityfx_upscaler_dx12.dll").is_file())
        || install.is_some_and(|i| i.game_dir.join("fsr").is_dir());
    stats.has_shader_replace = install.is_some_and(|i| i.game_dir.join("shader-replace").is_dir());

    stats
}

fn count_dir_files(dir: &Path, depth: usize) -> (usize, u64) {
    if depth == 0 || !dir.is_dir() {
        return (0, 0);
    }
    let mut count = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                count += 1;
                if let Ok(m) = entry.metadata() {
                    bytes += m.len();
                }
            } else if ft.is_dir() && depth > 1 {
                let (c, b) = count_dir_files(&entry.path(), depth - 1);
                count += c;
                bytes += b;
            }
        }
    }
    (count, bytes)
}

pub fn write_preload_warmed_marker() {
    let dir = darner_home().join("warmed");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join("launcher-preload"), b"preloaded\r\n");
    }
}

pub fn clear_warmed_marks() {
    let dir = darner_home().join("warmed");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_game_dir_rejects_empty_and_accepts_nested() {
        let tmp = std::env::temp_dir().join("gta6_launcher_detect_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let game = tmp.join("Game");
        std::fs::create_dir_all(&game).unwrap();
        assert!(validate_game_dir(&tmp).is_none());

        std::fs::write(game.join("darner.exe"), b"").unwrap();
        std::fs::write(game.join("game_scarlett_master.exe"), b"").unwrap();
        assert_eq!(validate_game_dir(&tmp), Some(game.clone()));
        assert_eq!(validate_game_dir(&game), Some(game));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn smart_bfs_finds_nested_install_and_skips_os_dirs() {
        let tmp = std::env::temp_dir().join("gta6_launcher_smart_bfs_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let game = tmp.join("MyGames").join("Repacks").join("GTA_VI").join("Game");
        let win_fake = tmp.join("Windows").join("FakeGame");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&win_fake).unwrap();
        std::fs::write(game.join("darner.exe"), b"").unwrap();
        std::fs::write(game.join("game_scarlett_master.exe"), b"").unwrap();
        std::fs::write(win_fake.join("darner.exe"), b"").unwrap();
        std::fs::write(win_fake.join("game_scarlett_master.exe"), b"").unwrap();

        let (found, _) = scan_subtree_bfs(&tmp, 5);
        assert_eq!(found, vec![game]);
        assert!(is_skipped_scan_dir("Windows"));
        assert!(is_skipped_scan_dir("$Recycle.Bin"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn collect_cache_stats_recognizes_preloaded_pipeline_library_without_marker() {
        let tmp = std::env::temp_dir().join("gta6_launcher_cache_warmed_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let shaders = tmp.join("cache").join("shaders");
        let pipes = tmp.join("cache").join("pipelines");
        std::fs::create_dir_all(&shaders).unwrap();
        std::fs::create_dir_all(&pipes).unwrap();

        // Fewer than 2000 shaders -> still needs preload
        for i in 0..10 {
            std::fs::write(shaders.join(format!("s{i}.dxil")), b"x").unwrap();
        }
        std::fs::write(pipes.join("known-pipelines.bin"), vec![0u8; 1024]).unwrap();
        assert!(!collect_cache_stats_at(&tmp, None).current_exe_warmed);

        // 2000 shaders + >=32 MiB pipeline library -> detected as warmed
        for i in 10..2000 {
            std::fs::write(shaders.join(format!("s{i}.dxil")), b"x").unwrap();
        }
        let big = std::fs::File::create(pipes.join("host-library.bin")).unwrap();
        big.set_len(33 * 1024 * 1024).unwrap();
        assert!(collect_cache_stats_at(&tmp, None).current_exe_warmed);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
