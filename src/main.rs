#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod addons;
mod bindings;
mod config;
mod debug_log;
mod detect;
mod diagnostics;
mod engine;
mod faq;
mod hardware;
mod logs;
mod optimizers;
mod profiles;
mod runner;
mod saves;
mod security;
mod theme;
mod trainer;
mod ui_appearance;
mod ui_faq;
mod updater;
mod xml_settings;

use addons::{AddonsOverview, ensure_mods_dir, inspect_addons, install_mod_file, toggle_mod_enabled};
use bindings::{BindingGroup, BindingsProfile, GAMEPAD_BUTTONS, capture_egui_input, poll_first_xinput};
use config::{CalibrationResult, DarnerSettings, ProfilePreset};
use debug_log::DebugLogger;
use detect::{
    CURRENT_CONFIG_SCHEMA, CacheStats, DetectedInstallation, EngineKind, LauncherConfig,
    SharedSmartScan, auto_detect_game_dir, clear_warmed_marks, collect_cache_stats, darner_home,
    inspect_installation, validate_game_dir, write_preload_warmed_marker,
};
use diagnostics::{
    DiagnosticAction, DiagnosticHint, DiagnosticSeverity, build_support_report, diagnose_analysis,
    diagnose_log_text,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, pos2, vec2};
use engine::{
    KernelBinaryInfo, PreloadPreserveStatus, inspect_available_kernels, probe_engine_capabilities,
    sync_warmed_mark_for_active_core,
};
use faq::{FaqCategory, FaqJump};
use hardware::{GpuVendor, HardwareMonitor, HardwareSnapshot};
use logs::{LogAnalysis, LogEntry, analyze_log, list_logs};
use optimizers::{OptimizerAction, build_optimizer_command, materialize_optimizers};
use profiles::{ExportedProfile, SessionMiniReport, build_safe_mode_play_args, build_session_mini_report};
use runner::SharedConsole;
use saves::{SaveOverview, create_save_backup, inspect_saves};
use security::{IntegrityReport, verify_installation_integrity};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use trainer::{
    TrainerStatus, activate_trainer, deactivate_trainer, inject_trainer_async, inspect_trainer,
    purge_trainer_completely,
};
use theme::{
    APPLE_AMBER, APPLE_BLUE, APPLE_GREEN, APPLE_RED, EffectStyle, INK_MUTED, INK_PRIMARY,
    INK_SECONDARY, apple_cta_button, apple_danger_button, apple_radio_row, apple_slider_f32,
    apple_slider_u32, apple_switch, beta_badge_with_popover, bold_family, card_fill,
    detect_windows_light_theme, display_family, fps_sparkline, group_header, hairline,
    inset_hairline, kpi_metric, load_background_texture, page_title, paint_ambient_effects,
    paint_app_emblem, paint_background_cover, paint_procedural_wallpaper, paint_sidebar_glyph,
    row_action_button, segmented_control, segmented_str, setting_row, setting_row_tagged,
    settings_group, status_dot, status_dot_wrapped, telegram_pill_button,
};
use ui_appearance::{OnboardingEvent, WallpaperAction};
use updater::{APP_VERSION, KernelUpdatePhase, OtaChannel, SharedUpdater, UpdatePhase};

const TELEGRAM_URL: &str = "https://t.me/uslirika";
use xml_settings::GameXmlSettings;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Engine,
    GraphicsXml,
    Controls,
    ShadersTools,
    LogsDiag,
    Appearance,
    Faq,
    Experimental,
    Settings,
}

impl Tab {
    const STANDARD: [(Self, &str); 9] = [
        (Self::Home, "Обзор и запуск"),
        (Self::Engine, "ExtremeUtility"),
        (Self::GraphicsXml, "Графика (XML)"),
        (Self::Controls, "Управление"),
        (Self::ShadersTools, "Оптимизация и кэш"),
        (Self::LogsDiag, "Журналы и FPS"),
        (Self::Appearance, "Темы и вид"),
        (Self::Faq, "F.A.Q и Справка"),
        (Self::Settings, "Настройки"),
    ];

    const EXPERT: [(Self, &str); 10] = [
        (Self::Home, "Обзор и запуск"),
        (Self::Engine, "ExtremeUtility"),
        (Self::GraphicsXml, "Графика (XML)"),
        (Self::Controls, "Управление"),
        (Self::ShadersTools, "Оптимизация и кэш"),
        (Self::LogsDiag, "Журналы и FPS"),
        (Self::Appearance, "Темы и вид"),
        (Self::Faq, "F.A.Q и Справка"),
        (Self::Experimental, "Экспериментально"),
        (Self::Settings, "Настройки"),
    ];

