use crate::detect::{EngineKind, darner_home, victory_home};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const TITLE_ID: &str = "7952987A";
pub const SAVE_PLAYER_XUID: &str = "0009000000000001";
pub const SAVE_SCID: &str = "00000000-0000-0000-0000-00007952987a";

#[derive(Clone, Debug)]
pub struct SaveOverview {
    pub active_engine_label: String,
    pub data_root: PathBuf,
    pub saves_dir: PathBuf,
    pub storage_dir: PathBuf,
    pub player_saves_dir: PathBuf,
    pub share_dir: Option<PathBuf>,
    pub alt_data_root: Option<PathBuf>,
    pub saves_exist: bool,
    pub container_count: usize,
    pub file_count: usize,
    pub total_bytes: u64,
    pub backup_count: usize,
    pub last_modified_secs: Option<u64>,
}

impl SaveOverview {
    /// Best directory to open in Windows Explorer so the user immediately sees save folders.
    pub fn preferred_open_dir(&self) -> PathBuf {
        if self.player_saves_dir.is_dir() {
            self.player_saves_dir.clone()
        } else if self.saves_dir.is_dir() {
            self.saves_dir.clone()
        } else {
            self.data_root.clone()
        }
    }

    /// Formats a clean human-readable age/date hint for the UI.
    pub fn last_updated_label(&self) -> String {
        let Some(secs) = self.last_modified_secs else {
            return "ещё не создавались".to_owned();
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(secs);
        let diff = now.saturating_sub(secs);
        if diff < 60 {
            "только что".to_owned()
        } else if diff < 3600 {
            format!("{} мин назад", diff / 60)
        } else if diff < 86_400 {
            format!("{} ч назад", diff / 3600)
        } else {
            format!("{} дн назад", diff / 86_400)
        }
    }
}

pub fn inspect_saves(engine_kind: EngineKind, game_dir: Option<&Path>) -> SaveOverview {
    let dhome = darner_home().join("data").join(TITLE_ID);
    let vhome = victory_home().join("data").join(TITLE_ID);
    inspect_saves_at(&dhome, &vhome, engine_kind, game_dir)
}

pub fn inspect_saves_at(
    darner_data_root: &Path,
    victory_data_root: &Path,
    engine_kind: EngineKind,
    game_dir: Option<&Path>,
) -> SaveOverview {
    let (active_engine_label, data_root, other_root) = match engine_kind {
        EngineKind::Extreme => (
            "Extreme (@lirika)".to_owned(),
            darner_data_root.to_path_buf(),
            crate::detect::extreme_home().join("data").join(TITLE_ID),
        ),
        EngineKind::Darner => (
            "ExtremeUtility (Darner)".to_owned(),
            darner_data_root.to_path_buf(),
            victory_data_root.to_path_buf(),
        ),
        EngineKind::Victory => (
            "VIctory".to_owned(),
            victory_data_root.to_path_buf(),
            darner_data_root.to_path_buf(),
        ),
    };

    let saves_dir = data_root.join("saves");
    let storage_dir = data_root.join("storage");
    let player_saves_dir = saves_dir.join(SAVE_PLAYER_XUID).join(SAVE_SCID);
    let share_dir = game_dir.map(|g| g.join("Saves"));
    let alt_data_root = other_root.join("saves").is_dir().then_some(other_root);

    let (save_files, save_bytes, latest_save) = scan_tree(&saves_dir, 6);
    let (stor_files, stor_bytes, latest_stor) = scan_tree(&storage_dir, 6);
    let container_count = count_save_containers(&player_saves_dir);

    let mut backup_count = count_direct_backups(&data_root.join("save-backups"));
    if let Some(ref s) = share_dir {
        backup_count += count_direct_backups(s);
    }

    SaveOverview {
        active_engine_label,
        data_root,
        saves_dir: saves_dir.clone(),
        storage_dir,
        player_saves_dir,
        share_dir,
        alt_data_root,
        saves_exist: saves_dir.is_dir() && (save_files > 0 || container_count > 0),
        container_count,
        file_count: save_files + stor_files,
        total_bytes: save_bytes + stor_bytes,
        backup_count,
        last_modified_secs: match (latest_save, latest_stor) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        },
    }
}

