use crate::config::DarnerSettings;
use crate::engine::EngineCapabilities;
use crate::logs::LogAnalysis;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportedProfile {
    pub format_version: u32,
    pub app_version: String,
    pub selected_profile: String,
    pub preferred_engine: String,
    pub darner_kv: BTreeMap<String, String>,
    pub bindings_sensitivity: f32,
}

impl ExportedProfile {
    pub fn capture(
        app_version: &str,
        selected_profile: &str,
        preferred_engine: &str,
        darner: &DarnerSettings,
        bindings_sensitivity: f32,
    ) -> Self {
        Self {
            format_version: 1,
            app_version: app_version.to_owned(),
            selected_profile: selected_profile.to_owned(),
            preferred_engine: preferred_engine.to_owned(),
            darner_kv: darner.to_kv_map(),
            bindings_sensitivity,
        }
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("serialize profile: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let parsed: Self = serde_json::from_str(&raw).map_err(|e| format!("JSON профиля: {e}"))?;
        if parsed.darner_kv.is_empty() {
            return Err("Файл профиля пуст или повреждён".into());
        }
        Ok(parsed)
    }

    pub fn apply_to_darner(&self, darner: &mut DarnerSettings) {
        let mut raw = String::new();
        for (k, v) in &self.darner_kv {
            raw.push_str(k);
            raw.push('=');
            raw.push_str(v);
            raw.push('\n');
        }
        darner.parse_text(&raw);
    }
}

/// Builds guaranteed-minimal Safe Mode arguments without touching the user's saved profile.
pub fn build_safe_mode_play_args(caps: &EngineCapabilities) -> Vec<String> {
    let mut args = vec![
        "play".to_owned(),
        "--series-s".to_owned(),
        "--res".to_owned(),
        "1080to1440".to_owned(),
        "--dlss".to_owned(),
        "off".to_owned(),
        "--fps".to_owned(),
        "60".to_owned(),
    ];
    if caps.supports_no_framegen_ready {
        args.push("--no-framegen-ready".into());
    }
    if !caps.supports_set {
        return args;
    }
    let pfx = caps.env_prefix;
    let pairs = [
        (format!("{pfx}_FIRST_START_PRELOAD"), "0"),
        (format!("{pfx}_WAIT_RESIDENT"), "textures"),
        (format!("{pfx}_SUBMIT_SPLIT"), "0"),
        (format!("{pfx}_LEVELS_ON_DEMAND"), "0"),
        (format!("{pfx}_TEXTURE_QUALITY"), "low"),
        (format!("{pfx}_MENU_S_RES"), "540"),
        (format!("{pfx}_MENU_RT"), "off"),
        (format!("{pfx}_WINDOWS_BAR_MB"), "0"),
        (format!("{pfx}_RAM_TRIM"), "soft"),
    ];
    for (k, v) in pairs {
        args.push("--set".into());
        args.push(format!("{k}={v}"));
    }
    args
}

#[derive(Clone, Debug)]
pub struct SessionMiniReport {
    pub healthy: bool,
    pub headline: String,
    pub detail: String,
}

/// Generates a compact human-readable post-session verdict from exit status and parsed game log.
pub fn build_session_mini_report(exit_code: Option<i32>, analysis: Option<&LogAnalysis>) -> SessionMiniReport {
    if let Some(code) = exit_code
        && code != 0
    {
        return SessionMiniReport {
            healthy: false,
            headline: format!("Сессия завершилась с ошибкой (код {code})"),
            detail: "Откройте «Журналы и FPS» или попробуйте «Аварийный запуск (Safe Mode)».".into(),
        };
    }

    let Some(a) = analysis else {
        return SessionMiniReport {
            healthy: true,
            headline: "Сессия завершена штатно".into(),
            detail: "Откройте «Журналы и FPS» для просмотра подробной телеметрии.".into(),
        };
    };

    let fps_str = a
        .gameplay_fps_stats()
        .map(|(avg, _)| {
            if let Some(low1) = a.fps_1pct_low() {
                format!("{avg:.1} FPS (1% low: {low1:.1})")
            } else {
                format!("{avg:.1} FPS в игре")
            }
        })
        .unwrap_or_else(|| "FPS не зафиксирован (короткая сессия)".to_owned());

    let p95_note = a
        .frame_ms_p95()
        .map(|p95| format!(" · P95={p95:.1} мс"))
        .unwrap_or_default();
    let hitch_note = if a.longest_hitch_ms >= 80.0 {
        format!(" · макс. спайк {:.0} мс", a.longest_hitch_ms)
    } else {
        String::new()
    };

    if a.no_room_count >= 3 {
        SessionMiniReport {
            healthy: false,
            headline: format!("{fps_str} · Переполнение VRAM (no room ×{})", a.no_room_count),
            detail: format!("Узкое место: {}. Рекомендуется Low-текстуры на картах 8 ГБ.", a.bottleneck_summary()),
        }
    } else if a.over_50ms_samples >= 8 {
        SessionMiniReport {
            healthy: false,
            headline: format!("{fps_str} · Обнаружены фризы (>50 мс: {}){hitch_note}", a.over_50ms_samples),
            detail: format!(
                "Узкое место: {}{p95_note}. Включите LARP_COPY_MEMO, шардирование дескрипторов или LARP_PIPELINE_WAIT_MS=8.",
                a.bottleneck_summary()
            ),
        }
    } else {
        SessionMiniReport {
            healthy: true,
            headline: format!("Сессия прошла гладко · {fps_str}"),
            detail: format!(
                "Очередь VRAM без задержек (no room=0, ошибок={}){p95_note}{hitch_note}.",
                a.error_lines.len()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::EngineKind;

    #[test]
    fn exported_profile_roundtrip_and_safe_mode_args_work() {
        let mut cfg = DarnerSettings::default();
        cfg.texture_quality = "medium".into();
        cfg.s_res = "720".into();

        let exp = ExportedProfile::capture("2.0.0-beta.3", "high", "darner", &cfg, 0.25);
        let tmp = std::env::temp_dir().join("extreme_launcher_profile_test.gta6profile.json");
        exp.save_to_file(&tmp).unwrap();
        let loaded = ExportedProfile::load_from_file(&tmp).unwrap();
        let mut target = DarnerSettings::default();
        loaded.apply_to_darner(&mut target);
        assert_eq!(target.texture_quality, "medium");
        assert_eq!(target.s_res, "720");
        assert!((loaded.bindings_sensitivity - 0.25).abs() < 0.001);
        let _ = std::fs::remove_file(&tmp);

        let caps = EngineCapabilities::conservative_for(EngineKind::Darner);
        let safe_args = build_safe_mode_play_args(&caps).join(" ");
        assert!(safe_args.contains("--dlss off"));
        assert!(!safe_args.contains("--reflex"));
        assert!(safe_args.contains("DARNER_TEXTURE_QUALITY=low"));
        assert!(safe_args.contains("DARNER_WAIT_RESIDENT=textures"));
    }

    #[test]
    fn post_session_mini_report_summarizes_clean_and_oom_runs() {
        let clean = LogAnalysis {
            fps_entries: vec![(35.0, 28.0, Some(9000)), (36.0, 27.0, Some(9100)), (34.0, 29.0, Some(9200)), (35.0, 28.0, Some(9300))],
            fps_samples: vec![35.0, 36.0, 34.0, 35.0],
            ..Default::default()
        };
        let r_ok = build_session_mini_report(Some(0), Some(&clean));
        assert!(r_ok.healthy);
        assert!(r_ok.headline.contains("гладко"));

        let bad = LogAnalysis {
            no_room_count: 7,
            ..clean
        };
        let r_bad = build_session_mini_report(Some(0), Some(&bad));
        assert!(!r_bad.healthy);
        assert!(r_bad.headline.contains("VRAM"));
    }
}