    fn visible_list(expert_mode: bool) -> &'static [(Self, &'static str)] {
        if expert_mode { &Self::EXPERT } else { &Self::STANDARD }
    }

    const fn glyph_id(self) -> usize {
        match self {
            Self::Home => 0,
            Self::Engine => 1,
            Self::GraphicsXml => 2,
            Self::Controls => 3,
            Self::ShadersTools => 4,
            Self::LogsDiag => 5,
            Self::Appearance => 6,
            Self::Faq => 7,
            Self::Settings => 8,
            Self::Experimental => 9,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BetaAgreementChoice {
    Unselected,
    Accepted,
    Declined,
}

impl BetaAgreementChoice {
    const fn can_continue(self) -> bool {
        matches!(self, Self::Accepted)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EngineSubTab {
    Render,
    Advanced,
    Guide,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolsSubTab {
    CacheOptimize,
    ModsAddons,
}

struct LauncherApp {
    tab: Tab,
    engine_subtab: EngineSubTab,
    tools_subtab: ToolsSubTab,
    engine_expert_mode: bool,
    lcfg: LauncherConfig,
    engine_kind: EngineKind,
    install: Option<DetectedInstallation>,
    path_input: String,
    editing_path: bool,
    darner: DarnerSettings,
    xml: GameXmlSettings,
    bindings: BindingsProfile,
    hw_mon: HardwareMonitor,
    hw: HardwareSnapshot,
    cache: CacheStats,
    saves: SaveOverview,
    last_refresh: Instant,
    console: SharedConsole,
    task_was_running: bool,
    last_task_was_game: bool,
    last_task_was_preload: bool,
    last_task_was_clear_cache: bool,
    game_session_started_at: Option<SystemTime>,
    logger: DebugLogger,
    updater: SharedUpdater,
    ota_exit_triggered: bool,
    kernel_ota_handled: bool,
    scanner: SharedSmartScan,
    scan_handled: bool,
    discovered_installs: Vec<DetectedInstallation>,
    show_console: bool,
    show_about: bool,
    show_beta_gate: bool,
    show_onboarding: bool,
    onboarding_step: usize,
    beta_choice: BetaAgreementChoice,
    sys_is_light: bool,
    show_surface_tint: bool,
    faq_category: FaqCategory,
    faq_query: String,
    anim_started: Instant,
    bg_texture: Option<egui::TextureHandle>,
    last_opt_summary: Option<String>,
    status_toast: Option<(String, Color32, Instant)>,
    rebinding_idx: Option<usize>,
    confirm_clear_shaders: bool,
    log_entries: Vec<LogEntry>,
    selected_log_idx: usize,
    log_analysis: Option<LogAnalysis>,
    diag_hints: Vec<DiagnosticHint>,
    log_filter: String,
    integrity: IntegrityReport,
    addons: AddonsOverview,
    kernels: Vec<KernelBinaryInfo>,
    trainer: TrainerStatus,
    last_disk_refresh: Instant,
    expert_gate_started: Option<Instant>,
    custom_env_key: String,
    custom_env_val: String,
    last_mini_report: Option<SessionMiniReport>,
    capture_out: Option<PathBuf>,
    capture_frames: u32,
}

impl LauncherApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start_tab: Tab,
        start_tools_subtab: ToolsSubTab,
        show_about: bool,
        show_beta_gate: bool,
        show_onboarding_flag: bool,
        capture_expert_gate: bool,
        capture_bg: Option<PathBuf>,
        capture_out: Option<PathBuf>,
    ) -> Self {
        theme::setup_theme(&cc.egui_ctx);

        let mut lcfg = LauncherConfig::load();
        if let Some(bg_override) = capture_bg {
            lcfg.background_image = Some(bg_override);
        }
        let sys_is_light = detect_windows_light_theme();
        let _ = theme::sync_theme(&cc.egui_ctx, &lcfg.theme, sys_is_light);
        let log_path = debug_log::resolve_debug_log_path();
        let logger = DebugLogger::init(log_path, lcfg.debug_log_enabled, APP_VERSION);

        let detected = auto_detect_game_dir(lcfg.game_dir.as_deref());
        let install = detected.as_deref().map(inspect_installation);
        let has_extreme_core = install.as_ref().is_some_and(|i| i.extreme_exe.is_some());
        let mut engine_kind = match lcfg.preferred_engine.as_deref() {
            Some("extreme") => EngineKind::Extreme,
            Some("darner") => EngineKind::Darner,
            Some("victory") => EngineKind::Victory,
            _ => {
                if has_extreme_core {
                    EngineKind::Extreme
                } else {
                    EngineKind::Darner
                }
            }
        };
        if lcfg.config_schema_version < 8 && has_extreme_core {
            engine_kind = EngineKind::Extreme;
            lcfg.preferred_engine = Some("extreme".into());
            lcfg.config_schema_version = 8;
        }
        if let Some(ref inst) = install {
            lcfg.game_dir = Some(inst.game_dir.clone());
            if capture_out.is_none() {
                let _ = lcfg.save();
            }
        }

        let path_input = install
            .as_ref()
            .map(|i| i.game_dir.display().to_string())
            .unwrap_or_default();

        let mut darner = install
            .as_ref()
            .map(|i| DarnerSettings::load_from_file(&i.settings_txt))
            .unwrap_or_default();
        let xml = install
            .as_ref()
            .map(|i| GameXmlSettings::load_from_paths(&i.game_xml_darner, &i.game_xml_victory))
            .unwrap_or_default();
        let mut bindings = install
            .as_ref()
            .map(|i| BindingsProfile::load_from_file(&i.bindings_ini))
            .unwrap_or_default();
        if capture_out.is_none()
            && lcfg.config_schema_version < CURRENT_CONFIG_SCHEMA
            && bindings.needs_v230_desync_migration()
        {
            bindings = BindingsProfile::pc_gta_recommended();
            if let Some(ref inst) = install {
                let _ = bindings.save_to_file(&inst.bindings_ini);
            }
            logger.info("Авто-миграция раскладки bindings.ini (исправлен рассинхрон Shift/Space/Ctrl -> стандарт GTA 6 + угон + авиация)");
        }

        let mut hw_mon = HardwareMonitor::new();
        let hw = hw_mon.sample(install.as_ref().map(|i| i.game_dir.as_path()));
        if capture_out.is_none() {
            sync_or_migrate_darner_settings(
                &mut lcfg,
                &mut darner,
                install.as_ref(),
                &hw,
                &logger,
            );
            // Two-way reverse sync on startup: if the user edited F10 `settings.ini` inside
            // Extreme more recently than `settings.txt`, pull those live F10 tweaks back.
            if engine_kind == EngineKind::Extreme
                && let Some(ref inst) = install
                && inst.extreme_settings_ini.is_file()
            {
                let ini_newer = match (
                    std::fs::metadata(&inst.extreme_settings_ini).and_then(|m| m.modified()),
                    std::fs::metadata(&inst.settings_txt).and_then(|m| m.modified()),
                ) {
                    (Ok(a), Ok(b)) => a > b,
                    (Ok(_), Err(_)) => true,
                    _ => false,
                };
                if ini_newer {
                    let pulled = darner.sync_from_extreme_settings_ini(&inst.extreme_settings_ini);
                    if pulled > 0 {
                        let clamped = darner.enforce_profile_hardware_safety(&hw, &lcfg.selected_profile);
                        let _ = darner.save_to_file(&inst.settings_txt);
                        if clamped {
                            let _ = darner.save_extreme_settings_ini(&inst.extreme_settings_ini);
                        }
                        logger.info(&format!(
                            "Двусторонняя синхронизация F10: подхвачено {pulled} изменённых параметров из settings.ini{}",
                            if clamped { " (ограничены небезопасные настройки VRAM для текущего профиля)" } else { "" }
                        ));
                    }
                }
            }
        }
        let active_exe = install.as_ref().and_then(|i| i.engine_exe(&engine_kind));
        let mut carried_over_core = false;
        if capture_out.is_none()
            && let PreloadPreserveStatus::CarriedOverToNewCore(ref hash) =
                sync_warmed_mark_for_active_core(active_exe, lcfg.preserve_preload_on_update)
        {
            carried_over_core = true;
            logger.info(&format!(
                "Прогрев автоматически перенесён на обновлённую сборку/ядро ({hash}) — повторный preload не требуется"
            ));
        }
        let mut cache = collect_cache_stats(install.as_ref());
        cache.carried_over_core = carried_over_core;
        let saves = inspect_saves(engine_kind, install.as_ref().map(|i| i.game_dir.as_path()));
        logger.log_hardware(&hw, &cache, install.as_ref().map(|i| i.game_dir.as_path()));

        let updater = SharedUpdater::default();
        if capture_out.is_none() {
            updater.check_async(
                lcfg.ota_channel,
                install.as_ref().map(|i| i.game_dir.clone()),
                logger.clone(),
                true,
            );
        }
        let integrity = verify_installation_integrity(install.as_ref(), &engine_kind, false);
        let addons = inspect_addons(install.as_ref().map(|i| i.game_dir.as_path()));
        let kernels = inspect_available_kernels(install.as_ref().map(|i| i.game_dir.as_path()));
        let trainer = inspect_trainer(
            install.as_ref().map(|i| i.game_dir.as_path()),
            lcfg.trainer_source_dir.as_deref(),
        );
        if trainer.installed {
            lcfg.trainer_active = true;
        }
        if start_tab == Tab::Experimental && capture_out.is_some() {
            lcfg.expert_mode = true;
        }

        let log_entries = list_logs(&darner_home().join("logs"));
        let log_analysis = log_entries.first().and_then(|e| analyze_log(&e.path).ok());
        let last_mini_report = log_analysis.as_ref().map(|a| build_session_mini_report(None, Some(a)));
        let diag_hints = log_analysis
            .as_ref()
            .map(diagnose_analysis)
            .unwrap_or_default();
        let bg_texture = lcfg
            .background_image
            .as_deref()
            .and_then(|p| load_background_texture(&cc.egui_ctx, p).ok());

        let show_onboarding = show_onboarding_flag || (!lcfg.onboarding_done && capture_out.is_none());

        Self {
            tab: start_tab,
            engine_subtab: EngineSubTab::Render,
            tools_subtab: start_tools_subtab,
            engine_expert_mode: false,
            lcfg,
            engine_kind,
            install,
            path_input,
            editing_path: false,
            darner,
            xml,
            bindings,
            hw_mon,
            hw,
            cache,
            saves,
            last_refresh: Instant::now(),
            console: SharedConsole::with_logger(logger.clone()),
            task_was_running: false,
            last_task_was_game: false,
            last_task_was_preload: false,
            last_task_was_clear_cache: false,
            game_session_started_at: None,
            logger,
            updater,
            ota_exit_triggered: false,
            kernel_ota_handled: false,
            scanner: SharedSmartScan::default(),
            scan_handled: true,
            discovered_installs: Vec::new(),
            show_console: false,
            show_about,
            show_beta_gate,
            show_onboarding,
            onboarding_step: 0,
            beta_choice: BetaAgreementChoice::Unselected,
            sys_is_light,
            show_surface_tint: false,
            faq_category: FaqCategory::All,
            faq_query: String::new(),
            anim_started: Instant::now(),
            bg_texture,
            last_opt_summary: None,
            status_toast: None,
            rebinding_idx: None,
            confirm_clear_shaders: false,
            log_entries,
            selected_log_idx: 0,
            log_analysis,
            diag_hints,
            log_filter: String::new(),
            integrity,
            addons,
            kernels,
            trainer,
            last_disk_refresh: Instant::now(),
            expert_gate_started: if capture_expert_gate { Some(Instant::now()) } else { None },
            custom_env_key: "DARNER_".to_owned(),
            custom_env_val: "1".to_owned(),
            last_mini_report,
            capture_out,
            capture_frames: 0,
        }
    }

    fn notify(&mut self, msg: impl Into<String>, color: Color32) {
        let text = msg.into();
        if color == APPLE_RED {
            self.logger.error(&text);
        } else if color == APPLE_AMBER {
            self.logger.warn(&text);
        } else {
            self.logger.info(&text);
        }
        self.status_toast = Some((text, color, Instant::now()));
    }

    fn reload_installation(&mut self, dir: PathBuf) {
        let valid = validate_game_dir(&dir);
        let target = valid.unwrap_or(dir);
        let inst = inspect_installation(&target);
        self.path_input = inst.game_dir.display().to_string();
        self.editing_path = false;
        if inst.is_valid() {
            self.lcfg.game_dir = Some(inst.game_dir.clone());
            if self.engine_kind != EngineKind::Extreme && inst.extreme_exe.is_some() && self.lcfg.preferred_engine.is_none() {
                self.engine_kind = EngineKind::Extreme;
            }
            let _ = self.lcfg.save();
            self.notify("Путь к игре сохранён", APPLE_GREEN);
        } else {
            self.notify("В папке нет Extreme.exe / ExtremeUtility.exe или game_scarlett_master.exe", APPLE_AMBER);
        }
        self.darner = DarnerSettings::load_from_file(&inst.settings_txt);
        self.xml = GameXmlSettings::load_from_paths(&inst.game_xml_darner, &inst.game_xml_victory);
        self.bindings = BindingsProfile::load_from_file(&inst.bindings_ini);
        let active_exe = inst.engine_exe(&self.engine_kind).map(PathBuf::from);
        self.install = Some(inst);
        self.refresh_stats();
        if let PreloadPreserveStatus::CarriedOverToNewCore(hash) =
            sync_warmed_mark_for_active_core(active_exe.as_deref(), self.lcfg.preserve_preload_on_update)
        {
            self.cache = collect_cache_stats(self.install.as_ref());
            self.cache.carried_over_core = true;
            self.notify(format!("Прогрев перенесён на новое ядро ({hash})"), APPLE_GREEN);
        }
        sync_or_migrate_darner_settings(
            &mut self.lcfg,
            &mut self.darner,
            self.install.as_ref(),
            &self.hw,
            &self.logger,
        );
        self.integrity = verify_installation_integrity(self.install.as_ref(), &self.engine_kind, false);
        self.addons = inspect_addons(self.install.as_ref().map(|i| i.game_dir.as_path()));
        self.kernels = inspect_available_kernels(self.install.as_ref().map(|i| i.game_dir.as_path()));
        self.refresh_trainer_status();
    }

    fn refresh_trainer_status(&mut self) {
        self.trainer = inspect_trainer(
            self.install.as_ref().map(|i| i.game_dir.as_path()),
            self.lcfg.trainer_source_dir.as_deref(),
        );
        if self.trainer.installed != self.lcfg.trainer_active {
            self.lcfg.trainer_active = self.trainer.installed;
            if self.capture_out.is_none() {
                let _ = self.lcfg.save();
            }
        }
    }

    fn refresh_hw_only(&mut self) {
        self.sys_is_light = detect_windows_light_theme();
        self.hw = self.hw_mon.sample_fast();
        self.last_refresh = Instant::now();
    }

    fn refresh_stats(&mut self) {
        self.sys_is_light = detect_windows_light_theme();
        self.hw = self.hw_mon.sample_with_disks(
            self.install.as_ref().map(|i| i.game_dir.as_path()),
            true,
        );
        self.last_refresh = Instant::now();
        let carried = self.cache.carried_over_core;
        self.cache = collect_cache_stats(self.install.as_ref());
        self.cache.carried_over_core = carried;
        self.saves = inspect_saves(self.engine_kind, self.install.as_ref().map(|i| i.game_dir.as_path()));
        self.log_entries = list_logs(&darner_home().join("logs"));
        if !self.xml.loaded
            && let Some(ref inst) = self.install
            && (inst.game_xml_darner.is_file() || inst.game_xml_victory.is_file())
        {
            self.xml = GameXmlSettings::load_from_paths(&inst.game_xml_darner, &inst.game_xml_victory);
        }
        self.last_disk_refresh = Instant::now();
    }

    fn save_all_configs(&mut self) -> Result<(), String> {
        let Some(ref inst) = self.install else {
            return Err("Сначала укажите папку с игрой".into());
        };
        self.darner.save_to_file(&inst.settings_txt)?;
        self.bindings.save_to_file(&inst.bindings_ini)?;
        let wheel_inv = self
            .darner
            .extra
            .get("LARP_WHEEL_SCROLL_INVERT")
            .is_some_and(|v| v == "1");
        self.bindings.save_extreme_controls_ini(
            self.darner.mouse_sens,
            self.darner.wheel_sens,
            self.darner.invert_y,
            wheel_inv,
            self.darner.vehicle_autocenter_off,
            self.darner.keyboard_driving,
            self.darner.flight_mouse,
            self.darner.lmb_melee,
            &inst.controls_ini,
        )?;
        self.darner.save_extreme_settings_ini(&inst.extreme_settings_ini)?;
        let _ = self.xml.save_to_paths(&inst.game_xml_darner, &inst.game_xml_victory)?;
        self.lcfg.preferred_engine = Some(match self.engine_kind {
            EngineKind::Extreme => "extreme".into(),
            EngineKind::Darner => "darner".into(),
            EngineKind::Victory => "victory".into(),
        });
        self.lcfg.save()?;
        Ok(())
    }

    fn launch_game(&mut self) {
        self.launch_session(false);
    }

    fn launch_safe_mode(&mut self) {
        self.launch_session(true);
    }

    fn launch_session(&mut self, safe_mode: bool) {
        let Some(ref inst) = self.install else {
            self.notify("Папка игры не найдена", APPLE_RED);
            return;
        };
        if !inst.is_valid() {
            self.notify("В выбранной папке не хватает ExtremeUtility.exe (darner.exe) или game_scarlett_master.exe", APPLE_RED);
            return;
        }
        if self.hw.running_game.is_some() {
            self.notify("Игра уже запущена", APPLE_AMBER);
            return;
        }
        let Some(engine_exe) = inst.engine_exe(&self.engine_kind).map(PathBuf::from) else {
            self.notify("Исполняемый файл движка не найден", APPLE_RED);
            return;
        };
        let game_dir = inst.game_dir.clone();
        let opt_dir = inst.optimize_dir.clone();
        let title_exe = inst
            .title_exe
            .clone()
            .unwrap_or_else(|| game_dir.join("game_scarlett_master.exe"));
        let controls_ini = inst.controls_ini.clone();

        if !safe_mode
            && self.lcfg.auto_sync_settings
            && let Err(e) = self.save_all_configs()
        {
            self.notify(format!("Не удалось сохранить настройки: {e}"), APPLE_RED);
            return;
        }
        let is_darner = engine_exe
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("darner.exe") || n.eq_ignore_ascii_case("extremeutility.exe"));

        if let PreloadPreserveStatus::CarriedOverToNewCore(hash) =
            sync_warmed_mark_for_active_core(Some(&engine_exe), self.lcfg.preserve_preload_on_update)
        {
            self.cache.carried_over_core = true;
            self.cache.current_exe_warmed = true;
            self.logger.info(&format!("Прогрев автоматически сохранён для ядра {hash}"));
        }

        let caps = probe_engine_capabilities(&engine_exe);
        let (args, envs) = if caps.kind == EngineKind::Extreme {
            let dhome = darner_home();
            let data_dir = dhome.join("data");
            let cache_dir = dhome.join("cache-extreme");
            if safe_mode {
                self.logger.info("Запуск Extreme в аварийном режиме (Safe Mode): профиль не изменён");
                let args = vec![
                    "run".to_owned(),
                    title_exe.display().to_string(),
                    "--execute".to_owned(),
                    "--console".to_owned(),
                    "series-s".to_owned(),
                ];
                let envs = vec![
                    ("LARP_GAME_DIR".into(), game_dir.display().to_string()),
                    ("LARP_DATA_DIR".into(), data_dir.display().to_string()),
                    ("LARP_CACHE_DIR".into(), cache_dir.display().to_string()),
                    ("LARP_DISPLAY_MODE".into(), "windowed".into()),
                    ("LARP_RESOLUTION".into(), "1280x720".into()),
                    ("LARP_UPSCALER".into(), "off".into()),
                    ("LARP_FRAME_GENERATION".into(), "off".into()),
                ];
                (args, envs)
            } else {
                self.darner.build_extreme_launch(
                    &title_exe,
                    &game_dir,
                    &data_dir,
                    &cache_dir,
                    &controls_ini,
                    self.lcfg.preserve_shaders_on_core_change,
                    self.lcfg.trainer_active,
                    false,
                )
            }
        } else if safe_mode {
            self.logger.info("Запуск в аварийном режиме (Safe Mode): сохранённый профиль не изменён");
            (build_safe_mode_play_args(&caps), Vec::new())
        } else {
            if !caps.supports_reflex && matches!(self.darner.reflex.as_str(), "on" | "boost") {
                self.logger.info("Ядро не поддерживает --reflex: флаг пропущен для совместимости со сборкой");
            }
            (
                self.darner.build_play_args_for_caps(
                    is_darner,
                    &caps,
                    self.lcfg.preserve_shaders_on_core_change,
                ),
                Vec::new(),
            )
        };
        let deep_opt = !safe_mode && self.lcfg.deep_optimize_session;
        let apply_nv = !safe_mode
            && self.lcfg.apply_nv_profile_on_launch
            && self.hw.gpu_vendor == GpuVendor::Nvidia
            && caps.supports_nv_profile;

        let inj_target = engine_exe
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Extreme.exe")
            .to_owned();

        self.last_task_was_game = true;
        self.last_task_was_preload = false;
        self.last_task_was_clear_cache = false;
        self.game_session_started_at = Some(SystemTime::now());
        self.show_console = true;
        let game_pid = runner::spawn_game_session(
            self.console.clone(),
            engine_exe,
            game_dir,
            args,
            envs,
            opt_dir,
            deep_opt,
            apply_nv,
            self.hw.clone(),
        );
        if !safe_mode
            && self.lcfg.trainer_active
            && self.lcfg.trainer_auto_inject
            && let Some(inj_exe) = self.trainer.injector_exe()
        {
            inject_trainer_async(self.console.clone(), inj_exe, inj_target, 5, Some(game_pid));
        }
        self.notify(
            if safe_mode {
                "Аварийный запуск (Safe Mode) — сохранённый профиль не затронут"
            } else if self.lcfg.trainer_active && self.lcfg.trainer_auto_inject {
                "Сессия запускается · автоподключение CptnTrainer (F5 / RB+A)"
            } else {
                "Сессия запускается"
            },
            if safe_mode { APPLE_AMBER } else { APPLE_GREEN },
        );
    }

    fn activate_trainer_action(&mut self, pick_folder: bool) {
        let Some(game_dir) = self.install.as_ref().map(|i| i.game_dir.clone()) else {
            self.notify("Сначала выберите папку игры", APPLE_RED);
            return;
        };
        let install_res = if pick_folder {
            let Some(src_dir) = rfd::FileDialog::new().pick_folder() else {
                self.notify("Папка с CptnTrainer-Injector.exe и CptnTrainer.dll не выбрана", APPLE_AMBER);
                return;
            };
            let res = activate_trainer(&game_dir, &src_dir);
            if res.is_ok() && !src_dir.to_string_lossy().ends_with(trainer::TRAINER_DISABLED_DIR_NAME) {
                self.lcfg.trainer_source_dir = Some(src_dir);
            }
            res
        } else if let Some(src_dir) = self
            .trainer
            .source_dir
            .clone()
            .filter(|d| !d.to_string_lossy().ends_with(trainer::TRAINER_DISABLED_DIR_NAME))
        {
            activate_trainer(&game_dir, &src_dir)
        } else {
            trainer::activate_embedded_trainer(&game_dir)
        };

        match install_res {
            Ok(installed_at) => {
                self.lcfg.trainer_active = true;
                let _ = self.lcfg.save();
                self.refresh_trainer_status();
                self.logger.info(&format!("CptnTrainer активирован в {}", installed_at.display()));
                self.notify("Трейнер CptnTrainer активирован (F5 или RB+A в игре)", APPLE_GREEN);
                if let Some((pid, ref pname)) = self.hw.running_game
                    && let Some(inj) = self.trainer.injector_exe()
                {
                    self.show_console = true;
                    inject_trainer_async(self.console.clone(), inj, pid.to_string(), 0, None);
                    self.notify(format!("Внедрение CptnTrainer в {pname} (PID {pid})..."), APPLE_BLUE);
                }
            }
            Err(e) => self.notify(format!("Ошибка активации трейнера: {e}"), APPLE_RED),
        }
    }

    fn deactivate_trainer_action(&mut self, purge: bool) {
        let Some(game_dir) = self.install.as_ref().map(|i| i.game_dir.clone()) else {
            self.notify("Папка игры не найдена", APPLE_RED);
            return;
        };
        let res = if purge {
            purge_trainer_completely(&game_dir)
        } else {
            deactivate_trainer(&game_dir)
        };
        match res {
            Ok(()) => {
                self.lcfg.trainer_active = false;
                let _ = self.lcfg.save();
                self.refresh_trainer_status();
                if self.hw.running_game.is_some() {
                    self.notify(
                        "Трейнер безопасно убран (.disabled). Уже загруженная DLL выгрузится после перезапуска игры.",
                        APPLE_AMBER,
                    );
                } else {
                    self.notify(
                        if purge {
                            "Файлы CptnTrainer полностью удалены из папки игры"
                        } else {
                            "Трейнер безопасно деактивирован (перенесён в CptnTrainer.disabled)"
                        },
                        APPLE_GREEN,
                    );
                }
            }
            Err(e) => self.notify(format!("Ошибка деактивации: {e}"), APPLE_RED),
        }
    }

    fn inject_trainer_now(&mut self) {
        let Some(inj) = self.trainer.injector_exe() else {
            self.notify("Сначала активируйте CptnTrainer", APPLE_AMBER);
            return;
        };
        let Some((pid, ref pname)) = self.hw.running_game else {
            self.notify("Сначала запустите игру, затем нажмите «Внедрить сейчас»", APPLE_AMBER);
            return;
        };
        self.show_console = true;
        inject_trainer_async(self.console.clone(), inj, pid.to_string(), 0, None);
        self.notify(format!("Инжект CptnTrainer в {pname} (PID {pid})..."), APPLE_GREEN);
    }

    fn export_profile_dialog(&mut self) {
        let engine_id = match self.engine_kind {
            EngineKind::Extreme => "extreme",
            EngineKind::Darner => "darner",
            EngineKind::Victory => "victory",
        };
        let default_name = format!("gta6-{}.gta6profile.json", self.lcfg.selected_profile);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("GTA 6 Profile", &["json"])
            .save_file()
        else {
            return;
        };
        let profile = ExportedProfile::capture(
            APP_VERSION,
            &self.lcfg.selected_profile,
            engine_id,
            &self.darner,
            self.bindings.sensitivity,
        );
        match profile.save_to_file(&path) {
            Ok(()) => self.notify(
                format!("Профиль экспортирован: {}", path.file_name().and_then(|s| s.to_str()).unwrap_or("файл")),
                APPLE_GREEN,
            ),
            Err(e) => self.notify(format!("Ошибка экспорта: {e}"), APPLE_RED),
        }
    }

    fn import_profile_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("GTA 6 Profile", &["json"])
            .pick_file()
        else {
            return;
        };
        match ExportedProfile::load_from_file(&path) {
            Ok(p) => {
                p.apply_to_darner(&mut self.darner);
                self.lcfg.selected_profile = p.selected_profile.clone();
                if p.bindings_sensitivity > 0.0 {
                    self.bindings.sensitivity = p.bindings_sensitivity.clamp(0.1, 10.0);
                }
                let _ = self.save_all_configs();
                self.notify(
                    format!("Профиль «{}» (v{}) импортирован", p.selected_profile, p.app_version),
                    APPLE_GREEN,
                );
            }
            Err(e) => self.notify(format!("Ошибка импорта: {e}"), APPLE_RED),
        }
    }

    fn safe_preload_jobs(&self) -> usize {
        if self.hw.ram_total_gb > 0.0 && self.hw.ram_total_gb <= 16.5 {
            self.hw.logical_threads.clamp(2, 4)
        } else {
            self.hw.logical_threads.clamp(2, 8)
        }
    }

    fn run_darner_cli(&mut self, title: &str, args: Vec<String>) {
        let Some(ref inst) = self.install else {
            self.notify("Сначала укажите папку игры", APPLE_RED);
            return;
        };
        let Some(mut exe) = inst.engine_exe(&self.engine_kind).map(PathBuf::from).or_else(|| inst.darner_exe.clone()) else {
            self.notify("В папке игры отсутствует Extreme.exe / ExtremeUtility.exe", APPLE_RED);
            return;
        };
        let cmd = args.first().map(String::as_str);
        let mut caps = probe_engine_capabilities(&exe);
        let safe_jobs = self.safe_preload_jobs();
        if caps.kind == EngineKind::Extreme {
            match cmd {
                Some("preload") => {
                    let title_exe = inst
                        .title_exe
                        .clone()
                        .unwrap_or_else(|| inst.game_dir.join("game_scarlett_master.exe"));
                    let dhome = darner_home();
                    let (pre_args, mut envs) = self.darner.build_extreme_launch(
                        &title_exe,
                        &inst.game_dir,
                        &dhome.join("data"),
                        &dhome.join("cache-extreme"),
                        &inst.controls_ini,
                        self.lcfg.preserve_shaders_on_core_change,
                        self.lcfg.trainer_active,
                        true,
                    );
                    envs.push(("LARP_PRELOAD_THREADS".into(), safe_jobs.to_string()));
                    self.last_task_was_game = false;
                    self.last_task_was_preload = true;
                    self.last_task_was_clear_cache = false;
                    self.show_console = true;
                    runner::spawn_logged_command(
                        self.console.clone(),
                        title.to_owned(),
                        exe,
                        pre_args,
                        inst.game_dir.clone(),
                        envs,
                        true,
                    );
                    return;
                }
                Some("shaders") => {
                    let dhome = darner_home();
                    let tr_args = vec![
                        "translate".to_owned(),
                        inst.game_dir.display().to_string(),
                        "--pipelines".to_owned(),
                        "--jobs".to_owned(),
                        safe_jobs.to_string(),
                    ];
                    let envs = vec![
                        ("LARP_GAME_DIR".into(), inst.game_dir.display().to_string()),
                        ("LARP_DATA_DIR".into(), dhome.join("data").display().to_string()),
                        ("LARP_CACHE_DIR".into(), dhome.join("cache-extreme").display().to_string()),
                    ];
                    self.last_task_was_game = false;
                    self.last_task_was_preload = false;
                    self.last_task_was_clear_cache = false;
                    self.show_console = true;
                    runner::spawn_logged_command(
                        self.console.clone(),
                        title.to_owned(),
                        exe,
                        tr_args,
                        inst.game_dir.clone(),
                        envs,
                        true,
                    );
                    return;
                }
                Some("nv-profile") => {
                    if self.hw.is_admin {
                        self.last_task_was_game = false;
                        self.last_task_was_preload = false;
                        self.last_task_was_clear_cache = false;
                        self.show_console = true;
                        runner::spawn_logged_command(
                            self.console.clone(),
                            title.to_owned(),
                            exe,
                            vec!["nv-profile".to_owned(), "--mb".to_owned(), "2048".to_owned()],
                            inst.game_dir.clone(),
                            Vec::new(),
                            true,
                        );
                    } else {
                        match hardware::launch_exe_elevated(&exe, "nv-profile --mb 2048", Some(&inst.game_dir)) {
                            Ok(()) => {
                                self.logger.info("Запущен Extreme.exe nv-profile --mb 2048 с правами администратора (UAC)");
                                self.notify("Запрошены права администратора для настройки NVIDIA Shader Heap (2048 МБ)", APPLE_GREEN);
                            }
                            Err(e) => self.notify(e, APPLE_RED),
                        }
                    }
                    return;
                }
                Some("zip-logs") => {
                    let dhome = darner_home();
                    let envs = vec![
                        ("LARP_GAME_DIR".into(), inst.game_dir.display().to_string()),
                        ("LARP_DATA_DIR".into(), dhome.join("data").display().to_string()),
                        ("LARP_CACHE_DIR".into(), dhome.join("cache-extreme").display().to_string()),
                    ];
                    self.last_task_was_game = false;
                    self.last_task_was_preload = false;
                    self.last_task_was_clear_cache = false;
                    self.show_console = true;
                    runner::spawn_logged_command(
                        self.console.clone(),
                        title.to_owned(),
                        exe,
                        vec!["zip-logs".to_owned()],
                        inst.game_dir.clone(),
                        envs,
                        true,
                    );
                    return;
                }
                Some("clear-shaders") => {
                    let cache_extreme = darner_home().join("cache-extreme");
                    let mut removed_dirs = 0usize;
                    for sub in ["shaders", "pipelines", "dstorage"] {
                        let p = cache_extreme.join(sub);
                        if p.exists() && std::fs::remove_dir_all(&p).is_ok() {
                            removed_dirs += 1;
                        }
                    }
                    clear_warmed_marks();
                    self.refresh_stats();
                    self.logger.info(&format!(
                        "Очищен кэш Extreme ({}): удалено разделов {removed_dirs}",
                        cache_extreme.display()
                    ));
                    self.notify(
                        format!("Кэш шейдеров и пайплайнов Extreme очищен (разделов: {removed_dirs})"),
                        APPLE_GREEN,
                    );
                    return;
                }
                _ => {
                    // Companion utilities (`pads`, `rig`, `get-dlss`, `get-fsr`, `upscaler-check`)
                    if let Some(ref companion) = inst.darner_exe {
                        exe = companion.clone();
                        caps = probe_engine_capabilities(&exe);
                    }
                }
            }
        }
        let supported = match cmd {
            Some("preload") => caps.supports_preload,
            Some("shaders") => caps.supports_shaders,
            Some("pads") => caps.supports_pads,
            Some("rig") => caps.supports_rig,
            Some("upscaler-check") => caps.supports_upscaler_check,
            Some("nv-profile") => caps.supports_nv_profile,
            Some("get-dlss") => caps.supports_get_dlss,
            Some("get-fsr") => caps.supports_get_fsr,
            Some("clear-shaders") => caps.supports_clear_shaders,
            _ => true,
        };
        if !supported {
            self.notify(
                format!(
                    "Команда '{}' не поддерживается выбранным exe ({})",
                    cmd.unwrap_or("cli"),
                    exe.file_name().and_then(|s| s.to_str()).unwrap_or("engine")
                ),
                APPLE_AMBER,
            );
            return;
        }
        self.last_task_was_game = false;
        self.last_task_was_preload = cmd == Some("preload");
        self.last_task_was_clear_cache = cmd == Some("clear-shaders");
        self.show_console = true;
        runner::spawn_logged_command(
            self.console.clone(),
            title.to_owned(),
            exe,
            args,
            inst.game_dir.clone(),
            vec![("DARNER_PRELOAD_JOBS".into(), safe_jobs.to_string())],
            true,
        );
    }

    fn apply_preset_and_xml(&mut self, preset: ProfilePreset) {
        self.lcfg.selected_profile = preset.id().to_owned();
        let hw_summary = self.darner.apply_preset_for_hardware(preset, &self.hw);
        self.xml.apply_preset(preset.xml_preset());
        let save_res = self.save_all_configs();
        self.logger.info(&hw_summary);
        match save_res {
            Ok(()) => self.notify(format!("Пресет «{}» применён к движку и конфигам ПК", preset.title()), APPLE_GREEN),
            Err(_) => {
                let _ = self.lcfg.save();
                self.notify(format!("Выбран пресет «{}» ({hw_summary})", preset.title()), APPLE_GREEN);
            }
        }
    }

    fn run_individual_optimization(&mut self) {
        let (preset, summary) = self.darner.apply_individual_optimization(&self.hw);
        self.lcfg.selected_profile = preset.id().to_owned();
        self.xml.apply_preset(preset.xml_preset());
        let _ = self.save_all_configs();
        self.last_opt_summary = Some(summary.clone());
        self.notify(summary, APPLE_GREEN);
    }

    fn on_task_finished(&mut self) {
        let was_game = self.last_task_was_game;
        let was_preload = self.last_task_was_preload;
        let was_clear = self.last_task_was_clear_cache;
        let started_at = self.game_session_started_at.take();
        self.last_task_was_game = false;
        self.last_task_was_preload = false;
        self.last_task_was_clear_cache = false;

        let snap = self.console.snapshot();
        let exit_code = snap.exit_code;
        if was_preload && exit_code == Some(0) {
            write_preload_warmed_marker();
            let active_exe = self
                .install
                .as_ref()
                .and_then(|i| i.engine_exe(&self.engine_kind))
                .map(PathBuf::from);
            let _ = sync_warmed_mark_for_active_core(active_exe.as_deref(), true);
            self.notify("Кэш шейдеров и пайплайнов полностью прогрет", APPLE_GREEN);
        } else if was_clear && exit_code == Some(0) {
            clear_warmed_marks();
            self.notify("Кэш шейдеров и пайплайнов очищен", APPLE_AMBER);
        }
        self.refresh_stats();
        self.addons = inspect_addons(self.install.as_ref().map(|i| i.game_dir.as_path()));

        if !was_game {
            return;
        }

        // Two-way reverse sync after session: capture any live F10 edits made in-game
        // (`settings.ini` and `controls.ini`) so the Launcher never overwrites them next launch.
        if self.engine_kind == EngineKind::Extreme
            && let Some(ref inst) = self.install
        {
            let mut synced_total = 0usize;
            if inst.extreme_settings_ini.is_file() {
                let n = self.darner.sync_from_extreme_settings_ini(&inst.extreme_settings_ini);
                if n > 0 {
                    synced_total += n;
                    let _ = self.darner.save_to_file(&inst.settings_txt);
                }
            }
            if inst.controls_ini.is_file()
                && let Some((n_keys, fm, lm, inv_y, kb_drv, ac_off)) =
                    self.bindings.sync_from_extreme_controls_ini(&inst.controls_ini)
            {
                let mut ctrl_changed = n_keys > 0;
                if let Some(v) = fm && self.darner.flight_mouse != v { self.darner.flight_mouse = v; ctrl_changed = true; }
                if let Some(v) = lm && self.darner.lmb_melee != v { self.darner.lmb_melee = v; ctrl_changed = true; }
                if let Some(v) = inv_y && self.darner.invert_y != v { self.darner.invert_y = v; ctrl_changed = true; }
                if let Some(v) = kb_drv && self.darner.keyboard_driving != v { self.darner.keyboard_driving = v; ctrl_changed = true; }
                if let Some(v) = ac_off && self.darner.vehicle_autocenter_off != v { self.darner.vehicle_autocenter_off = v; ctrl_changed = true; }
                if ctrl_changed {
                    synced_total += n_keys.max(1);
                    let _ = self.bindings.save_to_file(&inst.bindings_ini);
                    let _ = self.darner.save_to_file(&inst.settings_txt);
                }
            }
            if synced_total > 0 {
                self.logger.info(&format!(
                    "Двусторонняя синхронизация после игры: сохранено {synced_total} изменений из F10"
                ));
            }
        }

        let recent_darner_log = self.log_entries.first().and_then(|entry| {
            let meta = std::fs::metadata(&entry.path).ok()?;
            let modified = meta.modified().ok()?;
            let min_time = started_at?.checked_sub(Duration::from_secs(2)).unwrap_or(SystemTime::UNIX_EPOCH);
            (modified >= min_time).then(|| entry.path.clone())
        });
        let analysis_opt = recent_darner_log
            .and_then(|p| analyze_log(&p).ok())
            .or_else(|| analyze_log(&self.logger.path()).ok());

        self.last_mini_report = Some(build_session_mini_report(exit_code, analysis_opt.as_ref()));

        let mut combined_diag = snap.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        if let Some(ref a) = analysis_opt {
            combined_diag.push('\n');
            combined_diag.push_str(&a.last_lines.join("\n"));
        }
        self.diag_hints = diagnose_log_text(&combined_diag);
        if exit_code.is_some_and(|c| c != 0)
            && let Some(crit) = self.diag_hints.iter().find(|h| h.severity == DiagnosticSeverity::Critical)
        {
            self.notify(format!("Сбой запуска (код {}): {}", exit_code.unwrap_or(-1), crit.title), APPLE_RED);
        }

        if !self.lcfg.auto_calibrate_after_session {
            return;
        }
        let Some(analysis) = analysis_opt else {
            return;
        };

        match self.darner.calibrate_from_log(&analysis, &self.hw) {
            CalibrationResult::Adjusted(msg) => {
                let _ = self.save_all_configs();
                self.last_opt_summary = Some(msg.clone());
                self.notify(msg, APPLE_GREEN);
            }
            CalibrationResult::Maintained(msg) => {
                self.last_opt_summary = Some(msg.clone());
                self.logger.info(&msg);
            }
            CalibrationResult::Skipped => {}
        }
    }

    fn run_builtin_optimizer(&mut self, action: OptimizerAction) {
        let game_dir = self.install.as_ref().map(|i| i.game_dir.as_path());
        match build_optimizer_command(action, game_dir, &self.hw) {
            Ok((prog, args, cwd)) => {
                self.last_task_was_game = false;
                self.show_console = true;
                runner::spawn_logged_command(
                    self.console.clone(),
                    action.title().to_owned(),
                    prog,
                    args,
                    cwd,
                    Vec::new(),
                    true,
                );
            }
            Err(e) => self.notify(e, APPLE_RED),
        }
    }

    fn apply_diagnostic_action(&mut self, action: DiagnosticAction) {
        match action {
            DiagnosticAction::SwitchToLowTextures => {
                self.darner.texture_quality = "low".into();
                self.darner.framegen = "0".into();
                let _ = self.save_all_configs();
                self.notify("Установлено Low-качество текстур и отключён FrameGen", APPLE_GREEN);
            }
            DiagnosticAction::DisableFrameGen => {
                self.darner.framegen = "0".into();
                let _ = self.save_all_configs();
                self.notify("FrameGen отключён", APPLE_GREEN);
            }
            DiagnosticAction::RunSmartPagefile => {
                self.run_builtin_optimizer(OptimizerAction::SmartPagefile);
            }
            DiagnosticAction::RunPreloadUsed => {
                let jobs = self.safe_preload_jobs().to_string();
                self.run_darner_cli(
                    "Прогрев используемых пайплайнов",
                    vec!["preload".into(), "--used".into(), "--jobs".into(), jobs, ".".into()],
                );
            }
            DiagnosticAction::DownloadDlssSdk => {
                self.run_darner_cli("Загрузка DLSS SDK", vec!["get-dlss".into()]);
            }
        }
    }

    fn set_background_image(&mut self, ctx: &egui::Context, path: PathBuf) {
        match load_background_texture(ctx, &path) {
            Ok(tex) => {
                self.bg_texture = Some(tex);
                self.lcfg.background_image = Some(path);
                let _ = self.lcfg.save();
                self.notify("Фоновое изображение установлено", APPLE_GREEN);
            }
            Err(e) => self.notify(e, APPLE_RED),
        }
    }

    fn clear_background_image(&mut self) {
        self.bg_texture = None;
        self.lcfg.background_image = None;
        let _ = self.lcfg.save();
        self.notify("Фон сброшен на стандартный", INK_SECONDARY);
    }

    fn render_launch_action(&mut self, ui: &mut egui::Ui, compact: bool) {
        let size = if compact { vec2(138.0, 32.0) } else { vec2(174.0, 40.0) };
        if self.hw.running_game.is_some() {
            if apple_danger_button(ui, "Остановить игру", size).clicked() {
                let n = hardware::kill_running_game();
                self.notify(format!("Завершено процессов: {n}"), APPLE_AMBER);
            }
        } else {
            let valid = self.install.as_ref().is_some_and(DetectedInstallation::is_valid);
            if apple_cta_button(ui, "Запустить игру", size, valid && !self.console.is_running()).clicked() {
                self.launch_game();
            }
        }
    }

    fn render_mini_report_banner(&mut self, ui: &mut egui::Ui, report: &SessionMiniReport, allow_dismiss: bool) {
        let pal = theme::palette();
        let dot_col = if report.healthy { APPLE_GREEN } else { APPLE_AMBER };
        let mut dismiss = false;
        let mut open_logs = false;
        egui::Frame::new()
            .fill(card_fill(self.has_wallpaper()))
            .stroke(Stroke::new(1.0, pal.hairline))
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        status_dot_wrapped(ui, dot_col, &report.headline);
                        ui.label(RichText::new(&report.detail).size(11.5).color(pal.ink_muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if allow_dismiss && row_action_button(ui, "Скрыть", INK_MUTED) {
                            dismiss = true;
                        }
                        if self.tab != Tab::LogsDiag && row_action_button(ui, "Журналы", APPLE_BLUE) {
                            open_logs = true;
                        }
                    });
                });
            });
        if dismiss {
            self.last_mini_report = None;
        }
        if open_logs {
            self.tab = Tab::LogsDiag;
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.last_disk_refresh.elapsed() >= Duration::from_secs(15) {
            self.refresh_stats();
        } else if self.last_refresh.elapsed() >= Duration::from_secs(2) {
            self.refresh_hw_only();
        }
        let pal = theme::sync_theme(&ctx, &self.lcfg.theme, self.sys_is_light);
        let now_running = self.console.is_running();
        if self.task_was_running && !now_running {
            self.on_task_finished();
        }
        self.task_was_running = now_running;
        let (is_minimized, is_focused) = ctx.input(|i| {
            (i.viewport().minimized.unwrap_or(false), i.focused)
        });
        let has_effects = !self.lcfg.theme.low_spec_mode
            && self.lcfg.theme.effects_style != EffectStyle::Off
            && !is_minimized
            && is_focused;
        if is_minimized {
            ctx.request_repaint_after(Duration::from_secs(2));
        } else if now_running || self.scanner.is_scanning() || self.rebinding_idx.is_some() || self.updater.is_busy() {
            ctx.request_repaint_after(if is_focused { Duration::from_millis(80) } else { Duration::from_millis(450) });
        } else if has_effects && self.capture_out.is_none() {
            ctx.request_repaint_after(Duration::from_millis(60));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        let ota_snap = self.updater.snapshot();
        if matches!(ota_snap.phase, UpdatePhase::ApplyingRestart) && !self.ota_exit_triggered {
            self.ota_exit_triggered = true;
            self.logger.info("Закрытие лаунчера для применения OTA-обновления и перезапуска");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::process::exit(0);
        }
        if matches!(ota_snap.kernel_phase, KernelUpdatePhase::Downloading) {
            self.kernel_ota_handled = false;
        } else if matches!(ota_snap.kernel_phase, KernelUpdatePhase::Installed) && !self.kernel_ota_handled {
            self.kernel_ota_handled = true;
            self.cache = collect_cache_stats(self.install.as_ref());
            self.kernels = inspect_available_kernels(self.install.as_ref().map(|i| i.game_dir.as_path()));
            self.integrity = verify_installation_integrity(self.install.as_ref(), &self.engine_kind, false);
            self.notify(ota_snap.kernel_message.clone(), APPLE_GREEN);
        }

        let scan_snap = self.scanner.snapshot();
        if scan_snap.finished_once && !scan_snap.scanning && !self.scan_handled {
            self.scan_handled = true;
            if let Some(best) = scan_snap.found.first().cloned() {
                self.discovered_installs = scan_snap.found;
                let dir = best.game_dir.clone();
                self.reload_installation(dir);
                self.notify(
                    format!(
                        "Умный сканер: найдено {} (проверено {} папок за {} мс)",
                        self.discovered_installs.len(),
                        scan_snap.dirs_scanned,
                        scan_snap.elapsed_ms
                    ),
                    APPLE_GREEN,
                );
                if let Some(ref inst) = self.install {
                    let disk_free = self
                        .hw
                        .game_drive_free_gb
                        .map(|gb| format!("{gb:.1} ГБ"))
                        .unwrap_or_else(|| "—".to_owned());
                    self.logger.info(&format!(
                        "Путь игры определён: {} | Игровой диск свободен: {} | shaders={} warmed={}",
                        inst.game_dir.display(),
                        disk_free,
                        self.cache.shader_files,
                        self.cache.current_exe_warmed
                    ));
                }
            } else {
                self.discovered_installs.clear();
                self.notify(
                    format!(
                        "Умный сканер проверил {} папок ({} мс) — игра не найдена, выберите папку вручную",
                        scan_snap.dirs_scanned, scan_snap.elapsed_ms
                    ),
                    APPLE_AMBER,
                );
            }
        }

        if let Some(idx) = self.rebinding_idx
            && let Some(captured) = capture_egui_input(&ctx)
        {
            if captured == "Esc" {
                self.rebinding_idx = None;
            } else if let Some(entry) = self.bindings.entries.get_mut(idx) {
                entry.value = captured.clone();
                let label = entry.label;
                self.rebinding_idx = None;
                self.notify(format!("{label} -> {captured}"), APPLE_GREEN);
            }
        }

        if self.capture_out.is_some() {
            self.capture_frames += 1;
            ctx.request_repaint();
            if self.capture_frames == 12
                && let Some(out_path) = self.capture_out.take()
            {
                let close_ctx = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let _ = save_png(&out_path, &img);
                    close_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        }

        self.render_sidebar(ui);
        if self.show_console {
            self.render_console_drawer(ui);
        }

        let has_bg = self.bg_texture.is_some() || self.lcfg.theme.preset_wallpaper.is_some();
        let panel_fill = if has_bg { Color32::TRANSPARENT } else { pal.bg_base };
        let anim_t = if self.capture_out.is_some() {
            0.0
        } else {
            self.anim_started.elapsed().as_secs_f64()
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(32, 26)))
            .show(ui, |ui| {
                let full_rect = ui.max_rect().expand2(vec2(32.0, 26.0));
                if let Some(ref tex) = self.bg_texture {
                    paint_background_cover(ui.painter(), full_rect, tex, self.lcfg.background_dim);
                } else if let Some(ref preset) = self.lcfg.theme.preset_wallpaper {
                    paint_procedural_wallpaper(ui.painter(), full_rect, preset, self.lcfg.background_dim);
                }
                paint_ambient_effects(ui.painter(), full_rect, anim_t, pal, &self.lcfg.theme);

                let viewport_w = ui.available_width();
                let max_w = 820.0_f32.min((viewport_w - 16.0).max(320.0));
                let side_pad = ((viewport_w - max_w) * 0.5).max(0.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(side_pad);
                        ui.allocate_ui_with_layout(
                            vec2(max_w, 0.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_max_width(max_w);
                                // Persistent Apple-style utility strip visible on EVERY tab: GPU/CPU + Telegram + О нас
                                ui.horizontal(|ui| {
                                    let gpu_txt = if self.hw.gpu_vram_gb > 0.1 {
                                        format!("{} ({:.0} ГБ)", self.hw.gpu_name, self.hw.gpu_vram_gb)
                                    } else {
                                        self.hw.gpu_name.clone()
                                    };
                                    let hdr_txt = if self.lcfg.theme.show_header_telemetry {
                                        format!(
                                            "{} · {} · CPU {:.0}% · ОЗУ {:.1}/{:.0} ГБ",
                                            gpu_txt,
                                            shorten_cpu(&self.hw.cpu_brand),
                                            self.hw.cpu_usage_pct,
                                            self.hw.ram_used_gb,
                                            self.hw.ram_total_gb,
                                        )
                                    } else {
                                        format!("{}  ·  {}", gpu_txt, shorten_cpu(&self.hw.cpu_brand))
                                    };
                                    ui.label(RichText::new(hdr_txt).size(11.5).color(pal.ink_muted));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if row_action_button(ui, "О нас", pal.ink_primary) {
                                            self.show_about = true;
                                        }
                                        if row_action_button(ui, "F.A.Q", pal.accent) {
                                            self.tab = Tab::Faq;
                                        }
                                        if telegram_pill_button(ui) {
                                            runner::open_url(TELEGRAM_URL);
                                        }
                                    });
                                });
                                ui.add_space(10.0);

                                if ota_snap.phase == UpdatePhase::Available
                                    && let Some(ref upd) = ota_snap.available
                                {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 24))
                                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 95)))
                                        .corner_radius(CornerRadius::same(10))
                                        .inner_margin(egui::Margin::symmetric(14, 9))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                let msg = if upd.force_recommended {
                                                    format!("Рекомендуемое OTA-обновление: v{}", upd.version)
                                                } else {
                                                    format!("Доступно обновление по воздуху: v{}", upd.version)
                                                };
                                                status_dot(
                                                    ui,
                                                    if upd.force_recommended { pal.amber } else { pal.green },
                                                    &msg,
                                                );
                                                ui.add_space(4.0);
                                                beta_badge_with_popover(ui, "top_ota_beta");
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if row_action_button(ui, "Установить", pal.green) {
                                                        self.updater.download_and_install_async(self.logger.clone());
                                                    }
                                                    if row_action_button(ui, "Подробнее", pal.ink_primary) {
                                                        self.tab = Tab::Settings;
                                                    }
                                                });
                                            });
                                        });
                                    ui.add_space(10.0);
                                }

                                if let Some((ref msg, color, at)) = self.status_toast
                                    && at.elapsed() < Duration::from_secs(5)
                                {
                                    egui::Frame::new()
                                        .fill(pal.bg_surface)
                                        .stroke(Stroke::new(1.0, pal.hairline))
                                        .corner_radius(CornerRadius::same(9))
                                        .inner_margin(egui::Margin::symmetric(14, 8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            status_dot_wrapped(ui, color, msg);
                                        });
                                    ui.add_space(12.0);
                                }

                                match self.tab {
                                    Tab::Home => self.ui_home(ui),
                                    Tab::Engine => self.ui_engine(ui),
                                    Tab::GraphicsXml => self.ui_graphics_xml(ui),
                                    Tab::Controls => self.ui_controls(ui),
                                    Tab::ShadersTools => self.ui_shaders_tools(ui),
                                    Tab::LogsDiag => self.ui_logs(ui),
                                    Tab::Appearance => {
                                        let has_tex = self.bg_texture.is_some();
                                        let (changed, wp_act) = ui_appearance::render_appearance_tab(
                                            ui,
                                            &mut self.lcfg,
                                            has_tex,
                                            self.sys_is_light,
                                            &mut self.show_surface_tint,
                                        );
                                        if changed {
                                            let _ = self.lcfg.save();
                                        }
                                        match wp_act {
                                            WallpaperAction::PickCustom(p) => {
                                                self.lcfg.theme.preset_wallpaper = None;
                                                self.set_background_image(&ctx, p);
                                            }
                                            WallpaperAction::SelectPreset(id) => {
                                                self.bg_texture = None;
                                                self.lcfg.background_image = None;
                                                self.lcfg.theme.preset_wallpaper = Some(id);
                                                let _ = self.lcfg.save();
                                                self.notify("Арт-обои применены", pal.green);
                                            }
                                            WallpaperAction::ResetAll => {
                                                self.lcfg.theme.preset_wallpaper = None;
                                                self.clear_background_image();
                                            }
                                            WallpaperAction::None => {}
                                        }
                                    }
                                    Tab::Faq => {
                                        if let Some(jump) = ui_faq::render_faq_tab(
                                            ui,
                                            &mut self.faq_category,
                                            &mut self.faq_query,
                                            has_bg,
                                        ) {
                                            self.tab = match jump {
                                                FaqJump::Home => Tab::Home,
                                                FaqJump::Engine => Tab::Engine,
                                                FaqJump::GraphicsXml => Tab::GraphicsXml,
                                                FaqJump::Controls => Tab::Controls,
                                                FaqJump::ShadersTools => Tab::ShadersTools,
                                                FaqJump::LogsDiag => Tab::LogsDiag,
                                                FaqJump::Appearance => Tab::Appearance,
                                                FaqJump::Settings => Tab::Settings,
                                            };
                                        }
                                    }
                                    Tab::Experimental => self.ui_experimental(ui),
                                    Tab::Settings => self.ui_settings(ui),
                                }
                            },
                        );
                    });
                });
            });

        if self.show_beta_gate {
            self.render_beta_disclaimer_modal(&ctx);
        } else if self.expert_gate_started.is_some() {
            self.render_expert_gate_modal(&ctx);
        } else if self.show_onboarding {
            let input_mode = self.darner.input_mode_id().to_owned();
            let scanning = self.scanner.is_scanning();
            let (theme_changed, ev) = ui_appearance::render_onboarding_modal(
                &ctx,
                &mut self.onboarding_step,
                &mut self.lcfg,
                self.install.as_ref(),
                &input_mode,
                scanning,
            );
            if theme_changed {
                let _ = self.lcfg.save();
            }
            match ev {
                OnboardingEvent::PickGameFolder => {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.reload_installation(folder);
                    }
                }
                OnboardingEvent::RunAutoScan => {
                    self.scan_handled = false;
                    self.scanner.start_scan(5);
                }
                OnboardingEvent::SetInputMode(mode) => {
                    self.darner.set_input_mode(mode);
                    let _ = self.save_all_configs();
                }
                OnboardingEvent::Finish { run_auto_opt } => {
                    self.lcfg.onboarding_done = true;
                    self.show_onboarding = false;
                    if run_auto_opt {
                        self.run_individual_optimization();
                    } else {
                        let _ = self.lcfg.save();
                    }
                }
                OnboardingEvent::None => {}
            }
        } else if self.show_about {
            self.render_about_modal(&ctx);
        }
    }
}