fn count_save_containers(player_dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(player_dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let p = e.path();
            if !p.is_dir() {
                return false;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with("SettingsProfileSettings")
        })
        .count()
}

fn count_direct_backups(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            p.is_dir() || name.ends_with(".zip")
        })
        .count()
}

fn scan_tree(dir: &Path, depth: usize) -> (usize, u64, Option<u64>) {
    if depth == 0 || !dir.is_dir() {
        return (0, 0, None);
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut latest: Option<u64> = None;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                files += 1;
                if let Ok(meta) = entry.metadata() {
                    bytes += meta.len();
                    if let Ok(mtime) = meta.modified()
                        && let Ok(d) = mtime.duration_since(UNIX_EPOCH)
                    {
                        let s = d.as_secs();
                        latest = Some(latest.map_or(s, |cur| cur.max(s)));
                    }
                }
            } else if p.is_dir() && depth > 1 {
                let (cf, cb, cl) = scan_tree(&p, depth - 1);
                files += cf;
                bytes += cb;
                if let Some(s) = cl {
                    latest = Some(latest.map_or(s, |cur| cur.max(s)));
                }
            }
        }
    }
    (files, bytes, latest)
}

/// Creates a clean timestamped folder backup of `saves` + `storage` inside `<GameDir>\Saves`
/// (which Darner's F1 menu `IMPORT SAVE` also recognizes) or fallback `data_root\save-backups`.
pub fn create_save_backup(overview: &SaveOverview) -> Result<PathBuf, String> {
    if !overview.saves_dir.is_dir() && !overview.storage_dir.is_dir() {
        return Err("Сохранения ещё не найдены — запустите игру и сохранитесь хотя бы один раз".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let folder_name = format!("LauncherBackup_{stamp}");

    let target_root = overview
        .share_dir
        .clone()
        .filter(|base| std::fs::create_dir_all(base).is_ok())
        .unwrap_or_else(|| overview.data_root.join("save-backups"));
    std::fs::create_dir_all(&target_root).map_err(|e| format!("mkdir {}: {e}", target_root.display()))?;

    let dest = target_root.join(folder_name);
    std::fs::create_dir_all(&dest).map_err(|e| format!("mkdir {}: {e}", dest.display()))?;

    if overview.saves_dir.is_dir() {
        copy_dir_recursive(&overview.saves_dir, &dest.join("saves"))?;
    }
    if overview.storage_dir.is_dir() {
        copy_dir_recursive(&overview.storage_dir, &dest.join("storage"))?;
    }
    Ok(dest)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    let rd = std::fs::read_dir(src).map_err(|e| format!("readdir {}: {e}", src.display()))?;
    for entry in rd.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            std::fs::copy(&from, &to).map_err(|e| format!("copy {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_and_backs_up_darner_saves_without_crashing() {
        let tmp = std::env::temp_dir().join("extreme_launcher_saves_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let d_root = tmp.join("darner_data").join(TITLE_ID);
        let v_root = tmp.join("victory_data").join(TITLE_ID);
        let game = tmp.join("Game");
        let slot = d_root.join("saves").join(SAVE_PLAYER_XUID).join(SAVE_SCID).join("SGTA60000~1234567890abcdef");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::create_dir_all(d_root.join("storage")).unwrap();
        std::fs::write(slot.join("container.1"), vec![7u8; 4096]).unwrap();
        std::fs::write(d_root.join("storage").join("profile.bin"), vec![9u8; 512]).unwrap();

        let ov = inspect_saves_at(&d_root, &v_root, EngineKind::Darner, Some(&game));
        assert!(ov.saves_exist);
        assert_eq!(ov.container_count, 1);
        assert_eq!(ov.file_count, 2);
        assert_eq!(ov.total_bytes, 4608);
        assert_eq!(ov.preferred_open_dir(), d_root.join("saves").join(SAVE_PLAYER_XUID).join(SAVE_SCID));

        let bkp = create_save_backup(&ov).unwrap();
        assert!(bkp.starts_with(game.join("Saves")));
        assert!(bkp.join("saves").join(SAVE_PLAYER_XUID).join(SAVE_SCID).join("SGTA60000~1234567890abcdef").join("container.1").is_file());
        assert!(bkp.join("storage").join("profile.bin").is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