impl LauncherApp {
    fn render_sidebar(&mut self, root_ui: &mut egui::Ui) {
        let pal = theme::palette();
        let rail_w = if self.lcfg.theme.compact_sidebar { 206.0 } else { 226.0 };
        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(rail_w)
            .frame(
                egui::Frame::new()
                    .fill(pal.bg_rail)
                    .stroke(Stroke::new(1.0, pal.hairline))
                    .inner_margin(egui::Margin::symmetric(14, 20)),
            )
            .show(root_ui, |ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("Extreme Launcher").family(display_family()).size(20.0).color(pal.ink_primary));
                let sub = if self.lcfg.expert_mode {
                    "made by @uslirika · v2.0 Эксперт"
                } else {
                    "made by @uslirika · v2.0"
                };
                ui.label(RichText::new(sub).size(11.5).color(if self.lcfg.expert_mode { pal.amber } else { pal.ink_muted }));
                ui.add_space(16.0);

                for (tab, title) in Tab::visible_list(self.lcfg.expert_mode) {
                    let selected = self.tab == *tab;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 33.0), egui::Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, 8.0, pal.bg_elevated);
                        let bar = egui::Rect::from_min_max(pos2(rect.left() + 2.0, rect.top() + 7.0), pos2(rect.left() + 5.0, rect.bottom() - 7.0));
                        ui.painter().rect_filled(bar, 1.5, if *tab == Tab::Experimental { pal.amber } else { pal.accent });
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 8.0, pal.bg_btn_hovered);
                    }
                    let fg = if selected || resp.hovered() { pal.ink_primary } else { pal.ink_secondary };
                    let icon_rect = egui::Rect::from_min_size(pos2(rect.left() + 12.0, rect.center().y - 8.0), vec2(16.0, 16.0));
                    let icon_col = if selected {
                        if *tab == Tab::Experimental { pal.amber } else { pal.accent }
                    } else if *tab == Tab::Experimental {
                        pal.amber
                    } else {
                        fg
                    };
                    paint_sidebar_glyph(ui.painter(), icon_rect, tab.glyph_id(), icon_col);

                    let display_title = if *tab == Tab::Engine {
                        match self.engine_kind {
                            EngineKind::Extreme => "Extreme (@lirika)",
                            EngineKind::Darner => "ExtremeUtility",
                            EngineKind::Victory => "Victory",
                        }
                    } else {
                        *title
                    };
                    let font = if selected {
                        egui::FontId::new(13.0, bold_family())
                    } else {
                        egui::FontId::proportional(13.0)
                    };
                    ui.painter().text(
                        pos2(rect.left() + 36.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        display_title,
                        font,
                        fg,
                    );
                    if resp.clicked() {
                        self.tab = *tab;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(2.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Сохранить конфиги").size(12.5).color(pal.ink_primary))
                                .fill(pal.bg_btn_inactive)
                                .stroke(Stroke::new(1.0, pal.hairline))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(ui.available_width(), 31.0)),
                        )
                        .clicked()
                    {
                        match self.save_all_configs() {
                            Ok(()) => self.notify("Все конфиги записаны", pal.green),
                            Err(e) => self.notify(e, pal.red),
                        }
                    }
                    ui.add_space(6.0);
                    let console_txt = if self.show_console { "Скрыть консоль" } else { "Показать консоль" };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(console_txt).size(12.5).color(pal.ink_secondary))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, pal.hairline))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(ui.available_width(), 30.0)),
                        )
                        .clicked()
                    {
                        self.show_console = !self.show_console;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("О нас · @uslirika").size(12.0).color(pal.ink_secondary))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, pal.hairline))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(ui.available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        self.show_about = true;
                    }
                    ui.add_space(10.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new(format!(
                            "{} · {}C/{}T · {:.0}%",
                            shorten_cpu(&self.hw.cpu_brand),
                            self.hw.physical_cores,
                            self.hw.logical_threads,
                            self.hw.cpu_usage_pct
                        ))
                        .size(11.5)
                        .color(pal.ink_secondary),
                    );
                    ui.label(
                        RichText::new(format!("ОЗУ {:.1} / {:.1} ГБ", self.hw.ram_used_gb, self.hw.ram_total_gb))
                            .size(11.5)
                            .color(if self.hw.ram_free_gb < 2.2 { pal.amber } else { pal.ink_muted }),
                    );
                    let c_txt = self
                        .hw
                        .c_drive_free_gb
                        .map(|g| format!(" · C: {g:.1} ГБ"))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!(
                            "Swap {:.1}/{:.0} ГБ{}",
                            self.hw.swap_used_gb, self.hw.swap_total_gb, c_txt
                        ))
                        .size(11.0)
                        .color(if self.hw.swap_total_gb < 18.0 { pal.amber } else { pal.ink_muted }),
                    );
                    ui.add_space(4.0);
                    if self.hw.is_admin {
                        status_dot(ui, pal.green, "Сеанс администратора");
                    } else if ui.link("Запуск с правами админа").clicked() {
                        match hardware::relaunch_as_admin() {
                            Ok(()) => std::process::exit(0),
                            Err(e) => self.notify(e, pal.red),
                        }
                    }
                });
            });
    }

    fn render_console_drawer(&mut self, root_ui: &mut egui::Ui) {
        let pal = theme::palette();
        let snap = self.console.snapshot();
        egui::Panel::bottom("console_drawer")
            .resizable(true)
            .default_size(168.0)
            .min_size(100.0)
            .frame(egui::Frame::new().fill(pal.bg_recessed).stroke(Stroke::new(1.0, pal.hairline)).inner_margin(egui::Margin::symmetric(18, 10)))
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    let st_col = if snap.running {
                        pal.amber
                    } else if snap.exit_code == Some(0) {
                        pal.green
                    } else {
                        pal.red
                    };
                    status_dot(ui, st_col, &snap.title);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Скрыть").clicked() {
                            self.show_console = false;
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                    for line in &snap.lines {
                        let col = if line.contains("ERROR") || line.contains("Ошибка") {
                            pal.red
                        } else if line.contains("WARN") {
                            pal.amber
                        } else {
                            pal.ink_secondary
                        };
                        ui.label(RichText::new(line).monospace().size(11.5).color(col));
                    }
                });
            });
    }

    fn has_wallpaper(&self) -> bool {
        self.bg_texture.is_some() || self.lcfg.theme.preset_wallpaper.is_some()
    }

    fn ui_home(&mut self, ui: &mut egui::Ui) {
        let pal = theme::palette();
        let has_wp = self.has_wallpaper();
        let valid = self.install.as_ref().is_some_and(DetectedInstallation::is_valid);
        let cur_preset = ProfilePreset::from_id(&self.lcfg.selected_profile);

        // 1. Minimalist Apple Hero Launch Card
        let hero_fill = card_fill(has_wp);
        egui::Frame::new()
            .fill(hero_fill)
            .stroke(Stroke::new(1.0, pal.hairline))
            .corner_radius(CornerRadius::same(pal.radius.saturating_add(2)))
            .inner_margin(egui::Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new("EXTREME ENGINE BY @LIRIKA").size(11.0).color(pal.ink_muted));
                        let hero_title = if self.hw.running_game.is_some() {
                            "Игра запущена"
                        } else if valid {
                            "Готов к запуску"
                        } else {
                            "Укажите папку игры"
                        };
                        ui.label(RichText::new(hero_title).family(display_family()).size(26.0).color(pal.ink_primary));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            let eng_name = match self.engine_kind {
                                EngineKind::Extreme => "Extreme (@lirika)",
                                EngineKind::Darner => "ExtremeUtility",
                                EngineKind::Victory => "ExtremeUtility (Victory)",
                            };
                            status_dot(ui, if valid { APPLE_GREEN } else { APPLE_RED }, eng_name);
                            status_dot(
                                ui,
                                if self.cache.current_exe_warmed { APPLE_GREEN } else { APPLE_AMBER },
                                if self.cache.carried_over_core {
                                    "Кэш перенесён на новое ядро"
                                } else if self.cache.current_exe_warmed {
                                    "Кэш прогрет"
                                } else {
                                    "Нужен preload"
                                },
                            );
                            if !self.cache.current_exe_warmed
                                && valid
                                && !self.console.is_running()
                                && row_action_button(ui, "Прогреть кэш", APPLE_AMBER)
                            {
                                let jobs = self.safe_preload_jobs().to_string();
                                self.run_darner_cli(
                                    "Прогрев используемых пайплайнов",
                                    vec!["preload".into(), "--used".into(), "--jobs".into(), jobs, ".".into()],
                                );
                            }
                            status_dot(
                                ui,
                                if self.cache.dlss_ready { APPLE_GREEN } else { APPLE_AMBER },
                                "DLSS SDK",
                            );
                            if self.engine_kind == EngineKind::Extreme {
                                status_dot(
                                    ui,
                                    if self.cache.has_shader_replace { APPLE_GREEN } else { APPLE_RED },
                                    if self.cache.has_shader_replace { "shader-replace OK" } else { "Нет shader-replace" },
                                );
                            }
                            if let Some(gb) = self.hw.game_drive_free_gb {
                                status_dot(ui, INK_SECONDARY, &format!("{gb:.0} ГБ свободно"));
                            }
                        });
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            self.render_launch_action(ui, false);
                            let fg_tag = if self.darner.framegen != "0" {
                                format!(" · FG {}×", self.darner.framegen)
                            } else {
                                String::new()
                            };
                            let (short_name, _, _) = preset_card_copy(cur_preset);
                            let input_tag = match self.darner.input_mode_id() {
                                "gamepad" => "Геймпад Xbox",
                                "dualsense" => "DualSense",
                                _ => "Клавиатура",
                            };
                            let res_tag = if self.engine_kind == EngineKind::Extreme {
                                if self.darner.console == "series-x" { "4K (Series X)" } else { "1080p (Series S)" }.to_owned()
                            } else {
                                format!("{}p", self.darner.s_res)
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · DLSS {}{} · {}",
                                    short_name,
                                    res_tag,
                                    self.darner.dlss_mode,
                                    fg_tag,
                                    input_tag
                                ))
                                .size(11.5)
                                .color(INK_MUTED),
                            );
                        });
                    });
                });
            });

        ui.add_space(12.0);
        if let Some(report) = self.last_mini_report.clone() {
            self.render_mini_report_banner(ui, &report, true);
            ui.add_space(12.0);
        }

        // Dedicated CptnTrainer activation/deactivation card right on the Home tab
        self.render_trainer_home_card(ui);
        ui.add_space(12.0);

        // 2. 3x2 Flat Apple Bento Grid for Performance Profiles
        group_header(ui, "Профиль производительности");
        ui.add_space(8.0);

        let gap = 10.0;
        let card_w = (ui.available_width() - gap * 2.0) / 3.0;
        let card_h = 74.0;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..3 {
                    let preset = ProfilePreset::ALL[row * 3 + col];
                    let selected = self.lcfg.selected_profile == preset.id();
                    let (title, tag, spec) = preset_card_copy(preset);

                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_h), egui::Sense::click());
                    let bg = if selected {
                        pal.bg_elevated
                    } else if resp.hovered() {
                        pal.bg_btn_hovered
                    } else {
                        card_fill(has_wp)
                    };
                    let stroke = if selected {
                        Stroke::new(1.6, pal.accent)
                    } else if resp.hovered() {
                        Stroke::new(1.0, pal.hairline_strong)
                    } else {
                        Stroke::new(1.0, pal.hairline)
                    };
                    ui.painter().rect(rect, CornerRadius::same(pal.radius), bg, stroke, egui::StrokeKind::Inside);

                    ui.painter().text(
                        pos2(rect.left() + 16.0, rect.top() + 22.0),
                        egui::Align2::LEFT_CENTER,
                        title,
                        egui::FontId::new(15.0, bold_family()),
                        pal.ink_primary,
                    );
                    if selected {
                        ui.painter().circle_filled(pos2(rect.right() - 18.0, rect.top() + 22.0), 4.0, pal.green);
                    } else {
                        ui.painter().text(
                            pos2(rect.right() - 14.0, rect.top() + 22.0),
                            egui::Align2::RIGHT_CENTER,
                            tag,
                            egui::FontId::proportional(11.0),
                            pal.ink_muted,
                        );
                    }
                    ui.painter().text(
                        pos2(rect.left() + 16.0, rect.bottom() - 20.0),
                        egui::Align2::LEFT_CENTER,
                        spec,
                        egui::FontId::proportional(11.5),
                        if selected { pal.ink_secondary } else { pal.ink_muted },
                    );
                    if resp.clicked() {
                        self.apply_preset_and_xml(preset);
                    }
                    resp.on_hover_text(preset.subtitle());
                }
            });
            if row == 0 {
                ui.add_space(gap);
            }
        }

        ui.add_space(12.0);
        // Clean dedicated Apple card for Hardware-Adaptive Auto-Optimization + Beta badge
        egui::Frame::new()
            .fill(card_fill(has_wp))
            .stroke(Stroke::new(1.0, pal.hairline))
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Индивидуальная Оптимизация под вашу конфигурацию")
                                    .family(bold_family())
                                    .size(13.5)
                                    .color(pal.ink_primary),
                            );
                            ui.add_space(4.0);
                            beta_badge_with_popover(ui, "home_opt");
                        });
                        let opt_sub = self.last_opt_summary.as_deref().unwrap_or(
                            "Автоподстройка потоков CPU, бюджета VRAM, DLSS/FSR и твиков под ваше железо.",
                        );
                        ui.label(
                            RichText::new(opt_sub)
                                .size(11.5)
                                .color(if self.last_opt_summary.is_some() { pal.green } else { pal.ink_muted }),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if row_action_button(ui, "Автоподстройка", pal.accent) {
                            self.run_individual_optimization();
                        }
                        if row_action_button(ui, "Справка", pal.ink_secondary) {
                            self.tab = Tab::Engine;
                            self.engine_subtab = EngineSubTab::Guide;
                        }
                    });
                });
            });

        ui.add_space(16.0);

        // 3. macOS System Settings Grouped Cards (Session + Path & Appearance)
        group_header(ui, "Параметры сессии");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Исполнительный движок", Some("Extreme (@lirika) · прямое управление + 155 шейдеров | ExtremeUtility / Victory (резерв)"), false, |ui| {
                if segmented_control(ui, &mut self.engine_kind, &[
                    (EngineKind::Extreme, "Extreme (@lirika)"),
                    (EngineKind::Darner, "ExtremeUtility"),
                    (EngineKind::Victory, "Victory"),
                ]) {
                    let active_exe = self.install.as_ref().and_then(|i| i.engine_exe(&self.engine_kind)).map(PathBuf::from);
                    let _ = sync_warmed_mark_for_active_core(active_exe.as_deref(), self.lcfg.preserve_preload_on_update);
                    let _ = self.save_all_configs();
                    self.refresh_stats();
                    self.integrity = verify_installation_integrity(self.install.as_ref(), &self.engine_kind, false);
                }
            });
            self.render_input_mode_row(ui, true);
            setting_row(
                ui,
                "Окно и лимит FPS",
                Some("Полноэкранный режим без рамок и ограничение частоты кадров"),
                true,
                |ui| {
                    if segmented_control(ui, &mut self.darner.fps_limit, &[(30, "30"), (60, "60"), (120, "120"), (1000, "Без лим.")]) {
                        let _ = self.save_all_configs();
                    }
                    ui.add_space(6.0);
                    if segmented_control(ui, &mut self.darner.fullscreen, &[(true, "Полный экран"), (false, "Окно")]) {
                        let _ = self.save_all_configs();
                    }
                },
            );
            setting_row(ui, "Ускорение сессии (Extreme Boost)", Some("Встроенный оптимизатор Windows, 1 мс таймер, приоритет CPU"), true, |ui| {
                apple_switch(ui, &mut self.lcfg.deep_optimize_session);
            });
            setting_row(ui, "Синхронизация конфигов перед стартом", Some("Записывает параметры ExtremeUtility, XML и bindings.ini"), true, |ui| {
                apple_switch(ui, &mut self.lcfg.auto_sync_settings);
            });
            setting_row(
                ui,
                "Авто-калибровка FPS после игры",
                Some("После выхода анализирует FPS и нехватку VRAM в логе, подстраивая профиль к 30+ FPS и выше"),
                true,
                |ui| {
                    if apple_switch(ui, &mut self.lcfg.auto_calibrate_after_session) {
                        let _ = self.lcfg.save();
                    }
                },
            );
        });

        ui.add_space(16.0);
        group_header(ui, "Установка и быстрые действия");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            let cur_path = if self.path_input.is_empty() { "Путь не выбран".to_owned() } else { self.path_input.clone() };
            let scanning = self.scanner.is_scanning();
            setting_row(ui, "Папка игры", Some(&cur_path), false, |ui| {
                let scan_lbl = if scanning { "Поиск..." } else { "Автопоиск" };
                if ui
                    .add_enabled(
                        !scanning,
                        egui::Button::new(RichText::new(scan_lbl).size(12.0).color(pal.ink_primary))
                            .fill(pal.bg_btn_inactive)
                            .stroke(Stroke::new(1.0, pal.hairline_strong))
                            .corner_radius(CornerRadius::same(7))
                            .min_size(vec2(90.0, 26.0)),
                    )
                    .clicked()
                {
                    self.scan_handled = false;
                    self.scanner.start_scan(5);
                }
                if row_action_button(ui, "Выбрать exe", INK_SECONDARY)
                    && let Some(file) = rfd::FileDialog::new().add_filter("Executable", &["exe"]).pick_file()
                    && let Some(dir) = file.parent()
                {
                    self.reload_installation(dir.to_path_buf());
                }
                if row_action_button(ui, "Обзор папки", INK_PRIMARY)
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.reload_installation(folder);
                }
                if row_action_button(ui, if self.editing_path { "Готово" } else { "Изменить" }, INK_SECONDARY) {
                    if self.editing_path {
                        self.reload_installation(PathBuf::from(self.path_input.trim()));
                    } else {
                        self.editing_path = true;
                    }
                }
            });

            if self.discovered_installs.len() > 1 {
                let found_list = self.discovered_installs.clone();
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                    ui.label(RichText::new(format!("Найденные установки ({}):", found_list.len())).size(11.5).color(INK_SECONDARY));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for cand in &found_list {
                            let label = cand.game_dir.display().to_string();
                            let active = self.install.as_ref().is_some_and(|i| i.game_dir == cand.game_dir);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(&label).monospace().size(11.0).color(if active { pal.green } else { pal.ink_primary }))
                                        .fill(pal.bg_recessed)
                                        .stroke(Stroke::new(1.0, if active { pal.green } else { pal.hairline })),
                                )
                                .clicked()
                            {
                                self.reload_installation(cand.game_dir.clone());
                            }
                        }
                    });
                });
            }

            if self.editing_path {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let edit = egui::TextEdit::singleline(&mut self.path_input)
                            .desired_width((ui.available_width() - 105.0).max(200.0))
                            .hint_text(r"D:\Downloads\GTA.6.Recomp-InsaneRamZes\Game");
                        if ui.add(edit).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.reload_installation(PathBuf::from(self.path_input.trim()));
                        }
                        if row_action_button(ui, "Применить", APPLE_GREEN) {
                            self.reload_installation(PathBuf::from(self.path_input.trim()));
                        }
                    });
                });
            }

            setting_row(ui, "Обслуживание", Some("Прогрев кэша пайплайнов и освобождение ОЗУ"), true, |ui| {
                if row_action_button(ui, "Сжать ОЗУ", INK_PRIMARY) {
                    let count = hardware::trim_background_memory();
                    self.refresh_stats();
                    self.notify(format!("Сжата память процессов: {count}"), APPLE_GREEN);
                }
                if row_action_button(ui, "Шейдеры", INK_SECONDARY) {
                    let jobs = self.safe_preload_jobs().to_string();
                    self.run_darner_cli("Проверка и перевод шейдеров", vec!["shaders".into(), ".".into(), "--jobs".into(), jobs]);
                }
                if row_action_button(ui, "Догреть", INK_PRIMARY) {
                    let jobs = self.safe_preload_jobs().to_string();
                    self.run_darner_cli("Прогрев используемых пайплайнов", vec!["preload".into(), "--used".into(), "--jobs".into(), jobs, ".".into()]);
                }
            });

            setting_row(
                ui,
                "Аварийный запуск и профили",
                Some("Safe Mode без твиков (не меняет профиль) · переносимый .gta6profile.json"),
                true,
                |ui| {
                    if row_action_button(ui, "Импорт", INK_SECONDARY) {
                        self.import_profile_dialog();
                    }
                    if row_action_button(ui, "Экспорт", INK_PRIMARY) {
                        self.export_profile_dialog();
                    }
                    let can_safe = valid && self.hw.running_game.is_none() && !self.console.is_running();
                    if ui
                        .add_enabled(
                            can_safe,
                            egui::Button::new(RichText::new("Safe Mode").size(12.0).color(APPLE_AMBER))
                                .fill(pal.bg_btn_inactive)
                                .stroke(Stroke::new(1.0, APPLE_AMBER.linear_multiply(0.45)))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(vec2(82.0, 26.0)),
                        )
                        .clicked()
                    {
                        self.launch_safe_mode();
                    }
                },
            );

            if let Some(ref inst) = self.install {
                let game_dir = inst.game_dir.clone();
                setting_row(ui, "Системные каталоги", Some("Быстрый доступ в Проводнике Windows"), true, |ui| {
                    if ui.link(RichText::new("Кэш").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&darner_home().join("cache")); }
                    ui.label(RichText::new("·").color(INK_MUTED));
                    if ui.link(RichText::new("Логи").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&darner_home().join("logs")); }
                    ui.label(RichText::new("·").color(INK_MUTED));
                    if ui.link(RichText::new("Папка игры").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&game_dir); }
                });
            }

            setting_row(ui, "Внешний вид, темы и обои", Some("Системная / Светлая / Тёмная / RGB-палитра и эффекты"), true, |ui| {
                if row_action_button(ui, "Темы и вид", pal.accent) {
                    self.tab = Tab::Appearance;
                }
            });
        });

        ui.add_space(16.0);
        self.ui_saves_section(ui);
    }

    fn ui_saves_section(&mut self, ui: &mut egui::Ui) {
        group_header(ui, "Сохранения игры");
        ui.add_space(6.0);
        let saves = self.saves.clone();
        let active_path = saves.preferred_open_dir();
        let active_path_str = active_path.display().to_string();
        let size_mb = saves.total_bytes as f64 / (1024.0 * 1024.0);
        let stats_sub = if saves.saves_exist {
            format!(
                "{} · слотов: {} · файлов: {} · {:.1} МБ · обновлено: {} · бэкапов: {}",
                saves.active_engine_label,
                saves.container_count,
                saves.file_count,
                size_mb,
                saves.last_updated_label(),
                saves.backup_count
            )
        } else {
            format!(
                "{} · папка сохранений появится после первого сохранения в игре",
                saves.active_engine_label
            )
        };

        settings_group(ui, |ui| {
            setting_row_tagged(
                ui,
                "Где находятся сохранения",
                Some((
                    if saves.saves_exist { "Найдены" } else { "Ожидаются" },
                    if saves.saves_exist { APPLE_GREEN } else { APPLE_AMBER },
                )),
                Some(&active_path_str),
                false,
                |ui| {
                    if row_action_button(ui, "Открыть папку", APPLE_BLUE) {
                        let _ = std::fs::create_dir_all(&saves.data_root);
                        runner::open_in_explorer(&saves.preferred_open_dir());
                    }
                    if row_action_button(ui, "Копировать путь", INK_SECONDARY) {
                        ui.ctx().copy_text(active_path_str.clone());
                        self.notify("Путь к сохранениям скопирован", APPLE_GREEN);
                    }
                },
            );
            setting_row(
                ui,
                "Состояние и резервное копирование",
                Some(&stats_sub),
                true,
                |ui| {
                    if row_action_button(ui, "Бэкап", APPLE_GREEN) {
                        match create_save_backup(&saves) {
                            Ok(dest) => {
                                self.refresh_stats();
                                self.notify(format!("Бэкап сохранений создан: {}", dest.display()), APPLE_GREEN);
                            }
                            Err(e) => self.notify(e, APPLE_AMBER),
                        }
                    }
                    if let Some(ref share_dir) = saves.share_dir
                        && row_action_button(ui, "Папка Saves (F1)", INK_PRIMARY)
                    {
                        let _ = std::fs::create_dir_all(share_dir);
                        runner::open_in_explorer(share_dir);
                    }
                },
            );
            if let Some(ref alt_dir) = saves.alt_data_root {
                let alt_str = alt_dir.join("saves").display().to_string();
                setting_row(
                    ui,
                    "Сохранения альтернативного ядра",
                    Some(&alt_str),
                    true,
                    |ui| {
                        if row_action_button(ui, "Открыть", INK_SECONDARY) {
                            runner::open_in_explorer(&alt_dir.join("saves"));
                        }
                    },
                );
            }
        });
    }

    fn ui_engine(&mut self, ui: &mut egui::Ui) {
        let is_extreme = self.engine_kind == EngineKind::Extreme;
        let pal = theme::palette();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(
                    ui,
                    match self.engine_kind {
                        EngineKind::Extreme => "Extreme Engine (@lirika)",
                        EngineKind::Darner => "ExtremeUtility",
                        EngineKind::Victory => "Victory",
                    },
                    if is_extreme {
                        "Нативные параметры Extreme.exe · LARP_*, shader-replace, анти-статтер, DualSense и HDR10."
                    } else {
                        "Основные настройки с подсказками · системные флаги шины/CPU скрыты в «Авто»."
                    },
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
                beta_badge_with_popover(ui, "engine_opt");
                if row_action_button(ui, "Авто-оптимизация", INK_SECONDARY) {
                    self.run_individual_optimization();
                }
                if row_action_button(ui, "Импорт", INK_MUTED) {
                    self.import_profile_dialog();
                }
                if row_action_button(ui, "Экспорт", INK_PRIMARY) {
                    self.export_profile_dialog();
                }
            });
        });
        ui.add_space(16.0);

        let adv_tab_lbl = format!(
            "Авто и эксперт ({}C/{}T · {:.0} ГБ)",
            self.hw.physical_cores,
            self.hw.logical_threads,
            self.hw.gpu_vram_gb.max(0.0)
        );
        segmented_control(
            ui,
            &mut self.engine_subtab,
            &[
                (EngineSubTab::Render, "Основные"),
                (EngineSubTab::Advanced, adv_tab_lbl.as_str()),
                (EngineSubTab::Guide, "Справка: что даёт"),
            ],
        );
        ui.add_space(16.0);

        match self.engine_subtab {
            EngineSubTab::Render => {
                if is_extreme {
                    group_header(ui, "Extreme Engine (@lirika) · Нативная графика, апскейл и FrameGen");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        setting_row_tagged(
                            ui,
                            "Профиль консоли",
                            Some(("+FPS · -VRAM", APPLE_GREEN)),
                            Some("Series S (вывод 1080p) экономит VRAM на 8 ГБ; Series X (4K) для ≥12–16 ГБ VRAM."),
                            false,
                            |ui| {
                                segmented_str(ui, &mut self.darner.console, &[("series-s", "Series S"), ("series-x", "Series X")]);
                            },
                        );
                        let mut upscaler_ovr = self.get_exp_kv("LARP_UPSCALER").to_owned();
                        setting_row_tagged(
                            ui,
                            "Апскейлер (settings.ini)",
                            Some(("Авто DLSS/FSR", APPLE_BLUE)),
                            Some("Авто выбирает DLSS на RTX и FSR на AMD/Intel/GTX. Для FrameGen апскейлер включается автоматически."),
                            true,
                            |ui| {
                                if segmented_str(ui, &mut upscaler_ovr, &[("", "Авто"), ("dlss", "DLSS"), ("fsr", "FSR 3/4"), ("dittosr", "DittoSR"), ("off", "Выкл")]) {
                                    let val = if upscaler_ovr.is_empty() { None } else { Some(upscaler_ovr.as_str()) };
                                    self.set_exp_kv("LARP_UPSCALER", val);
                                }
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Масштаб апскейлера",
                            Some(("+FPS / Чёткость", APPLE_BLUE)),
                            Some("Performance — макс. FPS; Balanced — оптимум; на Series S режим DLAA автоматически смягчается до Quality."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.dlss_mode, &[("quality", "Quality"), ("balanced", "Balanced"), ("performance", "Perf"), ("ultraperformance", "Ultra"), ("dlaa", "DLAA"), ("off", "Выкл")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Генерация кадров (FrameGen)",
                            Some(("Живое F10", APPLE_AMBER)),
                            Some("Синхронизируется через settings.ini без блокировки F10 — можно менять на лету в игре (до 6× на RTX 50 и MVFG)."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.framegen, &[("0", "Выкл"), ("2", "2×"), ("3", "3×"), ("4", "4×"), ("5", "5×"), ("6", "6×")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Генератор кадров",
                            Some(("Бэкенд FG", APPLE_BLUE)),
                            Some("DLSS (RTX 40/50 NGX), MVFG (любая видеокарта, до 6×), AMD FSR 3/4 или DittoSR. Работает с любым апскейлером."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.fg_type, &[("dlss", "DLSS"), ("mvfg", "MVFG"), ("fsr", "FSR"), ("ditto", "DittoSR")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "NVIDIA Reflex (LARP_REFLEX)",
                            Some(("Отклик", APPLE_GREEN)),
                            Some("Boost удерживает максимальные частоты GPU и снижает задержку ввода."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.reflex, &[("off", "Выкл"), ("on", "On"), ("boost", "Boost")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Детализация текстур (LARP_TEXTURE_DETAIL)",
                            Some(("VRAM / Чёткость", APPLE_AMBER)),
                            Some("Low (-2 ур.) экономит VRAM на 8 ГБ; Half (-1 ур.); Full — полное качество."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.texture_quality, &[("low", "Low (-2)"), ("half", "Half (-1)"), ("", "Full")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Лимит FPS ядра",
                            Some(("30 / 40 / 60", APPLE_GREEN)),
                            Some("Extreme.exe поддерживает нативные капы 30/40/60 или без ограничения (120/Без лим.)."),
                            true,
                            |ui| {
                                segmented_control(ui, &mut self.darner.fps_limit, &[(30, "30"), (40, "40"), (60, "60"), (1000, "Без лим.")]);
                            },
                        );
                    });

                    ui.add_space(16.0);
                    group_header(ui, "Живые настройки картинки и интерфейса (F10 · двусторонняя синхронизация)");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        setting_row_tagged(
                            ui,
                            "Резкость апскейлера (NIS / RCAS)",
                            Some(("Чёткость", APPLE_BLUE)),
                            Some("NIS для DLSS и RCAS для FSR; меняется на лету в F10 и синхронизируется с лаунчером."),
                            false,
                            |ui| {
                                segmented_str(ui, &mut self.darner.sharpening, &[("off", "Выкл"), ("0.1", "0.1"), ("0.2", "0.2"), ("0.4", "0.4"), ("0.6", "0.6"), ("0.8", "0.8")]);
                            },
                        );
                        setting_row(
                            ui,
                            "Экспозиция яркости (EV)",
                            Some("Сдвиг яркости готового кадра без перезапуска (-1.0 .. +1.0 EV)"),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.exposure, &[("-0.5", "-0.5"), ("0.0", "0.0"), ("+0.25", "+0.25"), ("+0.5", "+0.5"), ("+1.0", "+1.0")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Вид от 1-го лица (First Person)",
                            Some(("Камера F10", APPLE_GREEN)),
                            Some("Включает режим от первого лица (синхронизируется с F10 settings.ini)."),
                            true,
                            |ui| {
                                apple_switch(ui, &mut self.darner.first_person);
                            },
                        );
                        setting_row(
                            ui,
                            "Масштаб и положение HUD / радара",
                            Some("Размер и выравнивание радара (актуально для 16:9 и Ultrawide)"),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.hud_scale, &[("75%", "75%"), ("100%", "100%"), ("125%", "125%")]);
                                ui.add_space(6.0);
                                segmented_str(ui, &mut self.darner.hud_placement, &[("centered", "Центр"), ("screen edges", "Края")]);
                            },
                        );
                        setting_row(
                            ui,
                            "Язык меню F10 и синхронизация",
                            Some("Изменения из F10 автоматически подхватываются после выхода из игры"),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.extreme_lang, &[("ru", "Русский"), ("en", "English"), ("auto", "Авто")]);
                                if let Some(ref inst) = self.install
                                    && inst.extreme_settings_ini.is_file()
                                    && row_action_button(ui, "Из F10", APPLE_BLUE)
                                {
                                    let p = inst.extreme_settings_ini.clone();
                                    let n = self.darner.sync_from_extreme_settings_ini(&p);
                                    if n > 0 {
                                        let _ = self.darner.save_to_file(&inst.settings_txt);
                                        self.notify(format!("Подхвачено настроек из F10: {n}"), APPLE_GREEN);
                                    } else {
                                        self.notify("Настройки лаунчера уже совпадают с F10 settings.ini", INK_SECONDARY);
                                    }
                                }
                            },
                        );
                    });

                    ui.add_space(16.0);
                    group_header(ui, "Синхронизация ядра Extreme: шейдеры, анти-статтер и NVIDIA Heap");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        let busy = self.console.is_running();
                        let shader_badge = if self.cache.has_shader_replace { "Шейдеры OK" } else { "Не найдена" };
                        setting_row_tagged(
                            ui,
                            "Замена шейдеров (shader-replace)",
                            Some((
                                shader_badge,
                                if self.cache.has_shader_replace { APPLE_GREEN } else { APPLE_RED },
                            )),
                            Some("Папка Game\\shader-replace автоматически подключается через LARP_SHADER_REPLACE"),
                            false,
                            |ui| {
                                if let Some(ref inst) = self.install
                                    && row_action_button(ui, "Открыть", INK_SECONDARY)
                                {
                                    runner::open_in_explorer(&inst.game_dir.join("shader-replace"));
                                }
                            },
                        );
                        setting_row(
                            ui,
                            "Профиль NVIDIA Shader Heap (Extreme.exe)",
                            Some("Увеличивает кэш шейдеров драйвера GeForce до 2048 МБ против Device Lost 0x887A0005 (при необходимости запросит UAC)"),
                            true,
                            |ui| {
                                if ui.add_enabled(!busy, egui::Button::new("2048 MB (UAC)").min_size(vec2(142.0, 26.0))).clicked() {
                                    self.run_darner_cli("Настройка NVIDIA Shader Heap для Extreme.exe", vec!["nv-profile".into()]);
                                }
                            },
                        );
                        setting_row(
                            ui,
                            "Нативный вывод HDR10 (LARP_HDR)",
                            Some("Включает G2084 P2020 (если HDR активен в Windows)"),
                            true,
                            |ui| {
                                let mut hdr = self.get_exp_kv("LARP_HDR") == "1";
                                if apple_switch(ui, &mut hdr) {
                                    self.set_exp_kv("LARP_HDR", if hdr { Some("1") } else { None });
                                }
                            },
                        );
                        setting_row(
                            ui,
                            "Пропуск интро (LARP_SKIP_INTRO)",
                            Some("Мгновенный переход к главному меню при запуске Extreme.exe"),
                            true,
                            |ui| {
                                let mut skip = self.get_exp_kv("LARP_SKIP_INTRO") == "1";
                                if apple_switch(ui, &mut skip) {
                                    self.set_exp_kv("LARP_SKIP_INTRO", if skip { Some("1") } else { None });
                                }
                            },
                        );
                        setting_row(
                            ui,
                            "Прямые файлы Extreme и баг-репорт (zip-logs)",
                            Some("Синхронизирует controls.ini / settings.ini / LARP_* и собирает анонимный ZIP с логами"),
                            true,
                            |ui| {
                                if ui.add_enabled(!busy, egui::Button::new("ZIP-отчёт").min_size(vec2(96.0, 26.0))).clicked() {
                                    self.run_darner_cli("Сборка ZIP-отчёта для баг-репорта", vec!["zip-logs".into()]);
                                }
                                if row_action_button(ui, "Синхронизировать", pal.accent) {
                                    match self.save_all_configs() {
                                        Ok(()) => self.notify("controls.ini, settings.ini и LARP_* синхронизированы", APPLE_GREEN),
                                        Err(e) => self.notify(e, APPLE_RED),
                                    }
                                }
                            },
                        );
                        self.render_kernel_ota_row(ui, true);
                    });
                } else {
                group_header(ui, "Графика, разрешение и FPS");
                ui.add_space(6.0);
                settings_group(ui, |ui| {
                    setting_row_tagged(
                        ui,
                        "Профиль консоли",
                        Some(("+FPS · -VRAM", APPLE_GREEN)),
                        Some("Series S экономит VRAM и нужен на картах 8 ГБ; Series X — только для ≥12 ГБ VRAM."),
                        false,
                        |ui| {
                            segmented_str(ui, &mut self.darner.console, &[("series-s", "Series S"), ("series-x", "Series X")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Разрешение рендера (Scene)",
                        Some(("+FPS / Чёткость", APPLE_BLUE)),
                        Some("540p — макс. FPS; 626p — баланс; 720p — выше чёткость ценой -FPS."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.s_res, &[("360", "360p"), ("540", "540p"), ("626", "626p"), ("720", "720p"), ("1080", "1080p")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Выходное разрешение",
                        Some(("Чёткость / -VRAM", APPLE_AMBER)),
                        Some("1080→1440 — оптимум; 1440p и 4K сильно увеличивают расход VRAM."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.res, &[("1080to1440", "1080→1440"), ("1440", "1440p"), ("4k", "4K")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Качество текстур",
                        Some(("VRAM / Чёткость", APPLE_AMBER)),
                        Some("Low убирает мерцание и нехватку VRAM на 8 ГБ; Half/Medium повышают детализацию."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.texture_quality, &[("low", "Low"), ("half", "Half"), ("medium", "Medium"), ("", "Full")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Режим DLSS",
                        Some(("+FPS / Чёткость", APPLE_BLUE)),
                        Some("Perf даёт больше FPS; Balanced — оптимум; Quality и DLAA снижают FPS и едят VRAM."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.dlss_mode, &[("quality", "Quality"), ("balanced", "Balanced"), ("performance", "Perf"), ("ultraperformance", "Ultra"), ("dlaa", "DLAA"), ("off", "Выкл")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Генерация кадров (FrameGen)",
                        Some(("+Плавность / -VRAM", APPLE_AMBER)),
                        Some("Удваивает плавность, но тратит 1–2 ГБ VRAM. Нужно ≥10 ГБ VRAM и RTX 40/50 (на 8 ГБ вызывает лаги и мерцание)."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.framegen, &[("0", "Выкл"), ("2", "2×"), ("3", "MFG 3×")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Трассировка лучей (RT)",
                        Some(("Качество / --FPS", APPLE_RED)),
                        Some("Выкл даёт макс. FPS и стабильность. Software/Hardware сильно режут FPS и VRAM."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.rt_mode, &[("off", "Выкл"), ("software", "Software"), ("hardware", "Hardware")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "NVIDIA Reflex",
                        Some(("Отклик", APPLE_GREEN)),
                        Some("Boost уменьшает задержку управления при упоре в видеокарту."),
                        true,
                        |ui| {
                            segmented_str(ui, &mut self.darner.reflex, &[("off", "Выкл"), ("on", "On"), ("boost", "Boost")]);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Лимит FPS эмулятора",
                        Some(("Стабильность", APPLE_GREEN)),
                        Some("60 — ровный фреймтайм без перегрева; 1000 — снять ограничение."),
                        true,
                        |ui| {
                            apple_slider_u32(ui, &mut self.darner.fps_limit, 30, 1000, "");
                        },
                    );
                });

                ui.add_space(16.0);
                group_header(ui, "Свет, стабильность и окно");
                ui.add_space(6.0);
                settings_group(ui, |ui| {
                    setting_row_tagged(
                        ui,
                        "Оценка Ambient-освещения",
                        Some(("Свет / -FPS", APPLE_BLUE)),
                        Some("Осветляет тёмные помещения без RT. Выключение ускоряет игру на 16 ГБ ОЗУ."),
                        false,
                        |ui| {
                            apple_switch(ui, &mut self.darner.ambient_light);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Нейтральный цвет проб (Probe Neutral)",
                        Some(("Без пересвета", APPLE_GREEN)),
                        Some("Убирает белые вспышки и засветы стен/пола в помещениях без RT."),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.probe_neutral);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Воздушная дымка (Ambient Air)",
                        Some(("Атмосфера / -FPS", APPLE_BLUE)),
                        Some("Ограничивает засвет воздуха в помещениях и на закате."),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.ambient_air);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Режим без статтеров (Anti-Stutter Ultra)",
                        Some(("Нулевые фризы", APPLE_GREEN)),
                        Some("Включает PREFETCH/SIBLINGS/WAIT_MS=4/NO_WAIT/UPLOAD_AHEAD для устранения микрофризов"),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.zero_stutter);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Чистый свет и цвет (Chroma + NaN + Water)",
                        Some(("Качество картинки", APPLE_BLUE)),
                        Some("Убирает кислотно-зелёные/циановые вспышки листвы, NaN-пиксели и стабилизирует воду"),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.clean_lighting);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Фикс сетки лиц (FaceMeshFix)",
                        Some(("Фикс графики", APPLE_GREEN)),
                        Some("Сохраняет пересчёт лиц, отключая только тепловую дымку."),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.face_mesh_fix);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Borderless Fullscreen",
                        Some(("Плавность", APPLE_GREEN)),
                        Some("Вывод без задержки окна Windows (Independent Flip)."),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.fullscreen);
                        },
                    );
                    setting_row_tagged(
                        ui,
                        "Пропускать интро-ролики",
                        Some(("Быстрый старт", APPLE_GREEN)),
                        Some("Мгновенный переход к меню при запуске игры."),
                        true,
                        |ui| {
                            apple_switch(ui, &mut self.darner.skip_bink);
                        },
                    );
                });
                }
            }
            EngineSubTab::Advanced => {
                if self.engine_kind == EngineKind::Extreme {
                    group_header(ui, "Оптимизация ядра Extreme 1.4.0 (макс. FPS, анти-статтер и быстрый старт)");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        setting_row_tagged(
                            ui,
                            "По-списочный кэш дескрипторов (LARP_COPY_MEMO)",
                            Some(("+CPU FPS", APPLE_GREEN)),
                            Some("Кэширует поиск shadow-копий в пределах командного списка — ускоряет CPU-рендер и снижает contention."),
                            false,
                            |ui| {
                                apple_switch(ui, &mut self.darner.extreme_copy_memo);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Шардирование замков дескрипторов (LARP_DESCRIPTOR_STRIPES)",
                            Some(("Многопоток", APPLE_GREEN)),
                            Some("1024 (рек. для 16 ГБ ОЗУ) или 16384 (≥24 ГБ ОЗУ) убирает очереди между 8 потоками записи списков."),
                            true,
                            |ui| {
                                segmented_control(ui, &mut self.darner.extreme_descriptor_stripes, &[(0, "64 (сток)"), (1, "1024 (рек.)"), (2, "16384")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Держать пайплайны загрузки мира (LARP_KEEP_WORLD_LOAD)",
                            Some(("Анти-статтер", APPLE_GREEN)),
                            Some("Удерживает резидентными пайплайны мира в рамках commit-guard — меньше фризов при езде."),
                            true,
                            |ui| {
                                apple_switch(ui, &mut self.darner.extreme_keep_world_load);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Предпрогрев quad-вариантов (LARP_QUAD_PREWARM)",
                            Some(("Облака / листва", APPLE_BLUE)),
                            Some("Заранее готовит quad-mask варианты пайплайнов (рекомендуется на ПК с ≥24 ГБ ОЗУ)."),
                            true,
                            |ui| {
                                apple_switch(ui, &mut self.darner.extreme_quad_prewarm);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Лимит ожидания нового пайплайна в кадре (LARP_PIPELINE_WAIT_MS)",
                            Some(("Анти-фриз", APPLE_AMBER)),
                            Some("0 = ждать без пропусков (чистая картинка); 4–8 мс срезает пики frametime при холодных шейдерах."),
                            true,
                            |ui| {
                                segmented_control(ui, &mut self.darner.extreme_pipeline_wait_ms, &[(0, "Без лим."), (4, "4 мс"), (8, "8 мс"), (16, "16 мс")]);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "Ускорение float-шейдеров NVIDIA (LARP_HOST_FLOAT)",
                            Some(("+GPU FPS", APPLE_BLUE)),
                            Some("Нативные DXIL FMax/FMin/med3 для GeForce. Внимание: при первом включении кэш шейдеров пересоберётся!"),
                            true,
                            |ui| {
                                apple_switch(ui, &mut self.darner.extreme_host_float);
                            },
                        );
                        setting_row_tagged(
                            ui,
                            "CPU-реверберация звука (LARP_DSP_REVERB)",
                            Some(("Экономия CPU", APPLE_AMBER)),
                            Some("Отключение (Выкл) убирает тяжёлую FFT-свёртку на CPU — заметно разгружает 4-ядерные процессоры."),
                            true,
                            |ui| {
                                apple_switch(ui, &mut self.darner.extreme_dsp_reverb);
                            },
                        );
                        setting_row(
                            ui,
                            "Потоки и буфер DirectStorage (RPF-стриминг)",
                            Some("Авто (48–128 МБ по ОЗУ) в Extreme 1.4.0 ускоряет подгрузку карты на высокой скорости"),
                            true,
                            |ui| {
                                segmented_control(ui, &mut self.darner.dstorage_workers, &[(2, "2T"), (3, "3T"), (4, "4T"), (6, "6T")]);
                                ui.add_space(6.0);
                                segmented_control(ui, &mut self.darner.extreme_dstorage_staging_mb, &[(0, "Авто"), (48, "48М"), (64, "64М"), (96, "96М"), (128, "128М")]);
                            },
                        );
                        setting_row(
                            ui,
                            "NVAPI CPU-Visible VRAM (ReBAR) и учёт памяти",
                            Some("CVV ускоряет загрузки при ReBAR (без GPU_UPLOAD); Title Memory меняет отчёт памяти игре"),
                            true,
                            |ui| {
                                ui.label(RichText::new("CVV").size(11.5).color(INK_SECONDARY));
                                apple_switch(ui, &mut self.darner.nvapi_cvv);
                                ui.add_space(10.0);
                                ui.label(RichText::new("Title Mem").size(11.5).color(INK_SECONDARY));
                                apple_switch(ui, &mut self.darner.extreme_title_memory);
                            },
                        );
                        setting_row(
                            ui,
                            "Авто-подбор всех флагов под ваш ПК",
                            Some("Пересчитает потоки, стриминг, шардирование и текстуры под текущие CPU / GPU / ОЗУ"),
                            true,
                            |ui| {
                                if row_action_button(ui, "Сбросить в Авто", INK_PRIMARY) {
                                    self.run_individual_optimization();
                                }
                            },
                        );
                    });
                } else {
                group_header(ui, "Автоматическое управление шиной, потоками и VRAM");
                ui.add_space(6.0);
                settings_group(ui, |ui| {
                    setting_row_tagged(
                        ui,
                        "Режим эксперта (показать системные флаги)",
                        Some(("Авто", APPLE_GREEN)),
                        Some("По умолчанию все низкоуровневые параметры управляются автоматически под ваш ПК."),
                        false,
                        |ui| {
                            apple_switch(ui, &mut self.engine_expert_mode);
                        },
                    );
                    let summary_txt = format!(
                        "Потоки: THIN={} · WIDE={} · PIPE={} · UNDER={} · Лимит VRAM: {}% · RAM_TRIM={} · BAR={} МБ",
                        self.darner.thin_threads,
                        self.darner.wide_threads,
                        self.darner.pipeline_workers,
                        self.darner.under_threads,
                        self.darner.texture_room_pct,
                        self.darner.ram_trim,
                        self.darner.windows_bar_mb.map_or_else(|| "auto".to_owned(), |v| v.to_string())
                    );
                    setting_row(ui, "Текущий авто-профиль шины", Some(&summary_txt), true, |ui| {
                        if row_action_button(ui, "Сбросить в Авто", INK_PRIMARY) {
                            self.run_individual_optimization();
                        }
                    });
                });

                if self.engine_expert_mode {
                    ui.add_space(16.0);
                    group_header(ui, "Потоки CPU и очередь кадров");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        setting_row(ui, "Трансляция команд (THIN_THREADS)", None, false, |ui| {
                            apple_slider_u32(ui, &mut self.darner.thin_threads, 1, 8, "");
                        });
                        setting_row(ui, "Копирование памяти (WIDE_THREADS)", None, true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.wide_threads, 1, 8, "");
                        });
                        setting_row(ui, "Фоновая сборка пайплайнов", Some("На 16 ГБ ОЗУ держите ≤2, чтобы не уходить в своп"), true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.pipeline_workers, 1, 8, "");
                        });
                        setting_row(ui, "Чтение RPF с диска (DSTORAGE_WORKERS)", None, true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.dstorage_workers, 1, 8, "");
                        });
                        setting_row(ui, "Фоновый обход текстур (UNDER_THREADS)", None, true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.under_threads, 2, 12, "");
                        });
                        setting_row(ui, "Возврат данных с GPU (LAND_THREADS)", None, true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.land_threads, 2, 12, "");
                        });
                        setting_row_tagged(
                            ui,
                            "Разделение отправки кадров (SUBMIT_SPLIT)",
                            Some(("0 = без мерцания", APPLE_AMBER)),
                            Some("0 убирает мерцание деревьев/текстур; 2 — экспериментальный ускоритель отправки."),
                            true,
                            |ui| {
                                segmented_control(ui, &mut self.darner.submit_split, &[(0, "Выкл (стаб.)"), (1, "1"), (2, "2")]);
                            },
                        );
                        setting_row(ui, "OFF_LINE (запись слотов вне линии)", Some("Включается только вместе с SUBMIT_SPLIT"), true, |ui| {
                            apple_switch(ui, &mut self.darner.off_line);
                        });
                        setting_row(ui, "DSTORAGE_STAGING_NEXT", Some("Мелкие загрузки не ждут крупный файл на диске"), true, |ui| {
                            apple_switch(ui, &mut self.darner.dstorage_staging_next);
                        });
                        setting_row(ui, "FAST_CORES", Some("Привязка тяжёлых нитей к быстрым ядрам"), true, |ui| {
                            apple_switch(ui, &mut self.darner.fast_cores);
                        });
                        setting_row(ui, "Ожидание резидентности (WAIT_RESIDENT)", Some("Текстуры: ждёт только блоки текстур (убирает мерцание без фризов буферов)"), true, |ui| {
                            segmented_str(ui, &mut self.darner.wait_resident, &[("textures", "Текстуры (рек.)"), ("1", "Все"), ("0", "Выкл")]);
                        });
                    });

                    ui.add_space(16.0);
                    group_header(ui, "Память GPU, шина DDR4 и write-watch");
                    ui.add_space(6.0);
                    settings_group(ui, |ui| {
                        setting_row(ui, "Лимит очереди текстур (% от VRAM)", Some("Без FG оптимум 86–90%; ниже 82% текстуры начинают пропадать"), false, |ui| {
                            apple_slider_u32(ui, &mut self.darner.texture_room_pct, 60, 96, "%");
                        });
                        setting_row(ui, "Очистка аллокаторов (ALLOCATOR_TRIM_S)", Some("Частота сброса неиспользуемой памяти (сек)"), true, |ui| {
                            apple_slider_u32(ui, &mut self.darner.allocator_trim_s, 10, 60, "с");
                        });
                        setting_row_tagged(
                            ui,
                            "Мягкий сброс кэша ОЗУ (DARNER_RAM_TRIM)",
                            Some(("Анти-фриз 16 ГБ", APPLE_GREEN)),
                            Some("soft: отдаёт холодные кэши драйвера и зеркала без зависаний и ухода в своп."),
                            true,
                            |ui| {
                                segmented_str(ui, &mut self.darner.ram_trim, &[("soft", "Soft (рек.)"), ("whole", "Whole"), ("0", "Выкл")]);
                            },
                        );
                        setting_row(ui, "Выгрузка окон при нехватке общей ОЗУ (SHARED_PRESSURE)", Some("Освобождает shared GPU memory и BAR-окна без фризов свопа"), true, |ui| {
                            apple_switch(ui, &mut self.darner.shared_pressure);
                        });
                        setting_row(ui, "Догон текстур при полной VRAM (CATCHUP_FULL)", Some("Не даёт текстурам отставать и пропадать при нехватке VRAM"), true, |ui| {
                            apple_switch(ui, &mut self.darner.texture_catchup_full);
                        });
                        setting_row(ui, "Уровни по требованию (LEVELS_ON_DEMAND)", Some("Оставьте выкл., иначе возможны белые деревья и мерцание листвы"), true, |ui| {
                            apple_switch(ui, &mut self.darner.levels_on_demand);
                        });
                        setting_row(ui, "HELD_LEVELS", Some("Загружает только используемые мип-уровни (экономия VRAM)"), true, |ui| {
                            apple_switch(ui, &mut self.darner.held_levels);
                        });
                        setting_row(ui, "Минимальный буфер на GPU", None, true, |ui| {
                            segmented_control(ui, &mut self.darner.card_buffers_min_kb, &[(64, "64 КБ"), (256, "256 КБ"), (1024, "1024 КБ")]);
                        });
                        setting_row(
                            ui,
                            "Окно CPU->GPU (WINDOWS_BAR_MB)",
                            Some("0 МБ освобождает VRAM на картах 8 ГБ при ≥24 ГБ ОЗУ; 256 МБ бережёт 16 ГБ ОЗУ"),
                            true,
                            |ui| {
                                let mut cur = self.darner.windows_bar_mb;
                                if segmented_control(
                                    ui,
                                    &mut cur,
                                    &[(None, "Auto"), (Some(0), "0 МБ"), (Some(256), "256 МБ"), (Some(512), "512 МБ")],
                                ) {
                                    self.darner.windows_bar_mb = cur;
                                }
                            },
                        );
                        setting_row(ui, "Пресет модели DLSS", Some("В Extreme 1.3.0 авто-режим использует Transformer M; J–M для новых драйверов"), true, |ui| {
                            segmented_str(ui, &mut self.darner.dlss_preset, &[("auto", "Auto (M)"), ("j", "J"), ("k", "K"), ("l", "L"), ("m", "M")]);
                        });
                        setting_row(ui, "Разрешить Tearing / VRR", Some("Снимает ожидание VBlank при VSync Off"), true, |ui| {
                            apple_switch(ui, &mut self.darner.tearing);
                        });
                        setting_row(ui, "Streamline Present Proxy", Some("Стабильный Reflex/FG без ошибок presentCommon"), true, |ui| {
                            apple_switch(ui, &mut self.darner.streamline_present);
                        });
                        setting_row(ui, "ASK_FAST (write-watch без TLB-шторма)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.ask_fast);
                        });
                        setting_row(ui, "ASK_LINE (предзапрос грязных страниц)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.ask_line);
                        });
                        setting_row(ui, "SEND_ONEPASS (однопроходная отправка)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.send_onepass);
                        });
                        setting_row(ui, "PACK_SMALL (объединение хешей)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.pack_small);
                        });
                        setting_row(ui, "REFRESH_ADD_SIFT", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.refresh_add_sift);
                        });
                        setting_row(ui, "PRESENT_SENT", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.present_sent);
                        });
                        setting_row(ui, "PLACED_REUSE (пул буферов констант)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.placed_reuse);
                        });
                        setting_row(ui, "PLACED_FILLS + ORDER (константы на GPU)", None, true, |ui| {
                            if apple_switch(ui, &mut self.darner.placed_fills) {
                                self.darner.placed_order = self.darner.placed_fills;
                            }
                        });
                        setting_row(ui, "CARD_FORWARD (пересылка копий на GPU)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.card_forward);
                        });
                        setting_row(ui, "GPU_DETILE (детайлинг текстур на GPU)", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.gpu_detile);
                        });
                        setting_row(ui, "INDIRECT_MERGE", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.indirect_merge);
                        });
                        setting_row(ui, "PORT_CONSTANTS", None, true, |ui| {
                            apple_switch(ui, &mut self.darner.port_constants);
                        });
                    });
                }
                }
            }
            EngineSubTab::Guide => {
                group_header(ui, "Быстрая памятка по FPS, VRAM и мерцанию");
                ui.add_space(6.0);
                settings_group(ui, |ui| {
                    setting_row_tagged(
                        ui,
                        "Реальный базовый FPS движка ExtremeUtility",
                        Some(("Важно знать", APPLE_BLUE)),
                        Some("Даже на мощных ПК базовая частота до генерации кадров составляет 12–30 FPS из-за трансляции консольных списков команд."),
                        false,
                        |ui| { status_dot(ui, APPLE_BLUE, "12–30 base FPS"); },
                    );
                    setting_row_tagged(
                        ui,
                        "Если мало FPS и есть фризы",
                        Some(("+FPS", APPLE_GREEN)),
                        Some("1) Обязательно нажмите «Прогреть кэш» (Preload). 2) Снизьте разрешение сцены до 540p. 3) Поставьте DLSS Perf и отключите RT/Ambient."),
                        true,
                        |ui| { status_dot(ui, APPLE_GREEN, "Preload + 540p"); },
                    );
                    setting_row_tagged(
                        ui,
                        "Если мерцают текстуры или белые деревья",
                        Some(("Фикс графики", APPLE_AMBER)),
                        Some("Поставьте Текстуры = Low, выключите FrameGen (на 8 ГБ VRAM он отбирает память у текстур), держите SUBMIT_SPLIT = 0 и Probe Neutral = Вкл."),
                        true,
                        |ui| { status_dot(ui, APPLE_AMBER, "Low Tex · FG Выкл"); },
                    );
                    setting_row_tagged(
                        ui,
                        "Если пересвет и вспышки в помещениях",
                        Some(("Свет", APPLE_GREEN)),
                        Some("Включите «Нейтральный цвет проб (Probe Neutral)» — это убирает жёлто-белые засветы пола и стен без трассировки лучей."),
                        true,
                        |ui| { status_dot(ui, APPLE_GREEN, "Probe Neutral"); },
                    );
                });

                ui.add_space(16.0);
                group_header(ui, "Что на что влияет (таблица настроек)");
                ui.add_space(6.0);
                settings_group(ui, |ui| {
                    let rows: &[(&str, &str, Color32, &str)] = &[
                        ("Разрешение сцены (540p / 626p / 720p)", "+FPS при снижении", APPLE_GREEN, "Главный рычаг нагрузки на видеокарту. 540p даёт максимум FPS; 720p даёт чёткость, но сильно роняет FPS."),
                        ("Качество текстур (Low / Half / Medium / Full)", "Влияет на VRAM", APPLE_AMBER, "Не снижает напрямую скорость рендера, но при нехватке VRAM (8 ГБ) на Half/Medium текстуры начинают мерцать или пропадать."),
                        ("DLSS (Perf / Balanced / Quality / DLAA)", "+FPS / Чёткость", APPLE_BLUE, "Perf — выше FPS и меньше расход VRAM. DLAA работает почти в нативе: красиво, но сильно режет FPS и забивает 8 ГБ VRAM."),
                        ("Генерация кадров (FrameGen 2× / 3×)", "+Плавность / -VRAM", APPLE_AMBER, "Дорисовывает кадры (плавность x2), но забирает 1–2 ГБ VRAM. Безопасно только на RTX 40/50 с ≥10–12 ГБ VRAM."),
                        ("Трассировка лучей (RT)", "Графика / --FPS", APPLE_RED, "Улучшает отражения и свет, но отнимает больше всего FPS и VRAM. Для игры всегда держите «Выкл»."),
                        ("Ambient-освещение и дымка", "Свет / -FPS", APPLE_BLUE, "Делает помещения светлее без RT. На 16 ГБ ОЗУ лучше выключать для экономии памяти и прироста FPS."),
                        ("Прогрев кэша (Preload)", "Убирает фризы", APPLE_GREEN, "Заранее переводит 25 800+ шейдеров. ~15 предупреждений no wave32 lowering при --all — штатные консольные шейдеры Xbox, это не ошибка ПК."),
                        ("Системные флаги («Авто и эксперт»)", "Автоматика", INK_SECONDARY, "Потоки CPU, шина DDR4, write-watch и буферы. Лаунчер сам настраивает их под ваше железо — вручную трогать не нужно."),
                    ];
                    for (idx, &(name, tag, col, desc)) in rows.iter().enumerate() {
                        setting_row_tagged(ui, name, Some((tag, col)), Some(desc), idx > 0, |ui| {
                            ui.label(RichText::new(tag).size(11.5).color(col));
                        });
                    }
                });
            }
        }
    }

    fn ui_graphics_xml(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Графика (settings.xml)", "Безопасная правка rage__fwSystemSettingsCollection без затрагивания нестабильных флагов.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
                if row_action_button(ui, "Сохранить XML", APPLE_GREEN)
                    && let Some(ref inst) = self.install
                {
                    match self.xml.save_to_paths(&inst.game_xml_darner, &inst.game_xml_victory) {
                        Ok(n) => self.notify(format!("Обновлено XML-файлов: {n}"), APPLE_GREEN),
                        Err(e) => self.notify(e, APPLE_RED),
                    }
                }
            });
        });
        ui.add_space(16.0);

        if !self.xml.loaded {
            settings_group(ui, |ui| {
                setting_row(ui, "Ожидается settings.xml", Some("Файл появится после первого запуска игры до меню"), false, |ui| {
                    status_dot(ui, APPLE_AMBER, "Не создан");
                });
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Быстрый пресет:").size(12.5).color(INK_SECONDARY));
            for p in ["Auto", "MaxFPS", "Low", "Medium", "High", "Ultra"] {
                if row_action_button(ui, p, INK_PRIMARY) {
                    self.xml.apply_preset(p);
                    self.notify(format!("Подготовлен XML пресет {p}"), APPLE_GREEN);
                }
            }
        });
        ui.add_space(14.0);

        group_header(ui, "Дальность, кадры и резкость");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Лимит FPS (frameRateLimit)", None, false, |ui| {
                apple_slider_u32(ui, &mut self.xml.frame_rate_limit, 30, 240, "");
            });
            setting_row(ui, "Игровой VSync (0 = выкл)", None, true, |ui| {
                segmented_control(ui, &mut self.xml.vsync, &[(0, "Выкл"), (1, "1×"), (2, "Половин.")]);
            });
            setting_row(ui, "Масштаб LOD геометрии (lodScale)", None, true, |ui| {
                apple_slider_f32(ui, &mut self.xml.lod_scale, 0.5, 1.2, 0.05, 2);
            });
            setting_row(ui, "Дальность травы (grassLod)", None, true, |ui| {
                apple_slider_f32(ui, &mut self.xml.grass_lod, 0.3, 1.2, 0.05, 2);
            });
            setting_row(ui, "Порог отсечения мелочей", None, true, |ui| {
                apple_slider_f32(ui, &mut self.xml.small_cull_threshold, 0.8, 3.0, 0.1, 2);
            });
            setting_row(ui, "Разрешение отражений воды", None, true, |ui| {
                let mut cur = self.xml.water_res_x;
                if segmented_control(ui, &mut cur, &[(256, "256×128 (быстрее)"), (512, "512×256 (баланс)")]) {
                    self.xml.water_res_x = cur;
                    self.xml.water_res_y = cur / 2;
                }
            });
            setting_row(ui, "Сэмплы SSRO", None, true, |ui| {
                segmented_control(ui, &mut self.xml.ssro_sample_count, &[(1, "1 сэмпл"), (2, "2 сэмпла")]);
            });
            setting_row(ui, "Обновлений текстур за кадр", None, true, |ui| {
                apple_slider_u32(ui, &mut self.xml.max_tex_upgrades, 1, 6, "");
            });
            setting_row(ui, "Интенсивность резкости", None, true, |ui| {
                apple_slider_f32(ui, &mut self.xml.sharpen_intensity, 0.0, 1.5, 0.1, 2);
            });
        });

        ui.add_space(16.0);
        group_header(ui, "Графические эффекты");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "SSR-отражения на воде", None, false, |ui| {
                apple_switch(ui, &mut self.xml.water_ssr);
            });
            setting_row(ui, "Размытие в движении (Motion Blur)", None, true, |ui| {
                apple_switch(ui, &mut self.xml.motion_blur);
            });
            setting_row(ui, "Длинные тени", None, true, |ui| {
                apple_switch(ui, &mut self.xml.shadow_long_shadows);
            });
            setting_row(ui, "Тени от частиц", None, true, |ui| {
                apple_switch(ui, &mut self.xml.shadow_particle_shadows);
            });
            setting_row(ui, "Тесселяция деревьев", None, true, |ui| {
                apple_switch(ui, &mut self.xml.tree_tessellation);
            });
            setting_row(ui, "Фильтр резкости (Sharpen)", None, true, |ui| {
                apple_switch(ui, &mut self.xml.sharpen_enabled);
            });
        });
    }

    fn render_input_mode_row(&mut self, ui: &mut egui::Ui, divider: bool) {
        let mut mode = self.darner.input_mode_id().to_owned();
        let subtitle = if self.darner.is_gamepad_mode() {
            "Игра видит только геймпад (подсказки контроллера, мышь не перехватывается)."
        } else {
            "Игра работает с клавиатурой и мышью по раскладке bindings.ini."
        };
        setting_row_tagged(
            ui,
            "Управление в игре",
            Some((
                if self.darner.is_gamepad_mode() { "Геймпад" } else { "Клавиатура + мышь" },
                if self.darner.is_gamepad_mode() { APPLE_BLUE } else { APPLE_GREEN },
            )),
            Some(subtitle),
            divider,
            |ui| {
                if segmented_str(
                    ui,
                    &mut mode,
                    &[("keyboard", "Клавиатура + мышь"), ("gamepad", "Геймпад Xbox"), ("dualsense", "DualSense")],
                ) {
                    self.darner.set_input_mode(&mode);
                    let _ = self.save_all_configs();
                    let label = match mode.as_str() {
                        "gamepad" => "Геймпад Xbox (XInput)",
                        "dualsense" => "Геймпад DualSense (PS)",
                        _ => "Клавиатура и мышь",
                    };
                    self.notify(format!("Управление: {label}"), APPLE_GREEN);
                }
            },
        );
    }

    fn ui_controls(&mut self, ui: &mut egui::Ui) {
        let is_pad = self.darner.is_gamepad_mode();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(
                    ui,
                    "Управление (Клавиатура / Геймпад)",
                    if is_pad {
                        "Иконки кнопок, раскладка DARNER_PAD_BUTTONS и живой тест контроллера."
                    } else {
                        "Выбор устройства ввода и настройка клавиш bindings.ini."
                    },
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if row_action_button(ui, "Сохранить", APPLE_GREEN)
                    && self.install.is_some()
                {
                    match self.save_all_configs() {
                        Ok(()) => self.notify("Настройки управления (bindings.ini + controls.ini) сохранены", APPLE_GREEN),
                        Err(e) => self.notify(e, APPLE_RED),
                    }
                }
                if is_pad {
                    if row_action_button(ui, "Тест HID (pads)", APPLE_BLUE) {
                        self.show_console = true;
                        self.run_darner_cli(
                            "Опрос подключённых геймпадов (12 с)",
                            vec!["pads".into(), "--seconds".into(), "12".into()],
                        );
                    }
                    if row_action_button(ui, "Авто-раскладка", INK_SECONDARY) {
                        self.darner.apply_pad_layout_preset("auto");
                        if let Some(ref inst) = self.install {
                            let _ = self.darner.save_to_file(&inst.settings_txt);
                        }
                        self.notify("Выбрано авто-определение кнопок геймпада по VID", APPLE_GREEN);
                    }
                } else {
                    if row_action_button(ui, "ПК GTA 6 (рек.)", INK_PRIMARY) {
                        self.bindings = BindingsProfile::pc_gta_recommended();
                        self.notify("Установлена раскладка ПК GTA 6 (бег Shift, прыжок Space, угон + авиация)", APPLE_GREEN);
                    }
                    if row_action_button(ui, "60% / Ноутбук", APPLE_BLUE) {
                        self.bindings = BindingsProfile::compact_no_numpad();
                        self.darner.flight_mouse = true;
                        self.notify("Установлена раскладка без Numpad (угон Z/R/Alt, авиация I/J/K/L + мышь)", APPLE_GREEN);
                    }
                    if row_action_button(ui, "Минимум", INK_SECONDARY) {
                        self.bindings = BindingsProfile::classic_darner();
                        self.notify("Установлена минимальная раскладка GTA 6", INK_SECONDARY);
                    }
                }
            });
        });
        ui.add_space(16.0);

        let live_pad = if is_pad {
            let s = poll_first_xinput();
            if s.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }
            s
        } else {
            None
        };

        group_header(ui, "Устройство управления и параметры");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            self.render_input_mode_row(ui, false);
            if is_pad {
                setting_row_tagged(
                    ui,
                    "Иконки кнопок в игре (PROMPTS)",
                    Some(("Интерфейс", APPLE_BLUE)),
                    Some("Авто ставит PS-иконки при DualSense/DS4 или Xbox по умолчанию."),
                    true,
                    |ui| {
                        segmented_str(
                            ui,
                            &mut self.darner.pad_prompts,
                            &[("auto", "Авто"), ("xbox", "Xbox (A/B/X/Y)"), ("playstation", "PlayStation (✕/○)")],
                        );
                    },
                );
                setting_row(
                    ui,
                    "Нативный DualSense / DS4 по HID",
                    Some("Авто: работает когда XInput пуст; Всегда вкл (1): читает Sony HID в свободных слотах"),
                    true,
                    |ui| {
                        segmented_str(ui, &mut self.darner.dualsense_mode, &[("auto", "Авто"), ("1", "Всегда вкл"), ("0", "Выкл")]);
                    },
                );
                setting_row(
                    ui,
                    "Сторонние USB / Bluetooth HID геймпады",
                    Some("Logitech DirectInput, Nintendo Switch Pro и USB-контроллеры (GENERIC_PADS)"),
                    true,
                    |ui| {
                        apple_switch(ui, &mut self.darner.generic_pads);
                    },
                );
                let live_sub = match live_pad {
                    Some(st) => format!(
                        "Слот {} активен · нажимайте кнопки геймпада ниже для проверки отклика (LT:{} RT:{})",
                        st.slot, st.lt, st.rt
                    ),
                    None => "XInput не обнаружен — используются HID / DualSense / Switch драйверы (или «Тест HID»)".to_owned(),
                };
                setting_row(ui, "Состояние XInput-контроллера", Some(&live_sub), true, |ui| {
                    if live_pad.is_some() {
                        status_dot(ui, APPLE_GREEN, "Подключён (live)");
                    } else {
                        status_dot(ui, APPLE_AMBER, "Не в XInput");
                    }
                });
            } else {
                setting_row(ui, "Только клавиши из bindings.ini", Some("Отключает случайные нажатия старой раскладки"), true, |ui| {
                    apple_switch(ui, &mut self.darner.bindings_only);
                });
                setting_row(ui, "Space = ручник в авто, LShift/LCtrl = наклон", Some("Пешком Space по-прежнему отвечает за прыжок"), true, |ui| {
                    apple_switch(ui, &mut self.darner.drive_space_rb);
                });
                setting_row(ui, "Фиксированная физическая раскладка RU/EN", Some("WASD и буквы работают независимо от языка Windows"), true, |ui| {
                    apple_switch(ui, &mut self.darner.ime_english);
                });
                setting_row(ui, "Инвертировать ось мыши Y", None, true, |ui| {
                    apple_switch(ui, &mut self.darner.invert_y);
                });
                setting_row(ui, "Чувствительность (bindings)", None, true, |ui| {
                    apple_slider_f32(ui, &mut self.bindings.sensitivity, 0.02, 0.60, 0.01, 3);
                });
                setting_row(ui, "Чувствительность (Native Mouse)", None, true, |ui| {
                    apple_slider_f32(ui, &mut self.darner.mouse_sens, 0.0003, 0.006, 0.0001, 5);
                });
            }
            setting_row(ui, "Газ и тормоз в транспорте на W / S", Some("keyboard_driving = 1 (иначе газ в машине остаётся на ЛКМ)"), true, |ui| {
                apple_switch(ui, &mut self.darner.keyboard_driving);
            });
            setting_row(ui, "Не автоцентрировать камеру в транспорте (F8)", None, true, |ui| {
                apple_switch(ui, &mut self.darner.vehicle_autocenter_off);
            });
            if !is_pad {
                setting_row_tagged(
                    ui,
                    "Управление авиацией мышью (тангаж / крен)",
                    Some(("Авиация", APPLE_BLUE)),
                    Some("Удобно для ноутбуков и 60% клавиатур без Numpad (flight_mouse = 1)."),
                    true,
                    |ui| {
                        apple_switch(ui, &mut self.darner.flight_mouse);
                    },
                );
                setting_row(
                    ui,
                    "ЛКМ = рукопашный удар без оружия (lmb_melee)",
                    Some("Позволяет бить ЛКМ, когда в руках нет оружия (как в GTA V на ПК)"),
                    true,
                    |ui| {
                        apple_switch(ui, &mut self.darner.lmb_melee);
                    },
                );
            }
        });

        if !is_pad {
            ui.add_space(16.0);
            group_header(ui, "Памятка клавиш (GTA 6 ПК · Угон авто · Авиация · Трейнер)");
            ui.add_space(6.0);
            settings_group(ui, |ui| {
                for (idx, (keys, desc)) in [
                    ("W A S D · Shift · Space · Ctrl · B", "Ходьба, бег/спринт (Shift), прыжок/ручник (Space), присесть (Ctrl), ближний бой (B); в авто W/S = газ/тормоз"),
                    ("F / E · Q · Tab · G · H · C · V / M", "Сесть/угон/выйти (F/E), укрытие/радио (Q), оружие (Tab), клаксон (G), фары (H), назад (C), камера/карта (V/M)"),
                    ("Угон и взлом: Alt + мышь · Z / Mouse4 · R / Mouse5", "Зажмите Alt + мышь (правый стик 360°), Z или Mouse4 + мышь (левый стик), R или Mouse5 + мышь (правый стик)"),
                    ("Авиация: W/S · A/D · Num4/5/6/8 (I/J/K/L) · Space · G", "Тяга вверх/вниз (W/S), рысканье (A/D), наклон/крен (Num8/5/4/6 или I/K/J/L), огонь (Space), шасси (G)"),
                    ("F5 · Ctrl+F5 · F6 · F8 · F9 · F10", "CptnTrainer (F5), режим пешком (Ctrl+F5), захват мыши (F6), камера авто (F8), оверлей FPS (F9), меню Extreme (F10)"),
                ].iter().enumerate() {
                    setting_row(ui, keys, Some(desc), idx > 0, |_| {});
                }
            });
        }

        ui.add_space(16.0);
        if is_pad {
            group_header(ui, "Кнопки геймпада и переназначение HID (DARNER_PAD_BUTTONS)");
            ui.add_space(6.0);
            settings_group(ui, |ui| {
                let is_auto_map = self.darner.pad_buttons.trim().is_empty();
                let map_desc = if is_auto_map {
                    "Сейчас: Авто по VID. Для XInput (Xbox / DS4Windows) схема стандартная; номера HID ниже меняют USB/DirectInput/Switch кнопки."
                } else {
                    "Своя схема DARNER_PAD_BUTTONS активна (0 = отключено / Hat-Switch для крестовины)."
                };
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 11)).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new("Быстрый пресет кнопок HID").size(13.0).color(INK_PRIMARY));
                        ui.label(RichText::new(map_desc).size(11.0).color(INK_MUTED));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (id, label) in [
                                ("auto", "Авто (по VID)"),
                                ("ps", "PS / USB"),
                                ("dinput", "DirectInput (Logitech)"),
                                ("switch", "Switch Pro"),
                                ("xbox_bt", "Xbox Bluetooth"),
                            ] {
                                let active = match id {
                                    "auto" => is_auto_map,
                                    "ps" => self.darner.pad_buttons == "3,2,4,1,5,6,7,8,9,10,11,12",
                                    "dinput" => self.darner.pad_buttons == "2,3,1,4,5,6,7,8,9,10,11,12",
                                    "switch" => self.darner.pad_buttons == "1,2,3,4,5,6,7,8,9,10,11,12",
                                    "xbox_bt" => self.darner.pad_buttons == "1,2,4,5,7,8,0,0,11,12,14,15",
                                    _ => false,
                                };
                                if row_action_button(ui, label, if active { APPLE_GREEN } else { INK_PRIMARY }) {
                                    self.darner.apply_pad_layout_preset(id);
                                    self.notify(format!("Пресет кнопок геймпада: {label}"), APPLE_GREEN);
                                }
                            }
                        });
                    });
                });

                let cur_arr = self.darner.parse_pad_buttons();
                for def in &GAMEPAD_BUTTONS {
                    inset_hairline(ui);
                    let pressed = live_pad.is_some_and(|st| st.is_def_pressed(def));
                    let is_ps_view = self.darner.controls == "dualsense" || self.darner.pad_prompts == "playstation";
                    let btn_title = if is_ps_view {
                        format!("{}  ({} ) · {}", def.ps, def.xbox, def.action)
                    } else {
                        format!("{}  /  {} · {}", def.xbox, def.ps, def.action)
                    };
                    let cur_num = cur_arr[def.index];
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let total_w = ui.available_width();
                            ui.allocate_ui_with_layout(
                                vec2((total_w * 0.62).max(240.0), 0.0),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&btn_title)
                                                .size(13.0)
                                                .color(if pressed { APPLE_GREEN } else { INK_PRIMARY }),
                                        );
                                        if pressed {
                                            ui.add_space(6.0);
                                            ui.label(RichText::new("● НАЖАТА").size(11.0).color(APPLE_GREEN));
                                        }
                                    });
                                    ui.label(RichText::new(def.hint).size(11.0).color(INK_MUTED));
                                },
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if row_action_button(ui, "+", INK_PRIMARY) {
                                    let next = if is_auto_map { 1 } else { (cur_num + 1).min(32) };
                                    self.darner.set_pad_button(def.index, next);
                                }
                                let num_lbl = if is_auto_map {
                                    "Авто".to_owned()
                                } else if cur_num == 0 {
                                    "Выкл / Ось".to_owned()
                                } else {
                                    format!("HID #{cur_num}")
                                };
                                ui.add_sized(
                                    [82.0, 22.0],
                                    egui::Label::new(
                                        RichText::new(num_lbl)
                                            .monospace()
                                            .size(12.0)
                                            .color(if is_auto_map { INK_SECONDARY } else { APPLE_BLUE }),
                                    ),
                                );
                                if row_action_button(ui, "−", INK_SECONDARY) {
                                    let next = if is_auto_map { 0 } else { cur_num.saturating_sub(1) };
                                    self.darner.set_pad_button(def.index, next);
                                }
                            });
                        });
                    });
                }
            });

            ui.add_space(16.0);
            group_header(ui, "Стики, курки и вибрация");
            ui.add_space(6.0);
            settings_group(ui, |ui| {
                setting_row(
                    ui,
                    "Левый стик (LS) и Правый стик (RS)",
                    Some("LS — движение персонажа / руль; RS — камера / прицеливание (оси считываются автоматически)"),
                    false,
                    |ui| {
                        let txt = live_pad.map_or_else(
                            || "Аналоговые оси".to_owned(),
                            |st| format!("LS:{:.0}%,{:.0}% · RS:{:.0}%,{:.0}%", st.lx as f32 / 327.67, st.ly as f32 / 327.67, st.rx as f32 / 327.67, st.ry as f32 / 327.67),
                        );
                        ui.label(RichText::new(txt).monospace().size(11.5).color(INK_SECONDARY));
                    },
                );
                setting_row(
                    ui,
                    "Вибрация (Rumble) и курки LT/L2 · RT/R2",
                    Some("XInput и DualSense/DualShock 4 поддерживают отдачу двигателей; обычные USB HID — только кнопки и оси"),
                    true,
                    |ui| {
                        status_dot(ui, APPLE_GREEN, "Поддерживается");
                    },
                );
            });
            return;
        }

        for (g_idx, group) in BindingGroup::ALL.iter().enumerate() {
            if g_idx > 0 {
                ui.add_space(16.0);
            }
            group_header(ui, group.title());
            ui.add_space(6.0);
            settings_group(ui, |ui| {
                let mut first_in_group = true;
                for idx in 0..self.bindings.entries.len() {
                    if self.bindings.entries[idx].group != *group {
                        continue;
                    }
                    if !first_in_group {
                        inset_hairline(ui);
                    }
                    first_in_group = false;
                    let waiting = self.rebinding_idx == Some(idx);
                    let label = self.bindings.entries[idx].label;
                    let hint = self.bindings.entries[idx].hint;
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let total_w = ui.available_width();
                            ui.allocate_ui_with_layout(
                                vec2((total_w * 0.56).max(240.0), 0.0),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(RichText::new(label).size(13.0).color(INK_PRIMARY));
                                    ui.label(RichText::new(hint).size(11.0).color(INK_MUTED));
                                },
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_label = if waiting { "Нажмите клавишу..." } else { "Назначить" };
                                let btn_color = if waiting { APPLE_AMBER } else { INK_PRIMARY };
                                if row_action_button(ui, btn_label, btn_color) {
                                    self.rebinding_idx = if waiting { None } else { Some(idx) };
                                }
                                ui.add_space(8.0);
                                ui.add_sized(
                                    [178.0, 26.0],
                                    egui::TextEdit::singleline(&mut self.bindings.entries[idx].value).font(egui::TextStyle::Monospace),
                                );
                            });
                        });
                    });
                }
            });
        }
    }

    fn ui_shaders_tools(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Оптимизация, кэш и моды", "Системные оптимизаторы Windows, прогрев кэша, SDK и менеджер модов.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
            });
        });
        ui.add_space(12.0);
        segmented_control(
            ui,
            &mut self.tools_subtab,
            &[
                (ToolsSubTab::CacheOptimize, "Оптимизация и кэш"),
                (ToolsSubTab::ModsAddons, "Моды, SDK и утилиты"),
            ],
        );
        ui.add_space(16.0);

        if self.tools_subtab == ToolsSubTab::ModsAddons {
            self.ui_mods_addons(ui);
            return;
        }

        let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
        let pal = theme::palette();
        egui::Frame::new()
            .fill(card_fill(self.has_wallpaper()))
            .stroke(Stroke::new(1.0, pal.hairline))
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(4, |cols| {
                    kpi_metric(&mut cols[0], "Шейдеры в кэше", &format!("{} ({:.0} МБ)", self.cache.shader_files, mb(self.cache.shader_bytes)), INK_PRIMARY);
                    kpi_metric(&mut cols[1], "Книга пайплайнов", &format!("{:.1} МБ", mb(self.cache.known_pipelines_bytes)), INK_PRIMARY);
                    kpi_metric(&mut cols[2], "Библиотека хоста", &format!("{:.0} МБ", mb(self.cache.library_bytes)), if self.cache.current_exe_warmed { APPLE_GREEN } else { APPLE_AMBER });
                    kpi_metric(&mut cols[3], "Журналы запусков", &format!("{} ({:.1} МБ)", self.cache.log_count, mb(self.cache.log_bytes)), INK_SECONDARY);
                });
            });

        ui.add_space(16.0);
        let busy = self.console.is_running();
        let jobs = self.safe_preload_jobs().to_string();

        group_header(ui, "Системные оптимизаторы Windows (встроены в лаунчер)");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Оптимизация сессии (Extreme Boost)", Some("Приостанавливает службы диска (SysMain/WSearch), CPU 100%, High-Perf GPU"), false, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Восстановить").min_size(vec2(102.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::SessionRestore);
                }
                if ui.add_enabled(!busy, egui::Button::new("Оптимизировать").min_size(vec2(118.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::SessionOptimize);
                }
            });
            setting_row(ui, "Постоянные игровые твики Windows", Some("MMCSS Games, HAGS, таймер, GameDVR Off, USB HID zero-sleep и NTFS кэш с бэкапом"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Откатить").min_size(vec2(102.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::RevertPermanentTweaks);
                }
                if ui.add_enabled(!busy, egui::Button::new("Применить").min_size(vec2(118.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::ApplyPermanentTweaks);
                }
            });
            let gpu_vendor_lbl = match self.hw.gpu_vendor {
                GpuVendor::Nvidia => "NVIDIA: NvAPI DRS (Unlimited Cache) + High-Perf GPU + ExtremeUtility nv-profile",
                GpuVendor::Amd => "AMD Radeon: DirectX High-Performance GPU и отключение NVIDIA-оверхеда",
                GpuVendor::Intel => "Intel Arc/UHD: DirectX High-Performance GPU",
                GpuVendor::Other => "Универсальный профиль High-Performance GPU Windows",
            };
            setting_row(ui, "Профиль видеодрайвера и кэша", Some(gpu_vendor_lbl), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Настроить GPU").min_size(vec2(118.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::GpuDriverProfile);
                }
            });
            let swap_note = format!("Текущий Swap: {:.1} / {:.0} ГБ — находит лучший локальный диск с 32+ ГБ", self.hw.swap_used_gb, self.hw.swap_total_gb);
            setting_row(ui, "Умный файл подкачки (24 ГБ)", Some(&swap_note), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Проверить / задать").min_size(vec2(138.0, 26.0))).clicked() {
                    self.run_builtin_optimizer(OptimizerAction::SmartPagefile);
                }
            });
            setting_row(ui, "Экспорт скриптов в папку Optimize/", Some("Выгружает встроенные .ps1 скрипты рядом с игрой (по желанию)"), true, |ui| {
                if row_action_button(ui, "Сохранить скрипты", INK_SECONDARY) {
                    let target = self
                        .install
                        .as_ref()
                        .and_then(|i| i.root_dir.as_ref().map(|r| r.join("Optimize")).or_else(|| Some(i.game_dir.join("Optimize"))))
                        .unwrap_or_else(optimizers::optimizer_work_dir);
                    match materialize_optimizers(&target) {
                        Ok(n) => self.notify(format!("Выгружено скриптов: {n} -> {}", target.display()), APPLE_GREEN),
                        Err(e) => self.notify(e, APPLE_RED),
                    }
                }
            });
        });

        ui.add_space(16.0);
        group_header(ui, "Подготовка шейдеров и сохранение прогрева");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row_tagged(
                ui,
                "Сохранять прогрев при обновлении сборки / ядра",
                Some(("Рекомендуется", APPLE_GREEN)),
                Some("Автоматически переносит отметку warmed на обновлённый exe, чтобы не тратить 30 мин на повторный preload"),
                false,
                |ui| {
                    if apple_switch(ui, &mut self.lcfg.preserve_preload_on_update) {
                        let _ = self.lcfg.save();
                        if self.lcfg.preserve_preload_on_update {
                            let active_exe = self
                                .install
                                .as_ref()
                                .and_then(|i| i.engine_exe(&self.engine_kind))
                                .map(PathBuf::from);
                            let _ = sync_warmed_mark_for_active_core(active_exe.as_deref(), true);
                            self.refresh_stats();
                        }
                    }
                },
            );
            setting_row(
                ui,
                "Не удалять старый кэш при смене транслятора ядра",
                Some("Передаёт DARNER_KEEP_OLD_SHADERS=1 и DARNER_LIBRARY_KEEP_OLD=1 (полезно при откатах сборок)"),
                true,
                |ui| {
                    if apple_switch(ui, &mut self.lcfg.preserve_shaders_on_core_change) {
                        let _ = self.lcfg.save();
                    }
                },
            );
            setting_row(
                ui,
                "Применять профиль NVIDIA (nv-profile) при старте",
                Some("Расширяет кэш шейдеров драйвера перед запуском игры на видеокартах GeForce"),
                true,
                |ui| {
                    if apple_switch(ui, &mut self.lcfg.apply_nv_profile_on_launch) {
                        let _ = self.lcfg.save();
                    }
                },
            );
            setting_row(ui, "Перевести шейдеры (shaders)", Some("Компиляция шейдеров Xbox DXBC -> DXIL"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Запустить").min_size(vec2(96.0, 26.0))).clicked() {
                    self.run_darner_cli("Перевод шейдеров", vec!["shaders".into(), ".".into(), "--jobs".into(), jobs.clone()]);
                }
            });
            setting_row(ui, "Догреть используемые (preload --used)", Some("Прогрев пайплайнов из известной книги"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Догреть").min_size(vec2(96.0, 26.0))).clicked() {
                    self.run_darner_cli("Прогрев используемых пайплайнов", vec!["preload".into(), "--used".into(), "--jobs".into(), jobs.clone(), ".".into()]);
                }
            });
            setting_row(ui, "Полный прогрев (preload --all)", Some("Пересборка полной библиотеки пайплайнов хоста"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Выполнить").min_size(vec2(96.0, 26.0))).clicked() {
                    self.run_darner_cli("Полный прогрев всех пайплайнов", vec!["preload".into(), "--all".into(), "--jobs".into(), jobs, ".".into()]);
                }
            });
            setting_row(ui, "Диагностика DLSS / GPU / железа", Some("Проверка Streamline, DLSS SDK и конфигурации ПК"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Отчёт rig").min_size(vec2(88.0, 26.0))).clicked() {
                    self.run_darner_cli("Отчёт ExtremeUtility rig", vec!["rig".into()]);
                }
                if ui.add_enabled(!busy, egui::Button::new("Проверить DLSS").min_size(vec2(116.0, 26.0))).clicked() {
                    self.run_darner_cli("Проверка Streamline / DLSS", vec!["upscaler-check".into(), "--device".into()]);
                }
            });
            setting_row(ui, "Компоненты апскейлера и профиль NVIDIA", Some("Загрузка SDK и расширение NVIDIA Shader Cache до 2 ГБ"), true, |ui| {
                if ui.add_enabled(!busy, egui::Button::new("Heap 2 ГБ").min_size(vec2(88.0, 26.0))).clicked() {
                    self.run_darner_cli("Профиль NVIDIA (nv-profile)", vec!["nv-profile".into()]);
                }
                if ui.add_enabled(!busy, egui::Button::new("FSR SDK").min_size(vec2(80.0, 26.0))).clicked() {
                    self.run_darner_cli("Загрузка FSR SDK", vec!["get-fsr".into()]);
                }
                if ui.add_enabled(!busy, egui::Button::new("DLSS SDK").min_size(vec2(86.0, 26.0))).clicked() {
                    self.run_darner_cli("Загрузка DLSS SDK", vec!["get-dlss".into()]);
                }
            });
            setting_row(ui, "Очистка журналов и кэша", Some("Оставляет 5 свежих логов или полностью сбрасывает кэш"), true, |ui| {
                if !self.confirm_clear_shaders {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new("Сбросить кэш...").color(APPLE_AMBER)).min_size(vec2(114.0, 26.0))).clicked() {
                        self.confirm_clear_shaders = true;
                    }
                } else {
                    if row_action_button(ui, "Отмена", INK_SECONDARY) {
                        self.confirm_clear_shaders = false;
                    }
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new("Подтвердить").color(APPLE_RED)).min_size(vec2(100.0, 26.0))).clicked() {
                        self.confirm_clear_shaders = false;
                        self.run_darner_cli("Очистка кэша шейдеров", vec!["clear-shaders".into()]);
                    }
                }
                if ui.add_enabled(!busy, egui::Button::new("Удалить старые логи").min_size(vec2(138.0, 26.0))).clicked() {
                    let logs = list_logs(&darner_home().join("logs"));
                    let mut removed = 0usize;
                    for entry in logs.into_iter().skip(5) {
                        if std::fs::remove_file(&entry.path).is_ok() {
                            removed += 1;
                        }
                    }
                    self.refresh_stats();
                    self.notify(format!("Удалено старых логов: {removed}"), APPLE_GREEN);
                }
            });
        });

        if let Some(opt_dir) = self.install.as_ref().and_then(|i| i.optimize_dir.clone()) {
            ui.add_space(16.0);
            group_header(ui, "Дополнительные скрипты на диске (Optimize/)");
            ui.add_space(6.0);
            settings_group(ui, |ui| {
                let script = opt_dir.join("Bench_Report.ps1");
                if script.is_file() {
                    setting_row(ui, "Отчёт производительности (Bench_Report)", Some("Собирает сводку метрик и стабильности кадров"), false, |ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Сформировать").min_size(vec2(118.0, 26.0))).clicked() {
                            self.show_console = true;
                            let args = vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), script.display().to_string()];
                            runner::spawn_logged_command(
                                self.console.clone(),
                                "Отчёт Bench_Report".into(),
                                PathBuf::from("powershell.exe"),
                                args,
                                opt_dir.clone(),
                                Vec::new(),
                                true,
                            );
                        }
                    });
                    } else {
                    setting_row(ui, "Папка Optimize/ подключена", Some(&opt_dir.display().to_string()), false, |ui| {
                        if row_action_button(ui, "Открыть", INK_PRIMARY) {
                            runner::open_in_explorer(&opt_dir);
                        }
                    });
                }
            });
        }
    }

    fn ui_mods_addons(&mut self, ui: &mut egui::Ui) {
        let pal = theme::palette();
        let busy = self.console.is_running();
        let game_dir = self.install.as_ref().map(|i| i.game_dir.clone());
        let comp = self.addons.components.clone();

        // 1. Official Runtime & Upscaler Components (DLSS / FSR / MFG / D3D12 / PadProxy)
        group_header(ui, "Официальные компоненты, SDK и апскейлеры");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            let items: [(&str, &str, bool, Option<(&str, Vec<&str>)>); 5] = [
                (
                    "NVIDIA DLSS и Streamline SDK",
                    "Нужен для DLSS Super Resolution, Reflex и DLSS Frame Generation на RTX",
                    comp.dlss_present || self.cache.dlss_ready,
                    Some(("Скачать DLSS", vec!["get-dlss"])),
                ),
                (
                    "AMD FidelityFX FSR 3 / FSR 4",
                    "Апскейлер и генерация кадров на GTX, RTX 20/30, Radeon и Intel Arc",
                    comp.fsr_present,
                    Some(("Скачать FSR", vec!["get-fsr"])),
                ),
                (
                    "MFG Unlocker (мод FrameGen для RTX 20/30)",
                    "github.com/dashdogy/MFG-Unlocker · включается в меню F1 (MFG UNLOCKER)",
                    comp.mfg_unlocker_present,
                    Some(("Установить MFG", vec!["get-mfg"])),
                ),
                (
                    "DirectX 12 Runtime (D3D12Core.dll)",
                    "Обновлённый рантайм D3D12 в папке D3D12/ для стабильной трансляции шейдеров",
                    comp.d3d12_core_present,
                    Some(("Скачать D3D12", vec!["get-d3d12"])),
                ),
                (
                    "PadProxy (перехватчик XInput)",
                    "Библиотека xinput1_4.dll рядом с игрой для совместимости нестандартных геймпадов",
                    comp.pad_proxy_present,
                    None,
                ),
            ];
            for (idx, (title, sub, present, action)) in items.into_iter().enumerate() {
                setting_row(ui, title, Some(sub), idx > 0, |ui| {
                    status_dot(
                        ui,
                        if present { APPLE_GREEN } else { APPLE_AMBER },
                        if present { "Установлен" } else { "Не найден" },
                    );
                    if let Some((btn_lbl, cli_args)) = action
                        && ui.add_enabled(!busy && game_dir.is_some(), egui::Button::new(btn_lbl).min_size(vec2(114.0, 26.0))).clicked()
                    {
                        self.run_darner_cli(
                            &format!("Компонент: {title}"),
                            cli_args.into_iter().map(str::to_owned).collect(),
                        );
                    }
                });
            }
        });

        ui.add_space(16.0);

        // 2. Reversible User Mods Manager (`Game/mods/`)
        group_header(ui, "Менеджер пользовательских модов (Game/mods/)");
        ui.add_space(6.0);
        let mods_list = self.addons.mods.clone();
        let mut need_addons_refresh = false;
        settings_group(ui, |ui| {
            let mods_sub = if self.addons.mods_dir_exists {
                format!("Активно/всего: {} / {} · безопасное отключение через .disabled без удаления", mods_list.iter().filter(|m| m.enabled).count(), mods_list.len())
            } else {
                "Папка Game/mods/ ещё не создана — добавьте первый .rpf / .dll / .ini мод".to_owned()
            };
            setting_row(ui, "Каталог пользовательских модов", Some(&mods_sub), false, |ui| {
                if row_action_button(ui, "Обновить", INK_SECONDARY) {
                    need_addons_refresh = true;
                }
                if let Some(ref gdir) = game_dir {
                    if row_action_button(ui, "Папка mods", INK_PRIMARY) {
                        match ensure_mods_dir(gdir) {
                            Ok(mdir) => {
                                runner::open_in_explorer(&mdir);
                                need_addons_refresh = true;
                            }
                            Err(e) => self.notify(e, APPLE_RED),
                        }
                    }
                    if row_action_button(ui, "Добавить мод...", pal.accent)
                        && let Some(file) = rfd::FileDialog::new()
                            .add_filter("Моды (.rpf, .dll, .asi, .ini)", &["rpf", "dll", "asi", "ini", "json", "cfg", "xml"])
                            .pick_file()
                    {
                        match install_mod_file(gdir, &file) {
                            Ok((dest, sha, kind)) => {
                                need_addons_refresh = true;
                                let hash_txt = sha.as_deref().map(|s| &s[..12.min(s.len())]).unwrap_or("-");
                                if kind.is_executable_code() {
                                    self.notify(
                                        format!("Мод установлен ({}) [sha256:{hash_txt}] — проверяйте источник исполняемых DLL/ASI", dest.file_name().and_then(|s| s.to_str()).unwrap_or("файл")),
                                        APPLE_AMBER,
                                    );
                                } else {
                                    self.notify(
                                        format!("Мод установлен: {} (sha256:{hash_txt})", dest.file_name().and_then(|s| s.to_str()).unwrap_or("файл")),
                                        APPLE_GREEN,
                                    );
                                }
                            }
                            Err(e) => self.notify(e, APPLE_RED),
                        }
                    }
                }
            });

            if mods_list.is_empty() {
                setting_row(
                    ui,
                    "Пользовательских модов пока нет",
                    Some("Поместите .rpf, .dll, .asi или конфиг в Game/mods/ или нажмите «Добавить мод...»"),
                    true,
                    |_| {},
                );
            } else {
                for m in &mods_list {
                    let mb = m.size_bytes as f64 / (1024.0 * 1024.0);
                    let hash_part = m.sha256.as_deref().map(|h| format!(" · sha256:{}", &h[..12.min(h.len())])).unwrap_or_default();
                    let warn_part = if m.kind.is_executable_code() { " · код/библиотека" } else { "" };
                    let sub = format!("{}{warn_part} · {mb:.2} МБ{hash_part}", m.kind.label());
                    setting_row_tagged(
                        ui,
                        &m.display_name,
                        Some((m.kind.label(), if m.enabled { APPLE_BLUE } else { INK_MUTED })),
                        Some(&sub),
                        true,
                        |ui| {
                            status_dot(
                                ui,
                                if m.enabled { APPLE_GREEN } else { INK_MUTED },
                                if m.enabled { "Вкл" } else { "Выкл" },
                            );
                            let btn_lbl = if m.enabled { "Отключить" } else { "Включить" };
                            let col = if m.enabled { APPLE_AMBER } else { APPLE_GREEN };
                            if row_action_button(ui, btn_lbl, col) {
                                match toggle_mod_enabled(m) {
                                    Ok(_) => {
                                        need_addons_refresh = true;
                                        self.notify(
                                            format!("{} {}", m.display_name, if m.enabled { "отключён (.disabled)" } else { "включён" }),
                                            APPLE_GREEN,
                                        );
                                    }
                                    Err(e) => self.notify(e, APPLE_RED),
                                }
                            }
                        },
                    );
                }
            }
        });

        if need_addons_refresh {
            self.addons = inspect_addons(game_dir.as_deref());
        }

        ui.add_space(16.0);

        // 3. External Game-Dir Utilities & Safe Built-In Debug Tools (No RAM Injection)
        group_header(ui, "Утилиты сборки и безопасная отладка (без инъекции в ОЗУ)");
        ui.add_space(6.0);
        let tools = self.addons.external_tools.clone();
        settings_group(ui, |ui| {
            setting_row(
                ui,
                "Встроенное меню и телеметрия вместо RAM-трейнера",
                Some("Лаунчер не патчит память процесса (0 ложных тревог Defender): используйте F1 (настройки/MFG), F3 (FPS/VRAM) и вкладку «Графика (XML)»"),
                false,
                |ui| {
                    if row_action_button(ui, "Открыть XML", APPLE_BLUE) {
                        self.tab = Tab::GraphicsXml;
                    }
                },
            );
            for tool in &tools {
                let mb = tool.size_bytes as f64 / (1024.0 * 1024.0);
                let hash_part = tool.sha256.as_deref().map(|h| format!(" · sha256:{}", &h[..12.min(h.len())])).unwrap_or_default();
                let sub = format!("Внешняя утилита в папке игры · {mb:.2} МБ{hash_part}");
                setting_row(ui, &tool.display_name, Some(&sub), true, |ui| {
                    if let Some(parent) = tool.path.parent()
                        && row_action_button(ui, "Папка", INK_SECONDARY)
                    {
                        runner::open_in_explorer(parent);
                    }
                    if row_action_button(ui, "Запустить", APPLE_BLUE) {
                        let res = std::process::Command::new(&tool.path)
                            .current_dir(tool.path.parent().unwrap_or_else(|| std::path::Path::new(".")))
                            .spawn();
                        match res {
                            Ok(_) => self.notify(format!("Запущена утилита {}", tool.display_name), APPLE_GREEN),
                            Err(e) => self.notify(format!("Ошибка запуска: {e}"), APPLE_RED),
                        }
                    }
                });
            }
        });
    }

    fn ui_logs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Журналы и FPS", "Телеметрия запусков ExtremeUtility, авто-диагностика ошибок и отчёт.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if row_action_button(ui, "Обновить", INK_PRIMARY) {
                    self.log_entries = list_logs(&darner_home().join("logs"));
                    self.selected_log_idx = 0;
                    self.log_analysis = self.log_entries.first().and_then(|e| analyze_log(&e.path).ok());
                    self.diag_hints = self
                        .log_analysis
                        .as_ref()
                        .map(diagnose_analysis)
                        .unwrap_or_default();
                }
                if row_action_button(ui, "Отчёт (буфер)", APPLE_BLUE) {
                    let tail = self
                        .log_analysis
                        .as_ref()
                        .map(|a| a.last_lines.as_slice())
                        .unwrap_or(&[]);
                    let report = build_support_report(
                        APP_VERSION,
                        &self.hw,
                        &self.cache,
                        &self.saves,
                        &self.lcfg,
                        &self.darner,
                        tail,
                    );
                    ui.ctx().copy_text(report);
                    self.notify("Диагностический отчёт скопирован в буфер обмена", APPLE_GREEN);
                }
            });
        });
        ui.add_space(14.0);

        if let Some(report) = self
            .last_mini_report
            .clone()
            .or_else(|| self.log_analysis.as_ref().map(|a| build_session_mini_report(None, Some(a))))
        {
            group_header(ui, "Мини-отчёт последней сессии");
            ui.add_space(6.0);
            self.render_mini_report_banner(ui, &report, false);
            ui.add_space(14.0);
        }

        if !self.diag_hints.is_empty() {
            let hints = self.diag_hints.clone();
            group_header(ui, "Умный разбор проблем и рекомендации");
            ui.add_space(6.0);
            let mut action_to_run: Option<DiagnosticAction> = None;
            settings_group(ui, |ui| {
                for (i, h) in hints.iter().enumerate() {
                    let (tag, col) = match h.severity {
                        DiagnosticSeverity::Critical => ("Сбой", APPLE_RED),
                        DiagnosticSeverity::Warning => ("Внимание", APPLE_AMBER),
                        DiagnosticSeverity::Info => ("Справка", APPLE_BLUE),
                    };
                    setting_row_tagged(ui, &h.title, Some((tag, col)), Some(&h.detail), i > 0, |ui| {
                        if let Some(act) = h.action {
                            let btn_lbl = match act {
                                DiagnosticAction::SwitchToLowTextures => "Поставить Low",
                                DiagnosticAction::DisableFrameGen => "Выкл FG",
                                DiagnosticAction::RunSmartPagefile => "Подкачка 24 ГБ",
                                DiagnosticAction::RunPreloadUsed => "Прогреть кэш",
                                DiagnosticAction::DownloadDlssSdk => "DLSS SDK",
                            };
                            if row_action_button(ui, btn_lbl, col) {
                                action_to_run = Some(act);
                            }
                        }
                    });
                }
            });
            if let Some(act) = action_to_run {
                self.apply_diagnostic_action(act);
            }
            ui.add_space(14.0);
        }

        if self.log_entries.is_empty() {
            settings_group(ui, |ui| {
                setting_row(ui, "Журналы отсутствуют", Some("Запустите игру хотя бы один раз"), false, |_| {});
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Файл журнала:").size(12.5).color(INK_SECONDARY));
            let cur_name = self
                .log_entries
                .get(self.selected_log_idx)
                .map(|e| format!("{} ({:.1} КБ)", e.name, e.size_bytes as f64 / 1024.0))
                .unwrap_or_default();
            let mut changed = None;
            egui::ComboBox::from_id_salt("log_pick").width(460.0).selected_text(cur_name).show_ui(ui, |ui| {
                for (i, e) in self.log_entries.iter().enumerate() {
                    let label = format!("{} ({:.1} КБ)", e.name, e.size_bytes as f64 / 1024.0);
                    if ui.selectable_value(&mut self.selected_log_idx, i, label).clicked() {
                        changed = Some(i);
                    }
                }
            });
            if let Some(i) = changed
                && let Some(e) = self.log_entries.get(i)
            {
                self.log_analysis = analyze_log(&e.path).ok();
                self.diag_hints = self
                    .log_analysis
                    .as_ref()
                    .map(diagnose_analysis)
                    .unwrap_or_default();
            }
        });

        if let Some(ref a) = self.log_analysis {
            let pal = theme::palette();
            ui.add_space(14.0);
            egui::Frame::new()
                .fill(card_fill(self.has_wallpaper()))
                .stroke(Stroke::new(1.0, pal.hairline))
                .corner_radius(CornerRadius::same(pal.radius))
                .inner_margin(egui::Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.columns(5, |cols| {
                        if !a.fps_samples.is_empty() {
                            let (avg_title, avg_val) = if let Some((gp_avg, _)) = a.gameplay_fps_stats() {
                                ("Игровой FPS", format!("{gp_avg:.1}"))
                            } else {
                                ("Средний FPS", format!("{:.1}", a.fps_avg()))
                            };
                            kpi_metric(&mut cols[0], avg_title, &avg_val, pal.ink_primary);
                            kpi_metric(&mut cols[1], "Мин / Макс", &format!("{:.0} / {:.0}", a.fps_min(), a.fps_max()), pal.ink_primary);
                            kpi_metric(&mut cols[2], "Спайки >50 мс", &a.over_50ms_samples.to_string(), if a.over_50ms_samples > 0 { pal.amber } else { pal.green });
                        } else {
                            kpi_metric(&mut cols[0], "Средний FPS", "—", pal.ink_muted);
                            kpi_metric(&mut cols[1], "Мин / Макс", "—", pal.ink_muted);
                            kpi_metric(&mut cols[2], "Спайки >50 мс", "0", pal.ink_muted);
                        }
                        kpi_metric(&mut cols[3], "Очередь no room", &a.no_room_count.to_string(), if a.no_room_count > 0 { pal.red } else { pal.green });
                        kpi_metric(&mut cols[4], "ERROR / WARN", &format!("{} / {}", a.error_lines.len(), a.warn_lines.len()), if a.error_lines.is_empty() { pal.green } else { pal.amber });
                    });
                });

            ui.add_space(12.0);
            fps_sparkline(ui, &a.fps_samples, &a.frame_ms_samples);

            if !a.streamline_line.is_empty() || !a.vram_last.is_empty() || !a.library_last.is_empty() {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(card_fill(self.has_wallpaper()))
                    .stroke(Stroke::new(1.0, pal.hairline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if !a.streamline_line.is_empty() {
                            ui.label(RichText::new(&a.streamline_line).monospace().size(11.0).color(pal.green));
                        }
                        if !a.vram_last.is_empty() {
                            ui.label(RichText::new(&a.vram_last).monospace().size(11.0).color(pal.ink_secondary));
                        }
                        if !a.library_last.is_empty() {
                            ui.label(RichText::new(&a.library_last).monospace().size(11.0).color(pal.ink_muted));
                        }
                    });
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Поиск по строкам:").size(12.5).color(pal.ink_secondary));
                ui.add(egui::TextEdit::singleline(&mut self.log_filter).desired_width(280.0));
            });
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(pal.bg_recessed)
                .stroke(Stroke::new(1.0, pal.hairline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        let q = self.log_filter.trim().to_ascii_lowercase();
                        for line in &a.last_lines {
                            if !q.is_empty() && !line.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            ui.label(RichText::new(line).monospace().size(11.0).color(pal.ink_secondary));
                        }
                    });
                });
        }
    }

    fn render_about_modal(&mut self, ctx: &egui::Context) {
        let pal = theme::palette();
        let modal_id = ctx.viewport_id().0.with("about_modal");
        let modal = egui::Modal::new(modal_id)
            .area(egui::Modal::default_area(modal_id).fade_in(false))
            .backdrop_color(Color32::from_rgba_unmultiplied(10, 10, 12, 195))
            .frame(
                egui::Frame::new()
                    .fill(pal.bg_surface)
                    .stroke(Stroke::new(1.0, pal.hairline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ctx, |ui| {
                ui.set_width(374.0);
                ui.vertical_centered(|ui| {
                    paint_app_emblem(ui, 64.0);
                    ui.add_space(12.0);
                    ui.label(RichText::new("Extreme Launcher").family(display_family()).size(22.0).color(pal.ink_primary));
                    ui.label(RichText::new("Extreme Launcher для GTA VI · ExtremeUtility").size(13.0).color(pal.ink_secondary));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("LauncherGTAVI - by @lirika  ·  v{APP_VERSION}"))
                            .monospace()
                            .size(11.0)
                            .color(pal.ink_muted),
                    );
                });

                ui.add_space(16.0);
                hairline(ui);
                ui.add_space(14.0);

                let gpu = if self.hw.gpu_vram_gb > 0.1 {
                    format!("{} ({:.0} ГБ)", self.hw.gpu_name, self.hw.gpu_vram_gb)
                } else {
                    self.hw.gpu_name.clone()
                };
                let cpu_ram = format!(
                    "{} ({}C/{}T) · {:.0} ГБ ОЗУ",
                    shorten_cpu(&self.hw.cpu_brand),
                    self.hw.physical_cores,
                    self.hw.logical_threads,
                    self.hw.ram_total_gb
                );

                egui::Frame::new()
                    .fill(pal.bg_recessed)
                    .stroke(Stroke::new(1.0, pal.hairline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Автор лаунчера").size(12.5).color(pal.ink_secondary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.link(RichText::new("@uslirika").family(bold_family()).size(12.5).color(pal.blue)).clicked() {
                                    runner::open_url(TELEGRAM_URL);
                                }
                            });
                        });
                        ui.add_space(6.0);
                        hairline(ui);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Видеокарта").size(12.0).color(pal.ink_secondary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(&gpu).size(11.5).color(pal.ink_primary));
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Система").size(12.0).color(pal.ink_secondary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(&cpu_ram).size(11.5).color(pal.ink_muted));
                            });
                        });
                    });

                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if telegram_pill_button(ui) {
                        runner::open_url(TELEGRAM_URL);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if apple_cta_button(ui, "Закрыть", vec2(98.0, 30.0), true).clicked() {
                            self.show_about = false;
                        }
                    });
                });
            });

        if modal.should_close() {
            self.show_about = false;
        }
    }

    fn render_trainer_home_card(&mut self, ui: &mut egui::Ui) {
        let pal = theme::palette();
        let installed = self.trainer.installed;
        let running = self.hw.running_game.is_some();
        let valid = self.install.as_ref().is_some_and(DetectedInstallation::is_valid);
        let src_txt = if installed {
            "Установлен в Game\\CptnTrainer\\ · открытие в игре: F5 или RB + A".to_owned()
        } else if self.trainer.disabled_backup {
            "Отключён (резервная копия в CptnTrainer.disabled) · готово к восстановлению".to_owned()
        } else if let Some(ref src) = self.trainer.source_dir {
            format!("Вшит в лаунчер · локальный источник: {}", src.display())
        } else {
            "Вшит прямо в лаунчер · установка в Game\\CptnTrainer одним кликом без скачивания".to_owned()
        };

        egui::Frame::new()
            .fill(card_fill(self.has_wallpaper()))
            .stroke(Stroke::new(
                1.0,
                if installed && self.lcfg.theme.accent_glow {
                    APPLE_GREEN.linear_multiply(0.55)
                } else {
                    pal.hairline
                },
            ))
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            status_dot(
                                ui,
                                if installed { APPLE_GREEN } else { INK_MUTED },
                                if installed {
                                    "Трейнер CptnTrainer (активен · F5 / RB+A)"
                                } else {
                                    "Трейнер CptnTrainer (не активирован)"
                                },
                            );
                        });
                        ui.label(RichText::new(&src_txt).size(11.5).color(pal.ink_muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if installed {
                            if row_action_button(ui, "Деактивировать", APPLE_AMBER) {
                                self.deactivate_trainer_action(false);
                            }
                            if running && row_action_button(ui, "Внедрить в игру", APPLE_GREEN) {
                                self.inject_trainer_now();
                            }
                            let mut auto = self.lcfg.trainer_auto_inject;
                            if ui
                                .checkbox(&mut auto, RichText::new("Автоинжект").size(11.5).color(pal.ink_secondary))
                                .changed()
                            {
                                self.lcfg.trainer_auto_inject = auto;
                                let _ = self.lcfg.save();
                            }
                        } else {
                            let can_activate = valid;
                            if ui
                                .add_enabled(
                                    can_activate,
                                    egui::Button::new(RichText::new("Активировать трейнер").size(12.0).color(pal.cta_ink))
                                        .fill(pal.accent)
                                        .corner_radius(CornerRadius::same(7))
                                        .min_size(vec2(150.0, 27.0)),
                                )
                                .clicked()
                            {
                                self.activate_trainer_action(false);
                            }
                            if valid && row_action_button(ui, "Выбрать папку...", INK_SECONDARY) {
                                self.activate_trainer_action(true);
                            }
                        }
                    });
                });
            });
    }

    fn set_exp_kv(&mut self, key: &str, val: Option<&str>) {
        match val {
            Some(v) if !v.is_empty() => {
                self.darner.extra.insert(key.to_owned(), v.to_owned());
            }
            _ => {
                self.darner.extra.remove(key);
            }
        }
        let _ = self.save_all_configs();
    }

    fn get_exp_kv(&self, key: &str) -> &str {
        self.darner.extra.get(key).map(String::as_str).unwrap_or("")
    }

    fn ui_experimental(&mut self, ui: &mut egui::Ui) {
        let pal = theme::palette();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(
                    ui,
                    "Экспериментально",
                    "Режим эксперта: CptnTrainer, тонкие флаги ядра, оверлей F3 и редактор DARNER_*.",
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
            });
        });
        ui.add_space(14.0);

        // 1. CptnTrainer Full Control
        group_header(ui, "Трейнер CptnTrainer (инжект F5 / RB + A)");
        ui.add_space(6.0);
        let st = self.trainer.clone();
        settings_group(ui, |ui| {
            let status_title = if st.installed {
                "Установлен в Game\\CptnTrainer\\ и готов к работе"
            } else if st.disabled_backup {
                "Отключён (файлы сохранены в Game\\CptnTrainer.disabled)"
            } else {
                "Не установлен в папку игры"
            };
            let inj_sha = st.injector_sha256.as_deref().map(|h| &h[..12.min(h.len())]).unwrap_or("-");
            let dll_sha = st.dll_sha256.as_deref().map(|h| &h[..12.min(h.len())]).unwrap_or("-");
            let status_sub = if st.installed {
                format!(
                    "Injector ({:.2} МБ · sha:{inj_sha}) · DLL ({:.2} МБ · sha:{dll_sha})",
                    st.injector_bytes as f64 / (1024.0 * 1024.0),
                    st.dll_bytes as f64 / (1024.0 * 1024.0),
                )
            } else if let Some(ref src) = st.source_dir {
                format!("Источник: {}", src.display())
            } else {
                "Встроен прямо в LauncherGTAVI.exe (готов к установке без скачивания)".to_owned()
            };

            setting_row_tagged(
                ui,
                status_title,
                Some((if st.installed { "Активен" } else { "Откл" }, if st.installed { APPLE_GREEN } else { INK_MUTED })),
                Some(&status_sub),
                false,
                |ui| {
                    if st.installed {
                        if row_action_button(ui, "Удалить полностью", APPLE_RED) {
                            self.deactivate_trainer_action(true);
                        }
                        if row_action_button(ui, "Деактивировать", APPLE_AMBER) {
                            self.deactivate_trainer_action(false);
                        }
                        if row_action_button(ui, "Внедрить сейчас", APPLE_GREEN) {
                            self.inject_trainer_now();
                        }
                    } else {
                        if row_action_button(ui, "Выбрать папку...", INK_SECONDARY) {
                            self.activate_trainer_action(true);
                        }
                        if row_action_button(ui, "Активировать трейнер", APPLE_GREEN) {
                            self.activate_trainer_action(false);
                        }
                    }
                },
            );

            setting_row(
                ui,
                "Автоматически внедрять CptnTrainer при старте игры",
                Some("После готовности окна и рендера Extreme.exe подключает CptnTrainer.dll (меню: F5 или RB+A · режим пешком: Ctrl+F5)"),
                true,
                |ui| {
                    if apple_switch(ui, &mut self.lcfg.trainer_auto_inject) {
                        let _ = self.lcfg.save();
                    }
                },
            );
        });

        ui.add_space(16.0);

        // 2. Experimental Graphics & Upscaler Overrides
        group_header(ui, "Экспериментальная графика и апскейлеры (ExtremeUtility)");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            let mut hdr = self.get_exp_kv("DARNER_HDR") == "1";
            setting_row(ui, "HDR-вывод (DARNER_HDR)", Some("Вывод расширенного динамического диапазона на HDR10-монитор"), false, |ui| {
                if apple_switch(ui, &mut hdr) {
                    self.set_exp_kv("DARNER_HDR", if hdr { Some("1") } else { None });
                }
            });

            let mut shadow_lift = self.get_exp_kv("DARNER_SHADOW_LIFT").to_owned();
            setting_row(ui, "Коррекция теней (DARNER_SHADOW_LIFT)", Some("Осветляет тёмные тени и интерьеры без потери контраста (0.06–0.21)"), true, |ui| {
                if segmented_str(ui, &mut shadow_lift, &[("", "Авто"), ("0.06", "0.06"), ("0.12", "0.12"), ("0.21", "0.21")]) {
                    let val = if shadow_lift.is_empty() { None } else { Some(shadow_lift.as_str()) };
                    self.set_exp_kv("DARNER_SHADOW_LIFT", val);
                }
            });

            let mut mip_bias = self.get_exp_kv("DARNER_MIP_BIAS").to_owned();
            setting_row(ui, "Сдвиг MIP текстур (DARNER_MIP_BIAS)", Some("-1.0 делает текстуры чётче; +0.5 экономит VRAM и снижает алиасинг"), true, |ui| {
                if segmented_str(ui, &mut mip_bias, &[("-1.0", "-1.0"), ("", "Авто"), ("0", "0"), ("0.5", "+0.5")]) {
                    let val = if mip_bias.is_empty() { None } else { Some(mip_bias.as_str()) };
                    self.set_exp_kv("DARNER_MIP_BIAS", val);
                }
            });

            let mut mfg = self.get_exp_kv("DARNER_MFG_UNLOCKER") == "1";
            setting_row(ui, "MFG Unlocker (DARNER_MFG_UNLOCKER)", Some("Активирует генерацию кадров на RTX 20/30 (требует загруженный мод MFG)"), true, |ui| {
                if apple_switch(ui, &mut mfg) {
                    self.set_exp_kv("DARNER_MFG_UNLOCKER", if mfg { Some("1") } else { None });
                }
            });

            let mut force_mfg = self.get_exp_kv("DARNER_FORCE_MFG_RTX40") == "1";
            setting_row(ui, "Форсировать MFG (DARNER_FORCE_MFG_RTX40)", Some("Принудительная Multi-Frame Generation даже на картах без проверки SDK"), true, |ui| {
                if apple_switch(ui, &mut force_mfg) {
                    self.set_exp_kv("DARNER_FORCE_MFG_RTX40", if force_mfg { Some("1") } else { None });
                }
            });

            let mut hw_rt = self.get_exp_kv("DARNER_RT_HARDWARE").to_owned();
            setting_row(ui, "Аппаратная трассировка лучей (DARNER_RT_HARDWARE)", Some("Прямой контроль аппаратного DXR RT вместо авто-выбора"), true, |ui| {
                if segmented_str(ui, &mut hw_rt, &[("", "Авто"), ("1", "Вкл"), ("0", "Выкл")]) {
                    let val = if hw_rt.is_empty() { None } else { Some(hw_rt.as_str()) };
                    self.set_exp_kv("DARNER_RT_HARDWARE", val);
                }
            });
        });

        ui.add_space(16.0);

        group_header(ui, "Extreme Engine (@lirika) — прямые настройки LARP_*");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            let mut fg_backend = self.get_exp_kv("LARP_FG_BACKEND").to_owned();
            setting_row(ui, "Бэкенд FrameGen (LARP_FG_BACKEND)", Some("NGX встроен в Extreme Engine; Streamline использует внешние DLL"), false, |ui| {
                if segmented_str(ui, &mut fg_backend, &[("", "Авто"), ("ngx", "NGX"), ("streamline", "Streamline")]) {
                    let val = if fg_backend.is_empty() { None } else { Some(fg_backend.as_str()) };
                    self.set_exp_kv("LARP_FG_BACKEND", val);
                }
            });

            let mut wait_ms = self.get_exp_kv("LARP_PIPELINE_WAIT_MS").to_owned();
            setting_row(ui, "Бюджет компиляции пайплайна (LARP_PIPELINE_WAIT_MS)", Some("По умолчанию выкл (без 1-кадрового мерцания); 8 мс уменьшает статтеры в поездках"), true, |ui| {
                if segmented_str(ui, &mut wait_ms, &[("", "Авто (Выкл)"), ("0", "0 мс"), ("8", "8 мс"), ("16", "16 мс")]) {
                    let val = if wait_ms.is_empty() { None } else { Some(wait_ms.as_str()) };
                    self.set_exp_kv("LARP_PIPELINE_WAIT_MS", val);
                }
            });

            let mut hdr_mode = self.get_exp_kv("LARP_HDR").to_owned();
            setting_row(ui, "Нативный HDR10 (LARP_HDR)", Some("G2084 P2020 вывод (только если HDR включён в Windows)"), true, |ui| {
                if segmented_str(ui, &mut hdr_mode, &[("", "Авто"), ("1", "Вкл"), ("0", "Выкл")]) {
                    let val = if hdr_mode.is_empty() { None } else { Some(hdr_mode.as_str()) };
                    self.set_exp_kv("LARP_HDR", val);
                }
            });

            let mut ds_trig = self.get_exp_kv("LARP_DS_TRIGGERS").to_owned();
            setting_row(ui, "Адаптивные триггеры DualSense (LARP_DS_TRIGGERS)", Some("USB/BT сопротивление курков, вибрация отдачи и спецэффекты PS5"), true, |ui| {
                if segmented_str(ui, &mut ds_trig, &[("", "Авто"), ("1", "Вкл"), ("0", "Выкл")]) {
                    let val = if ds_trig.is_empty() { None } else { Some(ds_trig.as_str()) };
                    self.set_exp_kv("LARP_DS_TRIGGERS", val);
                }
            });

            let mut lightbar = self.get_exp_kv("LARP_DS_LIGHTBAR").to_owned();
            setting_row(ui, "Подсветка DualSense (LARP_DS_LIGHTBAR)", Some("Цвет световой панели контроллера PS5/PS4"), true, |ui| {
                if segmented_str(ui, &mut lightbar, &[("", "Синий (авто)"), ("FF0080", "Неон"), ("00E5FF", "Голубой"), ("off", "Выкл")]) {
                    let val = if lightbar.is_empty() { None } else { Some(lightbar.as_str()) };
                    self.set_exp_kv("LARP_DS_LIGHTBAR", val);
                }
            });

            let mut watchdog_off = self.get_exp_kv("LARP_TITLE_WATCHDOG") == "0";
            setting_row(ui, "Отключить 30s таймер зависания (LARP_TITLE_WATCHDOG=0)", Some("Защищает от ложного срабатывания сторожевого таймера игры при долгой загрузке"), true, |ui| {
                if apple_switch(ui, &mut watchdog_off) {
                    self.set_exp_kv("LARP_TITLE_WATCHDOG", if watchdog_off { Some("0") } else { None });
                }
            });

            let mut audio_lock = self.get_exp_kv("LARP_AUDIO_LOCK") == "1";
            setting_row(ui, "Закрепить память аудио в ОЗУ (LARP_AUDIO_LOCK)", Some("Удерживает звуковые буферы в физической памяти без выгрузки в swap"), true, |ui| {
                if apple_switch(ui, &mut audio_lock) {
                    self.set_exp_kv("LARP_AUDIO_LOCK", if audio_lock { Some("1") } else { None });
                }
            });

            let mut kept_mips = self.get_exp_kv("LARP_KEPT_MIPS_MB").to_owned();
            setting_row(ui, "Лимит кэша мип-уровней VRAM (LARP_KEPT_MIPS_MB)", Some("В 1.3.0 авто-режим сам масштабирует лимит под VRAM (target/24 ~ 270–320 МБ на 8 ГБ)"), true, |ui| {
                if segmented_str(ui, &mut kept_mips, &[("", "Авто"), ("512", "512 МБ"), ("1024", "1024 МБ"), ("2048", "2048 МБ")]) {
                    let val = if kept_mips.is_empty() { None } else { Some(kept_mips.as_str()) };
                    self.set_exp_kv("LARP_KEPT_MIPS_MB", val);
                }
            });

            let mut quad_wait = self.get_exp_kv("LARP_QUAD_VARIANT_WAIT") == "1";
            setting_row(ui, "Ждать компиляцию quad-вариантов (LARP_QUAD_VARIANT_WAIT)", Some("Убирает мерцание облаков и дизеринга во время компиляции шейдеров (1.3.0)"), true, |ui| {
                if apple_switch(ui, &mut quad_wait) {
                    self.set_exp_kv("LARP_QUAD_VARIANT_WAIT", if quad_wait { Some("1") } else { None });
                }
            });

            let mut keep_drawn = self.get_exp_kv("LARP_KEEP_DRAWN_PIPELINES").to_owned();
            setting_row(ui, "Удержание использованных пайплайнов (LARP_KEEP_DRAWN_PIPELINES)", Some("В 1.3.0 включено по умолчанию; при нехватке commit RAM отключается автоматически"), true, |ui| {
                if segmented_str(ui, &mut keep_drawn, &[("", "Авто (Вкл)"), ("1", "Вкл"), ("0", "Выкл")]) {
                    let val = if keep_drawn.is_empty() { None } else { Some(keep_drawn.as_str()) };
                    self.set_exp_kv("LARP_KEEP_DRAWN_PIPELINES", val);
                }
            });

            let mut keep_all_pipes = self.get_exp_kv("LARP_KEEP_GRAPHICS_PIPELINES") == "1";
            setting_row(ui, "Держать ВСЕ графические пайплайны в ОЗУ (LARP_KEEP_GRAPHICS_PIPELINES)", Some("ВНИМАНИЕ: только для систем с 64+ ГБ ОЗУ — на 16–32 ГБ вызовет нехватку commit памяти"), true, |ui| {
                if apple_switch(ui, &mut keep_all_pipes) {
                    self.set_exp_kv("LARP_KEEP_GRAPHICS_PIPELINES", if keep_all_pipes { Some("1") } else { None });
                }
            });

            let mut reflex_sleep = self.get_exp_kv("LARP_REFLEX_SLEEP").to_owned();
            setting_row(ui, "Ожидание Reflex перед тиком (LARP_REFLEX_SLEEP)", Some("0 пропускает CPU-сон Reflex перед тиком (чуть выше буферизация, ниже стабильность задержки)"), true, |ui| {
                if segmented_str(ui, &mut reflex_sleep, &[("", "Авто (Вкл)"), ("0", "Выкл (0)")]) {
                    let val = if reflex_sleep.is_empty() { None } else { Some(reflex_sleep.as_str()) };
                    self.set_exp_kv("LARP_REFLEX_SLEEP", val);
                }
            });

            let mut lmb_melee = self.get_exp_kv("LARP_LMB_MELEE") == "1";
            setting_row(ui, "Удар на ЛКМ без оружия (LARP_LMB_MELEE)", Some("Когда персонаж пешком и безоружен, ЛКМ также нажимает X (удар)"), true, |ui| {
                if apple_switch(ui, &mut lmb_melee) {
                    self.set_exp_kv("LARP_LMB_MELEE", if lmb_melee { Some("1") } else { None });
                }
            });

            let mut ads_sens = self.get_exp_kv("LARP_ADS_SENS").to_owned();
            setting_row(ui, "Чувствительность прицела ADS (LARP_ADS_SENS)", Some("Множитель скорости камеры при прицеливании из оружия пешком"), true, |ui| {
                if segmented_str(ui, &mut ads_sens, &[("", "Авто (1.0)"), ("0.5", "0.5"), ("0.7", "0.7"), ("0.85", "0.85")]) {
                    let val = if ads_sens.is_empty() { None } else { Some(ads_sens.as_str()) };
                    self.set_exp_kv("LARP_ADS_SENS", val);
                }
            });

            let mut flight_mouse = self.get_exp_kv("LARP_FLIGHT_MOUSE") == "1";
            setting_row(ui, "Полёт мышью в авиации (LARP_FLIGHT_MOUSE)", Some("В кресле пилота самолёта/вертолёта мышь управляет тангажом и креном (при заданных клавишах полёта)"), true, |ui| {
                if apple_switch(ui, &mut flight_mouse) {
                    self.set_exp_kv("LARP_FLIGHT_MOUSE", if flight_mouse { Some("1") } else { None });
                }
            });

            let mut ds_haptics = self.get_exp_kv("LARP_DS_HAPTICS").to_owned();
            setting_row(ui, "Тактильная отдача DualSense USB (LARP_DS_HAPTICS)", Some("Направляет PadHaptics игры в актуаторы DualSense по USB, не трогая встроенный динамик"), true, |ui| {
                if segmented_str(ui, &mut ds_haptics, &[("", "Авто"), ("1", "Вкл (1)"), ("0", "Выкл (0)")]) {
                    let val = if ds_haptics.is_empty() { None } else { Some(ds_haptics.as_str()) };
                    self.set_exp_kv("LARP_DS_HAPTICS", val);
                }
            });

            let mut nv_shadow = self.get_exp_kv("LARP_NVIDIA_SHADOW_REPLACE").to_owned();
            setting_row(ui, "Шейдер теней NVIDIA (LARP_NVIDIA_SHADOW_REPLACE)", Some("Управляет заменой 191ecaed66eea3b1 (Авто выбирает -O3 или -Od на RTX 50 Blackwell 616.00..620.99)"), true, |ui| {
                if segmented_str(ui, &mut nv_shadow, &[("", "Авто"), ("o3", "-O3"), ("od", "-Od"), ("0", "Выкл (0)")]) {
                    let val = if nv_shadow.is_empty() { None } else { Some(nv_shadow.as_str()) };
                    self.set_exp_kv("LARP_NVIDIA_SHADOW_REPLACE", val);
                }
            });

            let mut ram_floor = self.get_exp_kv("LARP_HOST_RAM_FLOOR_MB").to_owned();
            setting_row(ui, "Порог свободной ОЗУ для shadow-копий (LARP_HOST_RAM_FLOOR_MB)", Some("При нехватке свободной RAM ниже порога новые копии остаются на хосте (по умолчанию 768 МБ)"), true, |ui| {
                if segmented_str(ui, &mut ram_floor, &[("", "Авто (768)"), ("512", "512 МБ"), ("1024", "1024 МБ"), ("0", "Выкл (0)")]) {
                    let val = if ram_floor.is_empty() { None } else { Some(ram_floor.as_str()) };
                    self.set_exp_kv("LARP_HOST_RAM_FLOOR_MB", val);
                }
            });

            let mut host_float = self.get_exp_kv("LARP_HOST_FLOAT") == "1";
            setting_row(ui, "Ускорение float-шейдеров NVIDIA (LARP_HOST_FLOAT)", Some("Новое в 1.3.0: быстрые пути FMax/FMin/med3 для NVIDIA (изолированный кэш шейдеров)"), true, |ui| {
                if apple_switch(ui, &mut host_float) {
                    self.set_exp_kv("LARP_HOST_FLOAT", if host_float { Some("1") } else { None });
                }
            });

            let mut residency_prio = self.get_exp_kv("LARP_RESIDENCY_PRIORITY").to_owned();
            setting_row(ui, "Приоритеты резидентности VRAM WDDM (LARP_RESIDENCY_PRIORITY)", Some("Новое в 1.3.0: держит горячие цели и буферы FG в VRAM на 6–12 ГБ картах (вкл. по умолчанию)"), true, |ui| {
                if segmented_str(ui, &mut residency_prio, &[("", "Авто (Вкл)"), ("0", "Выкл (0)")]) {
                    let val = if residency_prio.is_empty() { None } else { Some(residency_prio.as_str()) };
                    self.set_exp_kv("LARP_RESIDENCY_PRIORITY", val);
                }
            });

            let mut warm_manifest = self.get_exp_kv("LARP_WARM_MANIFEST").to_owned();
            setting_row(ui, "Манифест быстрого старта пайплайнов (LARP_WARM_MANIFEST)", Some("Новое в 1.3.0: пропускает повторную трансляцию уже скомпилированных пайплайнов при тёплом запуске"), true, |ui| {
                if segmented_str(ui, &mut warm_manifest, &[("", "Авто (Вкл)"), ("0", "Выкл (0)"), ("verify", "Verify")]) {
                    let val = if warm_manifest.is_empty() { None } else { Some(warm_manifest.as_str()) };
                    self.set_exp_kv("LARP_WARM_MANIFEST", val);
                }
            });

            let mut keep_world_load = self.get_exp_kv("LARP_KEEP_WORLD_LOAD") == "1";
            setting_row(ui, "Удерживать пайплайны загрузки мира (LARP_KEEP_WORLD_LOAD)", Some("Новое в 1.3.0: убирает статтер в первые секунды после входа в мир (при ≥4 ГБ commit RAM)"), true, |ui| {
                if apple_switch(ui, &mut keep_world_load) {
                    self.set_exp_kv("LARP_KEEP_WORLD_LOAD", if keep_world_load { Some("1") } else { None });
                }
            });

            let mut dsp_reverb = self.get_exp_kv("LARP_DSP_REVERB").to_owned();
            setting_row(ui, "CPU-реверберация аудио (LARP_DSP_REVERB)", Some("Новое в 1.3.0: 0 отключает свёрточную реверберацию на CPU при заикании звука"), true, |ui| {
                if segmented_str(ui, &mut dsp_reverb, &[("", "Авто (Вкл)"), ("0", "Выкл (0)")]) {
                    let val = if dsp_reverb.is_empty() { None } else { Some(dsp_reverb.as_str()) };
                    self.set_exp_kv("LARP_DSP_REVERB", val);
                }
            });

            let mut ds_touchpad = self.get_exp_kv("LARP_DS_TOUCHPAD").to_owned();
            setting_row(ui, "Тачпад DualSense / DualShock 4 (LARP_DS_TOUCHPAD)", Some("Новое в 1.3.0: управление картой и свайпы D-pad через сенсорную панель PlayStation"), true, |ui| {
                if segmented_str(ui, &mut ds_touchpad, &[("", "Авто"), ("map", "Карта"), ("split", "Раздельный"), ("0", "Выкл")]) {
                    let val = if ds_touchpad.is_empty() { None } else { Some(ds_touchpad.as_str()) };
                    self.set_exp_kv("LARP_DS_TOUCHPAD", val);
                }
            });

            let mut ds_trig_str = self.get_exp_kv("LARP_DS_TRIGGER_STRENGTH").to_owned();
            setting_row(ui, "Сила адаптивных курков DualSense (LARP_DS_TRIGGER_STRENGTH)", Some("Новое в 1.3.0: интенсивность сопротивления курков L2/R2 (также меняется в F10)"), true, |ui| {
                if segmented_str(ui, &mut ds_trig_str, &[("", "Сильно (авто)"), ("medium", "Средне"), ("weak", "Слабо"), ("off", "Выкл")]) {
                    let val = if ds_trig_str.is_empty() { None } else { Some(ds_trig_str.as_str()) };
                    self.set_exp_kv("LARP_DS_TRIGGER_STRENGTH", val);
                }
            });
        });

        ui.add_space(16.0);

        // 3. Engine Memory, Async Submit & Overlay Telemetry
        group_header(ui, "Память, очереди GPU, телеметрия и DRED (Extreme / ExtremeUtility)");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            let mut vram_mb = self.get_exp_kv("DARNER_VRAM_BUDGET_MB").to_owned();
            setting_row(ui, "Ручной лимит VRAM (--card-budget / DARNER_VRAM_BUDGET_MB)", Some("Жёстко ограничивает бюджет видеопамяти в Extreme и ExtremeUtility (МБ)"), false, |ui| {
                if segmented_str(ui, &mut vram_mb, &[("", "Авто"), ("5600", "5.6 ГБ"), ("6400", "6.4 ГБ"), ("8192", "8 ГБ"), ("12288", "12 ГБ")]) {
                    let val = if vram_mb.is_empty() { None } else { Some(vram_mb.as_str()) };
                    self.set_exp_kv("DARNER_VRAM_BUDGET_MB", val);
                }
            });

            let mut keep_free = self.get_exp_kv("DARNER_TEXTURE_KEEP_FREE_MB").to_owned();
            setting_row(ui, "Резерв VRAM (DARNER_TEXTURE_KEEP_FREE_MB)", Some("Сколько МБ оставлять свободными для драйвера Windows и FrameGen"), true, |ui| {
                if segmented_str(ui, &mut keep_free, &[("", "Авто"), ("256", "256 МБ"), ("512", "512 МБ"), ("1024", "1024 МБ")]) {
                    let val = if keep_free.is_empty() { None } else { Some(keep_free.as_str()) };
                    self.set_exp_kv("DARNER_TEXTURE_KEEP_FREE_MB", val);
                }
            });

            for (key, title, sub) in [
                ("DARNER_ASYNC_SUBMIT", "Асинхронная подача команд (ExtremeUtility: DARNER_ASYNC_SUBMIT)", "Только для ExtremeUtility: выносит GPU-листы в отдельный поток (отключает FrameGen при 1)"),
                ("DARNER_SKIP_TITLE_ASSERTS", "Пропускать ассерты игры (ExtremeUtility: DARNER_SKIP_TITLE_ASSERTS)", "Только для ExtremeUtility: игнорирует некритичные проверки движка игры"),
                ("DARNER_D3D12_DRED", "Отладка падений GPU D3D12 DRED (LARP_D3D12_DRED / DARNER_D3D12_DRED)", "Замедляет рендер, но фиксирует точный шейдер при Device Removed"),
                ("DARNER_STALL_REPORT", "Лог зависаний кадра (Extreme: LARP_STALL_S=0.5 / ExtremeUtility)", "Фиксирует причину длинных кадров (>0.5с в Extreme) и ожиданий CPU/GPU"),
                ("DARNER_PANEL", "Оверлей телеметрии со старта (Extreme: F9 / ExtremeUtility: F3)", "Включает встроенный оверлей статистики при входе (в Extreme также на F9)"),
                ("DARNER_PANEL_GRAPHS", "Графики времени кадра в F3 (ExtremeUtility: DARNER_PANEL_GRAPHS)", "Только для ExtremeUtility: добавляет гистограмму кадров в оверлей F3"),
            ] {
                let mut on = self.get_exp_kv(key) == "1";
                setting_row(ui, title, Some(sub), true, |ui| {
                    if apple_switch(ui, &mut on) {
                        self.set_exp_kv(key, if on { Some("1") } else { None });
                    }
                });
            }
        });

        ui.add_space(16.0);

        // 4. Custom Key=Value Overrides + CLI Preview
        group_header(ui, "Прямой редактор переменных DARNER_* и CLI-команда");
        ui.add_space(6.0);
        let extra_keys: Vec<(String, String)> = self
            .darner
            .extra
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        settings_group(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Добавить флаг:").size(12.5).color(pal.ink_secondary));
                    ui.add_sized([220.0, 26.0], egui::TextEdit::singleline(&mut self.custom_env_key).hint_text("DARNER_FLAG"));
                    ui.label("=");
                    ui.add_sized([120.0, 26.0], egui::TextEdit::singleline(&mut self.custom_env_val).hint_text("1"));
                    if row_action_button(ui, "Добавить", pal.accent) {
                        let k = self.custom_env_key.trim().to_ascii_uppercase();
                        let v = self.custom_env_val.trim().to_owned();
                        if k.len() >= 3 && !k.contains('=') && !v.is_empty() {
                            self.set_exp_kv(&k, Some(&v));
                            self.notify(format!("Добавлено {k}={v}"), APPLE_GREEN);
                        } else {
                            self.notify("Укажите корректное имя переменной и значение", APPLE_AMBER);
                        }
                    }
                });
            });

            if !extra_keys.is_empty() {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (k, v) in &extra_keys {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{k} = {v}")).monospace().size(12.0).color(pal.ink_primary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if row_action_button(ui, "Удалить", APPLE_RED) {
                                    self.set_exp_kv(k, None);
                                }
                            });
                        });
                    }
                });
            }

            let (cli_preview, env_preview) = if self.engine_kind == EngineKind::Extreme {
                let gdir = self
                    .install
                    .as_ref()
                    .map(|i| i.game_dir.clone())
                    .unwrap_or_else(|| PathBuf::from("Game"));
                let texe = self
                    .install
                    .as_ref()
                    .and_then(|i| i.title_exe.clone())
                    .unwrap_or_else(|| gdir.join("game_scarlett_master.exe"));
                let dhome = darner_home();
                let (e_args, e_envs) = self.darner.build_extreme_launch(
                    &texe,
                    &gdir,
                    &dhome.join("data"),
                    &dhome.join("cache-extreme"),
                    &dhome.join("controls.ini"),
                    self.lcfg.preserve_shaders_on_core_change,
                    self.lcfg.trainer_active,
                    false,
                );
                (
                    format!("Extreme.exe {}", e_args.join(" ")),
                    e_envs
                        .into_iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join("  "),
                )
            } else {
                let preview_caps = self
                    .install
                    .as_ref()
                    .and_then(|i| i.engine_exe(&self.engine_kind))
                    .map(probe_engine_capabilities)
                    .unwrap_or_else(|| engine::EngineCapabilities::conservative_for(self.engine_kind));
                (
                    self.darner
                        .build_play_args_for_caps(
                            self.engine_kind == EngineKind::Darner,
                            &preview_caps,
                            self.lcfg.preserve_shaders_on_core_change,
                        )
                        .join(" "),
                    String::new(),
                )
            };
            inset_hairline(ui);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.engine_kind == EngineKind::Extreme {
                            "Предпросмотр запуска Extreme Engine (@lirika)"
                        } else {
                            "Предпросмотр команды запуска play"
                        })
                        .size(12.0)
                        .color(pal.ink_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if row_action_button(ui, "Копировать CLI", APPLE_BLUE) {
                            let full = if env_preview.is_empty() {
                                cli_preview.clone()
                            } else {
                                format!("{cli_preview}\n{env_preview}")
                            };
                            ui.ctx().copy_text(full);
                            self.notify("Команда запуска скопирована", APPLE_GREEN);
                        }
                    });
                });
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(&cli_preview).monospace().size(11.0).color(pal.ink_muted)).wrap());
                if !env_preview.is_empty() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&env_preview).monospace().size(10.0).color(pal.ink_muted)).wrap());
                }
            });
        });

        ui.add_space(16.0);
        group_header(ui, "Диагностика ядер сборки (Extreme / ExtremeUtility / darner / victory)");
        ui.add_space(6.0);
        let active_exe = self
            .install
            .as_ref()
            .and_then(|i| i.engine_exe(&self.engine_kind))
            .map(PathBuf::from);
        let kernels = self.kernels.clone();
        settings_group(ui, |ui| {
            if kernels.is_empty() {
                setting_row(ui, "Исполняемые ядра не найдены", Some("Укажите папку игры на Главной"), false, |_| {});
            } else {
                for (i, k) in kernels.iter().enumerate() {
                    let is_active = active_exe.as_ref() == Some(&k.path);
                    let mb = k.size_bytes as f64 / (1024.0 * 1024.0);
                    let b3 = k.blake3_hash.as_deref().unwrap_or("-");
                    let sub = format!("{mb:.2} МБ · BLAKE3: {b3} · анти-статтер и сохранение прогрева поддерживаются");
                    let tag = if k.is_recommended {
                        Some(("Рекомендуется", APPLE_GREEN))
                    } else if k.name == "victory.exe" {
                        Some(("Резерв", APPLE_AMBER))
                    } else {
                        Some(("Старее", INK_MUTED))
                    };
                    setting_row_tagged(ui, k.name, tag, Some(&sub), i > 0, |ui| {
                        status_dot(
                            ui,
                            if is_active { APPLE_GREEN } else { INK_MUTED },
                            if is_active { "Активно" } else { "На диске" },
                        );
                    });
                }
            }
        });
    }

    fn render_kernel_ota_row(&mut self, ui: &mut egui::Ui, divider: bool) {
        let ota = self.updater.snapshot();
        if ota.kernel_available.is_none() && matches!(ota.kernel_phase, KernelUpdatePhase::Idle) && ota.kernel_message.is_empty() {
            return;
        }
        let game_running = self.hw.running_game.is_some();
        let busy = self.updater.is_busy() || game_running;
        let (badge_txt, badge_col) = match ota.kernel_phase {
            KernelUpdatePhase::Available => ("Доступно", APPLE_GREEN),
            KernelUpdatePhase::Downloading => ("Установка...", APPLE_AMBER),
            KernelUpdatePhase::Installed => ("Установлено", APPLE_GREEN),
            KernelUpdatePhase::Failed => ("Ошибка", APPLE_RED),
            KernelUpdatePhase::Idle => ("Актуально", APPLE_BLUE),
        };
        let subtitle = if game_running && ota.kernel_available.is_some() {
            format!("{} (закройте игру перед обновлением)", ota.kernel_message)
        } else {
            ota.kernel_message.clone()
        };
        setting_row_tagged(
            ui,
            "Ядро Extreme.exe + шейдеры (OTA)",
            Some((badge_txt, badge_col)),
            Some(subtitle.as_str()),
            divider,
            |ui| {
                if ota.kernel_available.is_some()
                    && let Some(ref inst) = self.install
                    && ui.add_enabled(!busy, egui::Button::new("Обновить ядро").min_size(vec2(128.0, 26.0))).clicked()
                {
                    self.updater.install_kernel_async(inst.game_dir.clone(), self.logger.clone());
                }
            },
        );
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Настройки",
            "Сведения о проекте, журнал debug.log для обратной связи, оформление и обновления по воздуху.",
        );
        ui.add_space(12.0);

        // 1. Launcher & Author Info
        group_header(ui, "О лаунчере и авторе");
        ui.add_space(5.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Название лаунчера", Some("LauncherGTAVI - by @lirika · Extreme Launcher"), false, |ui| {
                let ver_label = if APP_VERSION.contains("alpha") || APP_VERSION.contains("beta") {
                    format!("v{APP_VERSION}")
                } else {
                    format!("v{APP_VERSION} Beta")
                };
                ui.label(RichText::new(ver_label).monospace().size(12.0).color(INK_PRIMARY));
            });
            setting_row(ui, "Модификация игры и окна", Some("Внутриигровое окно и встроенные оптимизаторы"), true, |ui| {
                ui.label(RichText::new("ExtremeUtility made in @uslirika").size(12.5).color(INK_SECONDARY));
            });
            setting_row(
                ui,
                "Совместимость конфигураций",
                Some("Автоадаптация пресетов под CPU, GPU, VRAM и ОЗУ любого ПК"),
                true,
                |ui| {
                    status_dot(ui, APPLE_GREEN, "NVIDIA · AMD · Intel");
                },
            );
            setting_row(
                ui,
                "Обратная связь и автор",
                Some("Баг-репорты с debug.log, вопросы и предложения автору"),
                true,
                |ui| {
                    if row_action_button(ui, "Обратная связь", APPLE_BLUE) {
                        runner::open_url(TELEGRAM_URL);
                    }
                    if telegram_pill_button(ui) {
                        runner::open_url(TELEGRAM_URL);
                    }
                },
            );
        });

        ui.add_space(14.0);

        // 2. Diagnostic debug.log
        group_header(ui, "Диагностика и debug.log");
        ui.add_space(5.0);
        settings_group(ui, |ui| {
            let mut log_enabled = self.lcfg.debug_log_enabled;
            setting_row(
                ui,
                "Вести диагностический журнал (debug.log)",
                Some("Очищается при каждом запуске; фиксирует ошибки, железо и вывод игры"),
                false,
                |ui| {
                    if apple_switch(ui, &mut log_enabled) {
                        self.lcfg.debug_log_enabled = log_enabled;
                        self.logger.set_enabled(log_enabled, APP_VERSION);
                        if log_enabled {
                            self.logger.log_hardware(
                                &self.hw,
                                &self.cache,
                                self.install.as_ref().map(|i| i.game_dir.as_path()),
                            );
                        }
                        let _ = self.lcfg.save();
                        self.notify(
                            if log_enabled {
                                "Запись debug.log включена и сохранена"
                            } else {
                                "Запись debug.log отключена и сохранена"
                            },
                            INK_PRIMARY,
                        );
                    }
                },
            );

            let log_path = self.logger.path();
            let log_path_str = log_path.display().to_string();
            setting_row(ui, "Файл журнала", Some(&log_path_str), true, |ui| {
                if let Some(parent) = log_path.parent()
                    && row_action_button(ui, "Папка", INK_SECONDARY)
                {
                    runner::open_in_explorer(parent);
                }
                if log_path.is_file() && row_action_button(ui, "Открыть debug.log", INK_PRIMARY) {
                    runner::open_in_explorer(&log_path);
                }
            });
        });

        ui.add_space(14.0);

        // 3. Over-the-Air GitHub Updater + polished Beta Pill
        ui.horizontal(|ui| {
            group_header(ui, "Обновление по воздуху (OTA)");
            ui.add_space(6.0);
            beta_badge_with_popover(ui, "settings_ota_beta");
        });
        ui.add_space(5.0);
        let ota = self.updater.snapshot();
        settings_group(ui, |ui| {
            let (dot_col, status_title) = match ota.phase {
                UpdatePhase::Idle => (INK_MUTED, "Автообновление с GitHub на лету".to_owned()),
                UpdatePhase::Checking => (APPLE_AMBER, "Проверка актуальной версии на GitHub...".to_owned()),
                UpdatePhase::UpToDate => (APPLE_GREEN, format!("Установлена актуальная версия (v{APP_VERSION})")),
                UpdatePhase::Available => {
                    let ver = ota.available.as_ref().map_or("новая", |a| a.version.as_str());
                    (APPLE_GREEN, format!("Доступна новая версия: v{ver}"))
                }
                UpdatePhase::Downloading => (APPLE_BLUE, ota.message.clone()),
                UpdatePhase::ApplyingRestart => (APPLE_GREEN, "Установка обновления и перезапуск...".to_owned()),
                UpdatePhase::Failed => (APPLE_AMBER, ota.message.clone()),
            };
            let busy = matches!(ota.phase, UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::ApplyingRestart);
            let sub_info = if ota.message.trim().is_empty() {
                format!("Текущая сборка: v{APP_VERSION} · загрузка релизов и контроль версий напрямую с GitHub")
            } else {
                format!("Текущая сборка: v{APP_VERSION} · {}", ota.message)
            };

            setting_row(ui, &status_title, Some(&sub_info), false, |ui| {
                status_dot(ui, dot_col, match ota.phase {
                    UpdatePhase::UpToDate => "Актуально",
                    UpdatePhase::Available => "Готово",
                    UpdatePhase::Checking | UpdatePhase::Downloading => "Работает",
                    UpdatePhase::ApplyingRestart => "Перезапуск",
                    UpdatePhase::Failed => "Статус",
                    UpdatePhase::Idle => "Ожидание",
                });
                if ota.phase == UpdatePhase::Available && !busy && row_action_button(ui, "Скачать и установить", APPLE_GREEN) {
                    self.updater.download_and_install_async(self.logger.clone());
                }
                if !busy && row_action_button(ui, "Проверить", INK_PRIMARY) {
                    self.updater.check_async(
                        self.lcfg.ota_channel,
                        self.install.as_ref().map(|i| i.game_dir.clone()),
                        self.logger.clone(),
                        false,
                    );
                }
            });

            self.render_kernel_ota_row(ui, true);

            setting_row(
                ui,
                "Канал обновлений",
                Some("Стабильные — только релизы; Beta — ранние тестовые сборки и исправления"),
                true,
                |ui| {
                    if segmented_control(
                        ui,
                        &mut self.lcfg.ota_channel,
                        &[(OtaChannel::Stable, "Stable"), (OtaChannel::Beta, "Beta")],
                    ) {
                        let _ = self.lcfg.save();
                        self.updater.check_async(
                            self.lcfg.ota_channel,
                            self.install.as_ref().map(|i| i.game_dir.clone()),
                            self.logger.clone(),
                            false,
                        );
                    }
                },
            );

            if let Some(ref dev_notice) = ota.developer_notice
                && !dev_notice.trim().is_empty()
            {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    status_dot_wrapped(ui, APPLE_AMBER, &format!("Сообщение разработчика: {dev_notice}"));
                });
            }

            if ota.phase == UpdatePhase::Available
                && let Some(ref upd) = ota.available
            {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    let mb = (upd.asset_size as f64) / (1024.0 * 1024.0);
                    let pre_tag = if upd.is_prerelease { " [Beta]" } else { "" };
                    let sha_tag = match upd.expected_sha256.as_deref() {
                        Some(h) if h.len() >= 12 => format!(" · SHA-256 {}…", &h[..12]),
                        _ => " · проверка PE-заголовка".to_owned(),
                    };
                    ui.label(
                        RichText::new(format!("Пакет{pre_tag}: {} ({mb:.1} МБ){sha_tag}", upd.asset_name))
                            .monospace()
                            .size(11.5)
                            .color(INK_PRIMARY),
                    );
                    if !upd.notes.trim().is_empty() {
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(upd.notes.trim())
                                    .size(12.0)
                                    .color(INK_SECONDARY),
                            )
                            .wrap(),
                        );
                    }
                });
            }
        });

        ui.add_space(14.0);

        // 4. Integrity Check & SHA-256 Trust Passport
        let pal = theme::palette();
        group_header(ui, "Безопасность и целостность (SHA-256)");
        ui.add_space(5.0);
        let core_ok = self.integrity.core_ready();
        let integrity_sub = format!(
            "RPF-архивы: {}/{} · D3D12: {} · локальный SHA-256 без отправки в сеть",
            self.integrity.rpf_present,
            self.integrity.rpf_total,
            if self.integrity.has_d3d12 { "OK" } else { "нет" },
        );
        settings_group(ui, |ui| {
            setting_row(
                ui,
                if core_ok {
                    "Ключевые файлы игры и ядра проверены"
                } else {
                    "Не все файлы игры или ядра найдены"
                },
                Some(&integrity_sub),
                false,
                |ui| {
                    if row_action_button(ui, "Проверить", INK_SECONDARY) {
                        self.integrity = verify_installation_integrity(
                            self.install.as_ref(),
                            &self.engine_kind,
                            false,
                        );
                        self.notify("Быстрая проверка целостности выполнена", APPLE_GREEN);
                    }
                    if row_action_button(ui, "Хэш игры", INK_PRIMARY) {
                        self.integrity = verify_installation_integrity(
                            self.install.as_ref(),
                            &self.engine_kind,
                            true,
                        );
                        self.notify("SHA-256 всех бинарников и game_scarlett_master.exe подсчитан", APPLE_GREEN);
                    }
                    if row_action_button(ui, "SHA-256 паспорт", pal.accent) {
                        let passport = self.integrity.format_passport(APP_VERSION);
                        ui.ctx().copy_text(passport);
                        self.notify("SHA-256 паспорт скопирован в буфер обмена", APPLE_GREEN);
                    }
                },
            );

            inset_hairline(ui);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if let Some(ref lhash) = self.integrity.launcher_sha256 {
                    let mb = self.integrity.launcher_bytes as f64 / (1024.0 * 1024.0);
                    status_dot_wrapped(
                        ui,
                        APPLE_GREEN,
                        &format!("LauncherGTAVI.exe ({mb:.2} МБ) · sha256:{}", &lhash[..16.min(lhash.len())]),
                    );
                }
                for entry in &self.integrity.entries {
                    let col = if entry.exists { APPLE_GREEN } else { APPLE_RED };
                    let text = if !entry.exists {
                        format!("{} · отсутствует", entry.role)
                    } else if let Some(ref h) = entry.sha256 {
                        let mb = entry.size_bytes as f64 / (1024.0 * 1024.0);
                        format!("{} ({mb:.1} МБ) · sha256:{}", entry.role, &h[..16.min(h.len())])
                    } else {
                        let mb = entry.size_bytes as f64 / (1024.0 * 1024.0);
                        format!("{} ({mb:.1} МБ) · файл на месте (нажмите «Хэш игры»)", entry.role)
                    };
                    status_dot_wrapped(ui, col, &text);
                }
            });
        });

        ui.add_space(14.0);

        // 5. Expert Mode Activation & 5-Second Warning Gate
        group_header(ui, "Режим эксперта и экспериментальные возможности");
        ui.add_space(5.0);
        let expert_active = self.lcfg.expert_mode;
        settings_group(ui, |ui| {
            setting_row_tagged(
                ui,
                "Режим эксперта (полный контроль)",
                Some((if expert_active { "Активен" } else { "Скрыт" }, if expert_active { APPLE_AMBER } else { INK_MUTED })),
                Some("Открывает вкладку «Экспериментально»: тонкие флаги ядра, HDR, оверлей F3, DRED и интеграцию CptnTrainer"),
                false,
                |ui| {
                    if expert_active {
                        if row_action_button(ui, "Отключить", INK_SECONDARY) {
                            self.lcfg.expert_mode = false;
                            if self.tab == Tab::Experimental {
                                self.tab = Tab::Settings;
                            }
                            let _ = self.lcfg.save();
                            self.notify("Режим эксперта отключён", INK_PRIMARY);
                        }
                        if row_action_button(ui, "Открыть вкладку", APPLE_AMBER) {
                            self.tab = Tab::Experimental;
                        }
                    } else if row_action_button(ui, "Включить режим эксперта...", APPLE_AMBER) {
                        self.expert_gate_started = Some(Instant::now());
                    }
                },
            );
        });

        ui.add_space(14.0);

        // 6. Quick links to Appearance Studio, F.A.Q and Onboarding Wizard
        group_header(ui, "Оформление и быстрый старт");
        ui.add_space(5.0);
        settings_group(ui, |ui| {
            setting_row(
                ui,
                "Темы, RGB-палитра, обои и эффекты",
                Some("Настройка системной/светлой/тёмной темы, своего RGB-акцента и арт-обоев"),
                false,
                |ui| {
                    if row_action_button(ui, "Открыть «Темы и вид»", pal.accent) {
                        self.tab = Tab::Appearance;
                    }
                },
            );
            setting_row(
                ui,
                "Мастер первоначальной настройки",
                Some("Повторно открыть 3-шаговую настройку темы, папки игры и управления"),
                true,
                |ui| {
                    if row_action_button(ui, "Запустить мастер", pal.ink_primary) {
                        self.onboarding_step = 0;
                        self.show_onboarding = true;
                    }
                },
            );
            setting_row(
                ui,
                "Справочник (F.A.Q)",
                Some("Подробная справка обо всём функционале лаунчера и решении частых ошибок"),
                true,
                |ui| {
                    if row_action_button(ui, "Открыть F.A.Q", pal.ink_secondary) {
                        self.tab = Tab::Faq;
                    }
                },
            );
        });
    }

    fn render_beta_disclaimer_modal(&mut self, ctx: &egui::Context) {
        let pal = theme::palette();
        let modal_id = ctx.viewport_id().0.with("beta_disclaimer_gate");
        let _modal = egui::Modal::new(modal_id)
            .area(egui::Modal::default_area(modal_id).fade_in(false))
            .backdrop_color(Color32::from_rgba_unmultiplied(8, 8, 10, 225))
            .frame(
                egui::Frame::new()
                    .fill(pal.bg_surface)
                    .stroke(Stroke::new(1.0, pal.hairline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ctx, |ui| {
                ui.set_width(468.0);
                ui.horizontal(|ui| {
                    paint_app_emblem(ui, 44.0);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Предупреждение о Beta-версии")
                                    .family(display_family())
                                    .size(19.0)
                                    .color(pal.ink_primary),
                            );
                            ui.add_space(6.0);
                            beta_badge_with_popover(ui, "gate_beta");
                        });
                        ui.label(
                            RichText::new(format!("Extreme Launcher (LauncherGTAVI - by @lirika) · v{APP_VERSION}"))
                                .size(12.0)
                                .color(pal.ink_muted),
                        );
                    });
                });

                ui.add_space(14.0);
                hairline(ui);
                ui.add_space(14.0);

                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Это Beta-версия лаунчера: часть функций (оптимизации под разные конфигурации, пересчёт настроек и OTA-обновления) находится в активной доработке и может работать некорректно.\n\nВы согласны продолжить на свой страх и риск?",
                        )
                        .size(13.0)
                        .color(pal.ink_secondary),
                    )
                    .wrap(),
                );

                ui.add_space(14.0);
                if apple_radio_row(
                    ui,
                    self.beta_choice == BetaAgreementChoice::Accepted,
                    "Да, я осознаю, что это Beta-версия",
                    "Разблокирует кнопку «Продолжить» и функции лаунчера",
                    true,
                )
                .clicked()
                {
                    self.beta_choice = BetaAgreementChoice::Accepted;
                }

                ui.add_space(8.0);
                if apple_radio_row(
                    ui,
                    self.beta_choice == BetaAgreementChoice::Declined,
                    "Я не согласен с этим",
                    "Кнопка продолжения останется неактивной — доступен только выход",
                    false,
                )
                .clicked()
                {
                    self.beta_choice = BetaAgreementChoice::Declined;
                }

                ui.add_space(10.0);
                let (hint_col, hint_txt) = match self.beta_choice {
                    BetaAgreementChoice::Unselected => (pal.ink_muted, "Выберите один из вариантов выше для активации кнопки «Продолжить»."),
                    BetaAgreementChoice::Declined => (pal.red, "Вы не согласились с условиями Beta-версии — продолжить нельзя."),
                    BetaAgreementChoice::Accepted => (pal.green, "Согласие выбрано. Можно перейти к работе с лаунчером."),
                };
                ui.label(RichText::new(hint_txt).size(11.5).color(hint_col));

                ui.add_space(18.0);
                hairline(ui);
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    let exit_btn = ui.add(
                        egui::Button::new(RichText::new("Выйти").family(bold_family()).size(13.5).color(pal.ink_primary))
                            .fill(pal.bg_btn_inactive)
                            .stroke(Stroke::new(1.0, pal.hairline_strong))
                            .corner_radius(CornerRadius::same(9))
                            .min_size(vec2(108.0, 34.0)),
                    );
                    if exit_btn.clicked() {
                        self.logger.info("Пользователь нажал «Выйти» на экране предупреждения Beta-версии");
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_go = self.beta_choice.can_continue();
                        if apple_cta_button(ui, "Продолжить", vec2(146.0, 34.0), can_go).clicked() && can_go {
                            self.logger.info("Пользователь принял условия Beta-версии и открыл лаунчер");
                            self.show_beta_gate = false;
                        }
                    });
                });
            });
    }

    fn render_expert_gate_modal(&mut self, ctx: &egui::Context) {
        let Some(started) = self.expert_gate_started else {
            return;
        };
        let secs_left = expert_countdown_remaining(started.elapsed().as_secs_f32());
        if secs_left > 0 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let pal = theme::palette();
        let modal_id = ctx.viewport_id().0.with("expert_mode_gate");
        let _modal = egui::Modal::new(modal_id)
            .area(egui::Modal::default_area(modal_id).fade_in(false))
            .backdrop_color(Color32::from_rgba_unmultiplied(8, 8, 10, 225))
            .frame(
                egui::Frame::new()
                    .fill(pal.bg_surface)
                    .stroke(Stroke::new(1.2, APPLE_AMBER))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(26)),
            )
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.label(
                    RichText::new("ВНИМАНИЕ · РЕЖИМ ЭКСПЕРТА")
                        .size(11.0)
                        .color(pal.amber),
                );
                ui.label(
                    RichText::new("Полный контроль и экспериментальные функции")
                        .family(display_family())
                        .size(21.0)
                        .color(pal.ink_primary),
                );

                ui.add_space(12.0);
                hairline(ui);
                ui.add_space(12.0);

                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Режим эксперта открывает вкладку «Экспериментально» с прямым управлением флагами \
                             рендера (HDR, Shadow Lift, MIP Bias, MFG Unlocker, D3D12 DRED, ручные лимиты VRAM), \
                             произвольными переменными DARNER_* и подключением внешнего трейнера CptnTrainer.\n\n\
                             Эти параметры требуют навыков и понимания работы ядра. Неверные настройки или сторонние инъекции \
                             могут вызвать вылеты, искажение графики, повреждение кэша или ложные срабатывания антивируса. \
                             Разработчик лаунчера НЕ несёт ответственности за последствия ваших действий.",
                        )
                        .size(13.0)
                        .color(pal.ink_secondary),
                    )
                    .wrap(),
                );

                ui.add_space(16.0);
                hairline(ui);
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Отмена").family(bold_family()).size(13.0).color(pal.ink_primary))
                                .fill(pal.bg_btn_inactive)
                                .stroke(Stroke::new(1.0, pal.hairline_strong))
                                .corner_radius(CornerRadius::same(9))
                                .min_size(vec2(108.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.expert_gate_started = None;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let unlocked = secs_left == 0;
                        let btn_text = if unlocked {
                            "Продолжить".to_owned()
                        } else {
                            format!("Продолжить ({secs_left} с)")
                        };
                        if apple_cta_button(ui, &btn_text, vec2(174.0, 34.0), unlocked).clicked() && unlocked {
                            self.lcfg.expert_mode = true;
                            let _ = self.lcfg.save();
                            self.expert_gate_started = None;
                            self.tab = Tab::Experimental;
                            self.logger.info("Пользователь подтвердил предупреждение и включил «Режим эксперта»");
                            self.notify("Режим эксперта активирован · открыта вкладка «Экспериментально»", APPLE_AMBER);
                        }
                    });
                });
            });
    }
}

fn expert_countdown_remaining(elapsed_secs: f32) -> u32 {
    if elapsed_secs >= 5.0 {
        0
    } else {
        (5.0 - elapsed_secs.max(0.0)).ceil() as u32
    }
}

fn sync_or_migrate_darner_settings(
    lcfg: &mut LauncherConfig,
    darner: &mut DarnerSettings,
    install: Option<&DetectedInstallation>,
    hw: &HardwareSnapshot,
    logger: &DebugLogger,
) {
    if !lcfg.auto_sync_settings {
        return;
    }
    let Some(inst) = install else {
        return;
    };
    if !inst.settings_txt.is_file() {
        let preset = ProfilePreset::from_id(&lcfg.selected_profile);
        if preset == ProfilePreset::Auto {
            let _ = darner.apply_individual_optimization(hw);
        } else {
            let _ = darner.apply_preset_for_hardware(preset, hw);
        }
        lcfg.config_schema_version = CURRENT_CONFIG_SCHEMA;
        let _ = darner.save_to_file(&inst.settings_txt);
        let _ = darner.save_extreme_settings_ini(&inst.extreme_settings_ini);
        let _ = lcfg.save();
    } else if lcfg.config_schema_version < CURRENT_CONFIG_SCHEMA {
        darner.migrate_from_older_schema(hw, &lcfg.selected_profile);
        let _ = darner.enforce_profile_hardware_safety(hw, &lcfg.selected_profile);
        lcfg.config_schema_version = CURRENT_CONFIG_SCHEMA;
        let _ = darner.save_to_file(&inst.settings_txt);
        let _ = darner.save_extreme_settings_ini(&inst.extreme_settings_ini);
        let _ = lcfg.save();
        logger.info(&format!(
            "Выполнена авто-миграция конфига до схемы v{} (WAIT_RESIDENT={}, BAR={} МБ, tex={}, FG={})",
            CURRENT_CONFIG_SCHEMA,
            darner.wait_resident,
            darner.windows_bar_mb.map_or_else(|| "auto".to_owned(), |v| v.to_string()),
            if darner.texture_quality.is_empty() { "full" } else { &darner.texture_quality },
            darner.framegen
        ));
    } else if darner.enforce_profile_hardware_safety(hw, &lcfg.selected_profile) {
        let _ = darner.save_to_file(&inst.settings_txt);
        let _ = darner.save_extreme_settings_ini(&inst.extreme_settings_ini);
        logger.info(&format!(
            "Профиль «{}» скорректирован под безопасный VRAM (tex={}, FG={})",
            lcfg.selected_profile,
            if darner.texture_quality.is_empty() { "full" } else { &darner.texture_quality },
            darner.framegen
        ));
    }
}

fn preset_card_copy(preset: ProfilePreset) -> (&'static str, &'static str, &'static str) {
    match preset {
        ProfilePreset::Auto => ("Auto", "Рекомендуется", "Подбор под ваш ПК"),
        ProfilePreset::Low => ("Low", "Макс. FPS", "540p · DLSS Perf · Low Tex"),
        ProfilePreset::Medium => ("Medium", "Баланс 60+", "720p · DLSS Quality · Half Tex"),
        ProfilePreset::High => ("High", "1080→1440", "Series X · DLSS Quality · Med Tex"),
        ProfilePreset::Ultra => ("Ultra", "Качество", "Series X 1440p · Full Tex"),
        ProfilePreset::MaxFps => ("MaxFPS", "Макс. скорость", "540p · DLSS Perf · Авто FG"),
    }
}

fn shorten_cpu(brand: &str) -> String {
    brand
        .replace("14th Gen Intel(R) Core(TM) ", "")
        .replace("13th Gen Intel(R) Core(TM) ", "")
        .replace("12th Gen Intel(R) Core(TM) ", "")
        .replace("Intel(R) Core(TM) ", "")
        .replace("with Radeon Graphics", "")
        .replace("Processor", "")
        .trim()
        .to_owned()
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| format!("{e}"))?;
    writer.write_image_data(img.as_raw()).map_err(|e| format!("{e}"))
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut start_tab = Tab::Home;
    let mut start_tools_subtab = ToolsSubTab::CacheOptimize;
    let mut show_about = false;
    let mut capture_disclaimer = false;
    let mut capture_onboarding = false;
    let mut capture_expert_gate = false;
    let mut capture_bg = None;
    let mut capture_out = None;
    if let Some(pos) = args.iter().position(|a| a == "--capture-tab")
        && let (Some(tab_arg), Some(path_arg)) = (args.get(pos + 1), args.get(pos + 2))
    {
        start_tab = match tab_arg.as_str() {
            "engine" => Tab::Engine,
            "xml" => Tab::GraphicsXml,
            "controls" => Tab::Controls,
            "shaders" => Tab::ShadersTools,
            "mods" | "addons" => {
                start_tools_subtab = ToolsSubTab::ModsAddons;
                Tab::ShadersTools
            }
            "logs" => Tab::LogsDiag,
            "appearance" => Tab::Appearance,
            "faq" => Tab::Faq,
            "experimental" | "expert" => Tab::Experimental,
            "settings" => Tab::Settings,
            _ => Tab::Home,
        };
        capture_out = Some(PathBuf::from(path_arg));
    } else if let Some(pos) = args.iter().position(|a| a == "--capture-about")
        && let Some(path_arg) = args.get(pos + 1)
    {
        show_about = true;
        capture_out = Some(PathBuf::from(path_arg));
    } else if let Some(pos) = args.iter().position(|a| a == "--capture-disclaimer")
        && let Some(path_arg) = args.get(pos + 1)
    {
        capture_disclaimer = true;
        capture_out = Some(PathBuf::from(path_arg));
    } else if let Some(pos) = args.iter().position(|a| a == "--capture-onboarding")
        && let Some(path_arg) = args.get(pos + 1)
    {
        capture_onboarding = true;
        capture_out = Some(PathBuf::from(path_arg));
    } else if let Some(pos) = args.iter().position(|a| a == "--capture-expert-gate")
        && let Some(path_arg) = args.get(pos + 1)
    {
        capture_expert_gate = true;
        capture_out = Some(PathBuf::from(path_arg));
    } else if let Some(pos) = args.iter().position(|a| a == "--capture-bg")
        && let (Some(bg_arg), Some(path_arg)) = (args.get(pos + 1), args.get(pos + 2))
    {
        capture_bg = Some(PathBuf::from(bg_arg));
        capture_out = Some(PathBuf::from(path_arg));
    }

    let show_beta_gate = capture_out.is_none() || capture_disclaimer;
    let icon = Arc::new(theme::build_app_icon());
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LauncherGTAVI - by @lirika")
            .with_inner_size([1240.0, 840.0])
            .with_min_inner_size([960.0, 660.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "LauncherGTAVI - by @lirika",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(LauncherApp::new(
                cc,
                start_tab,
                start_tools_subtab,
                show_about,
                show_beta_gate,
                capture_onboarding,
                capture_expert_gate,
                capture_bg,
                capture_out,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::{BetaAgreementChoice, expert_countdown_remaining};

    #[test]
    fn beta_agreement_requires_explicit_acceptance() {
        assert!(!BetaAgreementChoice::Unselected.can_continue());
        assert!(!BetaAgreementChoice::Declined.can_continue());
        assert!(BetaAgreementChoice::Accepted.can_continue());
    }

    #[test]
    fn expert_mode_countdown_requires_five_full_seconds() {
        assert_eq!(expert_countdown_remaining(0.0), 5);
        assert_eq!(expert_countdown_remaining(1.2), 4);
        assert_eq!(expert_countdown_remaining(4.9), 1);
        assert_eq!(expert_countdown_remaining(5.0), 0);
        assert_eq!(expert_countdown_remaining(8.5), 0);
    }
}
