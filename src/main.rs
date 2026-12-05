#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod config;
mod debug_log;
mod detect;
mod hardware;
mod logs;
mod optimizers;
mod runner;
mod theme;
mod updater;
mod xml_settings;

use bindings::{BindingsProfile, capture_egui_input};
use config::{CalibrationResult, DarnerSettings, ProfilePreset};
use debug_log::DebugLogger;
use detect::{
    CURRENT_CONFIG_SCHEMA, CacheStats, DetectedInstallation, EngineKind, LauncherConfig,
    SharedSmartScan, auto_detect_game_dir, collect_cache_stats, darner_home,
    inspect_installation, validate_game_dir,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, pos2, vec2};
use hardware::{GpuVendor, HardwareMonitor, HardwareSnapshot};
use logs::{LogAnalysis, LogEntry, analyze_log, list_logs};
use optimizers::{OptimizerAction, build_optimizer_command, materialize_optimizers};
use runner::SharedConsole;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use theme::{
    APPLE_AMBER, APPLE_BLUE, APPLE_GREEN, APPLE_RED, BG_BASE, BG_ELEVATED, BG_RAIL, BG_RECESSED,
    BG_SURFACE, HAIRLINE, HAIRLINE_STRONG, INK_MUTED, INK_PRIMARY, INK_SECONDARY,
    apple_cta_button, apple_danger_button, apple_radio_row, apple_slider_f32, apple_slider_u32,
    apple_switch, beta_badge_with_popover, bold_family, card_fill, display_family, fps_sparkline,
    group_header, hairline, inset_hairline, kpi_metric, load_background_texture, page_title,
    paint_app_emblem, paint_background_cover, paint_sidebar_glyph, row_action_button,
    segmented_control, segmented_str, setting_row, setting_row_tagged, settings_group, status_dot,
    telegram_pill_button,
};
use updater::{APP_VERSION, SharedUpdater, UpdatePhase};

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
    Settings,
}

impl Tab {
    const ALL: [(Self, &str); 7] = [
        (Self::Home, "Обзор и запуск"),
        (Self::Engine, "ExtremeUtility"),
        (Self::GraphicsXml, "Графика (XML)"),
        (Self::Controls, "Управление"),
        (Self::ShadersTools, "Оптимизация и кэш"),
        (Self::LogsDiag, "Журналы и FPS"),
        (Self::Settings, "Настройки"),
    ];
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

struct LauncherApp {
    tab: Tab,
    engine_subtab: EngineSubTab,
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
    last_refresh: Instant,
    console: SharedConsole,
    task_was_running: bool,
    last_task_was_game: bool,
    game_session_started_at: Option<SystemTime>,
    logger: DebugLogger,
    updater: SharedUpdater,
    ota_exit_triggered: bool,
    scanner: SharedSmartScan,
    scan_handled: bool,
    discovered_installs: Vec<DetectedInstallation>,
    show_console: bool,
    show_about: bool,
    show_beta_gate: bool,
    beta_choice: BetaAgreementChoice,
    bg_texture: Option<egui::TextureHandle>,
    last_opt_summary: Option<String>,
    status_toast: Option<(String, Color32, Instant)>,
    rebinding_idx: Option<usize>,
    confirm_clear_shaders: bool,
    log_entries: Vec<LogEntry>,
    selected_log_idx: usize,
    log_analysis: Option<LogAnalysis>,
    log_filter: String,
    capture_out: Option<PathBuf>,
    capture_frames: u32,
}

impl LauncherApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start_tab: Tab,
        show_about: bool,
        show_beta_gate: bool,
        capture_bg: Option<PathBuf>,
        capture_out: Option<PathBuf>,
    ) -> Self {
        theme::setup_theme(&cc.egui_ctx);

        let mut lcfg = LauncherConfig::load();
        if let Some(bg_override) = capture_bg {
            lcfg.background_image = Some(bg_override);
        }
        let log_path = debug_log::resolve_debug_log_path();
        let logger = DebugLogger::init(log_path, lcfg.debug_log_enabled, APP_VERSION);

        let engine_kind = match lcfg.preferred_engine.as_deref() {
            Some("victory") => EngineKind::Victory,
            _ => EngineKind::Darner,
        };
        let detected = auto_detect_game_dir(lcfg.game_dir.as_deref());
        let install = detected.as_deref().map(inspect_installation);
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
        let bindings = install
            .as_ref()
            .map(|i| BindingsProfile::load_from_file(&i.bindings_ini))
            .unwrap_or_default();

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
        }
        let cache = collect_cache_stats(install.as_ref());
        logger.log_hardware(&hw, &cache, install.as_ref().map(|i| i.game_dir.as_path()));

        let updater = SharedUpdater::default();
        if capture_out.is_none() {
            updater.check_async(logger.clone(), true);
        }

        let log_entries = list_logs(&darner_home().join("logs"));
        let log_analysis = log_entries.first().and_then(|e| analyze_log(&e.path).ok());
        let bg_texture = lcfg
            .background_image
            .as_deref()
            .and_then(|p| load_background_texture(&cc.egui_ctx, p).ok());

        Self {
            tab: start_tab,
            engine_subtab: EngineSubTab::Render,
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
            last_refresh: Instant::now(),
            console: SharedConsole::with_logger(logger.clone()),
            task_was_running: false,
            last_task_was_game: false,
            game_session_started_at: None,
            logger,
            updater,
            ota_exit_triggered: false,
            scanner: SharedSmartScan::default(),
            scan_handled: true,
            discovered_installs: Vec::new(),
            show_console: false,
            show_about,
            show_beta_gate,
            beta_choice: BetaAgreementChoice::Unselected,
            bg_texture,
            last_opt_summary: None,
            status_toast: None,
            rebinding_idx: None,
            confirm_clear_shaders: false,
            log_entries,
            selected_log_idx: 0,
            log_analysis,
            log_filter: String::new(),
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
            let _ = self.lcfg.save();
            self.notify("Путь к игре сохранён", APPLE_GREEN);
        } else {
            self.notify("В папке нет game_scarlett_master.exe или ExtremeUtility.exe", APPLE_AMBER);
        }
        self.darner = DarnerSettings::load_from_file(&inst.settings_txt);
        self.xml = GameXmlSettings::load_from_paths(&inst.game_xml_darner, &inst.game_xml_victory);
        self.bindings = BindingsProfile::load_from_file(&inst.bindings_ini);
        self.install = Some(inst);
        self.refresh_stats();
        sync_or_migrate_darner_settings(
            &mut self.lcfg,
            &mut self.darner,
            self.install.as_ref(),
            &self.hw,
            &self.logger,
        );
    }

    fn refresh_stats(&mut self) {
        self.hw = self.hw_mon.sample(self.install.as_ref().map(|i| i.game_dir.as_path()));
        self.cache = collect_cache_stats(self.install.as_ref());
        self.log_entries = list_logs(&darner_home().join("logs"));
        if !self.xml.loaded
            && let Some(ref inst) = self.install
            && (inst.game_xml_darner.is_file() || inst.game_xml_victory.is_file())
        {
            self.xml = GameXmlSettings::load_from_paths(&inst.game_xml_darner, &inst.game_xml_victory);
        }
        self.last_refresh = Instant::now();
    }

    fn save_all_configs(&mut self) -> Result<(), String> {
        let Some(ref inst) = self.install else {
            return Err("Сначала укажите папку с игрой".into());
        };
        self.darner.save_to_file(&inst.settings_txt)?;
        self.bindings.save_to_file(&inst.bindings_ini)?;
        let _ = self.xml.save_to_paths(&inst.game_xml_darner, &inst.game_xml_victory)?;
        self.lcfg.preferred_engine = Some(match self.engine_kind {
            EngineKind::Darner => "darner".into(),
            EngineKind::Victory => "victory".into(),
        });
        self.lcfg.save()?;
        Ok(())
    }

    fn launch_game(&mut self) {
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

        if self.lcfg.auto_sync_settings
            && let Err(e) = self.save_all_configs()
        {
            self.notify(format!("Не удалось сохранить настройки: {e}"), APPLE_RED);
            return;
        }
        let is_darner = engine_exe
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("darner.exe") || n.eq_ignore_ascii_case("extremeutility.exe"));
        let args = self.darner.build_play_args(is_darner);
        self.last_task_was_game = true;
        self.game_session_started_at = Some(SystemTime::now());
        self.show_console = true;
        runner::spawn_game_session(
            self.console.clone(),
            engine_exe,
            game_dir,
            args,
            opt_dir,
            self.lcfg.deep_optimize_session,
        );
        self.notify("Сессия запускается", APPLE_GREEN);
    }

    fn run_darner_cli(&mut self, title: &str, args: Vec<String>) {
        let Some(ref inst) = self.install else {
            self.notify("Сначала укажите папку игры", APPLE_RED);
            return;
        };
        let Some(exe) = inst.darner_exe.clone() else {
            self.notify("В папке игры отсутствует ExtremeUtility.exe / darner.exe", APPLE_RED);
            return;
        };
        self.last_task_was_game = false;
        self.show_console = true;
        let safe_jobs = if self.hw.ram_total_gb > 0.0 && self.hw.ram_total_gb <= 16.5 {
            self.hw.logical_threads.clamp(2, 4)
        } else {
            self.hw.logical_threads.max(2)
        };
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
        let started_at = self.game_session_started_at.take();
        self.last_task_was_game = false;
        self.refresh_stats();

        if !was_game || !self.lcfg.auto_calibrate_after_session {
            return;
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
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.last_refresh.elapsed() >= Duration::from_secs(2) {
            self.refresh_stats();
        }
        let now_running = self.console.is_running();
        if self.task_was_running && !now_running {
            self.on_task_finished();
        }
        self.task_was_running = now_running;
        if now_running || self.scanner.is_scanning() || self.rebinding_idx.is_some() || self.updater.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(80));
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

        let has_bg = self.bg_texture.is_some();
        let panel_fill = if has_bg { Color32::TRANSPARENT } else { BG_BASE };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(32, 26)))
            .show(ui, |ui| {
                if let Some(ref tex) = self.bg_texture {
                    let full_rect = ui.max_rect().expand2(vec2(32.0, 26.0));
                    paint_background_cover(ui.painter(), full_rect, tex, self.lcfg.background_dim);
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let avail_w = ui.available_width();
                    let max_w = 820.0_f32.min(avail_w);
                    let side_pad = ((avail_w - max_w) * 0.5).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(side_pad);
                        ui.allocate_ui_with_layout(
                            vec2(max_w, 0.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                // Persistent Apple-style utility strip visible on EVERY tab: GPU/CPU + Telegram + О нас
                                ui.horizontal(|ui| {
                                    let gpu_txt = if self.hw.gpu_vram_gb > 0.1 {
                                        format!("{} ({:.0} ГБ)", self.hw.gpu_name, self.hw.gpu_vram_gb)
                                    } else {
                                        self.hw.gpu_name.clone()
                                    };
                                    ui.label(
                                        RichText::new(format!("{}  ·  {}", gpu_txt, shorten_cpu(&self.hw.cpu_brand)))
                                            .size(11.5)
                                            .color(INK_MUTED),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if row_action_button(ui, "О нас", INK_PRIMARY) {
                                            self.show_about = true;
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
                                        .fill(Color32::from_rgba_unmultiplied(48, 209, 88, 22))
                                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(48, 209, 88, 95)))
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
                                                    if upd.force_recommended { APPLE_AMBER } else { APPLE_GREEN },
                                                    &msg,
                                                );
                                                ui.add_space(4.0);
                                                beta_badge_with_popover(ui, "top_ota_beta");
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if row_action_button(ui, "Установить", APPLE_GREEN) {
                                                        self.updater.download_and_install_async(self.logger.clone());
                                                    }
                                                    if row_action_button(ui, "Подробнее", INK_PRIMARY) {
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
                                        .fill(BG_SURFACE)
                                        .stroke(Stroke::new(1.0, HAIRLINE))
                                        .corner_radius(CornerRadius::same(9))
                                        .inner_margin(egui::Margin::symmetric(14, 8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            status_dot(ui, color, msg);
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
                                    Tab::Settings => self.ui_settings(ui),
                                }
                            },
                        );
                    });
                });
            });

        if self.show_beta_gate {
            self.render_beta_disclaimer_modal(&ctx);
        } else if self.show_about {
            self.render_about_modal(&ctx);
        }
    }
}

impl LauncherApp {
    fn render_sidebar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(226.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_RAIL)
                    .stroke(Stroke::new(1.0, HAIRLINE))
                    .inner_margin(egui::Margin::symmetric(14, 20)),
            )
            .show(root_ui, |ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("Extreme Launcher").family(display_family()).size(20.0).color(INK_PRIMARY));
                ui.label(RichText::new("made by @uslirika").size(11.5).color(INK_MUTED));
                ui.add_space(18.0);

                for (idx, (tab, title)) in Tab::ALL.iter().enumerate() {
                    let selected = self.tab == *tab;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), egui::Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, 8.0, BG_ELEVATED);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(33, 33, 38));
                    }
                    let fg = if selected || resp.hovered() { INK_PRIMARY } else { INK_SECONDARY };
                    let icon_rect = egui::Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - 8.0), vec2(16.0, 16.0));
                    paint_sidebar_glyph(ui.painter(), icon_rect, idx, fg);

                    let font = if selected {
                        egui::FontId::new(13.0, bold_family())
                    } else {
                        egui::FontId::proportional(13.0)
                    };
                    ui.painter().text(
                        pos2(rect.left() + 34.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        title,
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
                            egui::Button::new(RichText::new("Сохранить конфиги").size(12.5).color(INK_PRIMARY))
                                .fill(Color32::from_rgb(38, 38, 43))
                                .stroke(Stroke::new(1.0, HAIRLINE))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(ui.available_width(), 31.0)),
                        )
                        .clicked()
                    {
                        match self.save_all_configs() {
                            Ok(()) => self.notify("Все конфиги записаны", APPLE_GREEN),
                            Err(e) => self.notify(e, APPLE_RED),
                        }
                    }
                    ui.add_space(6.0);
                    let console_txt = if self.show_console { "Скрыть консоль" } else { "Показать консоль" };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(console_txt).size(12.5).color(INK_SECONDARY))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, HAIRLINE))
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
                            egui::Button::new(RichText::new("О нас · @uslirika").size(12.0).color(INK_SECONDARY))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, HAIRLINE))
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
                        .color(INK_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("ОЗУ {:.1} / {:.1} ГБ", self.hw.ram_used_gb, self.hw.ram_total_gb))
                            .size(11.5)
                            .color(if self.hw.ram_free_gb < 2.2 { APPLE_AMBER } else { INK_MUTED }),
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
                        .color(if self.hw.swap_total_gb < 18.0 { APPLE_AMBER } else { INK_MUTED }),
                    );
                    ui.add_space(4.0);
                    if self.hw.is_admin {
                        status_dot(ui, APPLE_GREEN, "Сеанс администратора");
                    } else if ui.link("Запуск с правами админа").clicked() {
                        match hardware::relaunch_as_admin() {
                            Ok(()) => std::process::exit(0),
                            Err(e) => self.notify(e, APPLE_RED),
                        }
                    }
                });
            });
    }

    fn render_console_drawer(&mut self, root_ui: &mut egui::Ui) {
        let snap = self.console.snapshot();
        egui::Panel::bottom("console_drawer")
            .resizable(true)
            .default_size(168.0)
            .min_size(100.0)
            .frame(egui::Frame::new().fill(BG_RECESSED).stroke(Stroke::new(1.0, HAIRLINE)).inner_margin(egui::Margin::symmetric(18, 10)))
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    let st_col = if snap.running {
                        APPLE_AMBER
                    } else if snap.exit_code == Some(0) {
                        APPLE_GREEN
                    } else {
                        APPLE_RED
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
                            APPLE_RED
                        } else if line.contains("WARN") {
                            APPLE_AMBER
                        } else {
                            INK_SECONDARY
                        };
                        ui.label(RichText::new(line).monospace().size(11.5).color(col));
                    }
                });
            });
    }

    fn ui_home(&mut self, ui: &mut egui::Ui) {
        let valid = self.install.as_ref().is_some_and(DetectedInstallation::is_valid);
        let cur_preset = ProfilePreset::from_id(&self.lcfg.selected_profile);

        // 1. Minimalist Apple Hero Launch Card
        let hero_fill = card_fill(self.bg_texture.is_some());
        egui::Frame::new()
            .fill(hero_fill)
            .stroke(Stroke::new(1.0, HAIRLINE))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new("EXTREMEUTILITY MADE IN @USLIRIKA").size(11.0).color(INK_MUTED));
                        let hero_title = if self.hw.running_game.is_some() {
                            "Игра запущена"
                        } else if valid {
                            "Готов к запуску"
                        } else {
                            "Укажите папку игры"
                        };
                        ui.label(RichText::new(hero_title).family(display_family()).size(26.0).color(INK_PRIMARY));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            let eng_name = match self.engine_kind {
                                EngineKind::Darner => "ExtremeUtility",
                                EngineKind::Victory => "ExtremeUtility (Victory)",
                            };
                            status_dot(ui, if valid { APPLE_GREEN } else { APPLE_RED }, eng_name);
                            status_dot(
                                ui,
                                if self.cache.current_exe_warmed { APPLE_GREEN } else { APPLE_AMBER },
                                if self.cache.current_exe_warmed { "Кэш прогрет" } else { "Нужен preload" },
                            );
                            if !self.cache.current_exe_warmed
                                && valid
                                && !self.console.is_running()
                                && row_action_button(ui, "Прогреть кэш", APPLE_AMBER)
                            {
                                let jobs = if self.hw.ram_total_gb > 0.0 && self.hw.ram_total_gb <= 16.5 {
                                    self.hw.logical_threads.clamp(2, 4).to_string()
                                } else {
                                    self.hw.logical_threads.max(2).to_string()
                                };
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
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}p · DLSS {}{}",
                                    short_name,
                                    self.darner.s_res,
                                    self.darner.dlss_mode,
                                    fg_tag
                                ))
                                .size(11.5)
                                .color(INK_MUTED),
                            );
                        });
                    });
                });
            });

        ui.add_space(16.0);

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
                        BG_ELEVATED
                    } else if resp.hovered() {
                        Color32::from_rgb(38, 38, 43)
                    } else {
                        card_fill(self.bg_texture.is_some())
                    };
                    let stroke = if selected {
                        Stroke::new(1.5, INK_PRIMARY)
                    } else if resp.hovered() {
                        Stroke::new(1.0, HAIRLINE_STRONG)
                    } else {
                        Stroke::new(1.0, HAIRLINE)
                    };
                    ui.painter().rect(rect, CornerRadius::same(12), bg, stroke, egui::StrokeKind::Inside);

                    ui.painter().text(
                        pos2(rect.left() + 16.0, rect.top() + 22.0),
                        egui::Align2::LEFT_CENTER,
                        title,
                        egui::FontId::new(15.0, bold_family()),
                        INK_PRIMARY,
                    );
                    if selected {
                        ui.painter().circle_filled(pos2(rect.right() - 18.0, rect.top() + 22.0), 4.0, APPLE_GREEN);
                    } else {
                        ui.painter().text(
                            pos2(rect.right() - 14.0, rect.top() + 22.0),
                            egui::Align2::RIGHT_CENTER,
                            tag,
                            egui::FontId::proportional(11.0),
                            INK_MUTED,
                        );
                    }
                    ui.painter().text(
                        pos2(rect.left() + 16.0, rect.bottom() - 20.0),
                        egui::Align2::LEFT_CENTER,
                        spec,
                        egui::FontId::proportional(11.5),
                        if selected { INK_SECONDARY } else { INK_MUTED },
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
            .fill(card_fill(self.bg_texture.is_some()))
            .stroke(Stroke::new(1.0, HAIRLINE))
            .corner_radius(CornerRadius::same(12))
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
                                    .color(INK_PRIMARY),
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
                                .color(if self.last_opt_summary.is_some() { APPLE_GREEN } else { INK_MUTED }),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if row_action_button(ui, "Автоподстройка", INK_PRIMARY) {
                            self.run_individual_optimization();
                        }
                        if row_action_button(ui, "Справка", INK_SECONDARY) {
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
            setting_row(ui, "Исполнительный движок", Some("ExtremeUtility made in @uslirika · низкая задержка и быстрая шина"), false, |ui| {
                segmented_control(ui, &mut self.engine_kind, &[(EngineKind::Darner, "ExtremeUtility"), (EngineKind::Victory, "Victory (резерв)")]);
            });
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
                        egui::Button::new(RichText::new(scan_lbl).size(12.0).color(INK_PRIMARY))
                            .fill(Color32::from_rgb(40, 40, 46))
                            .stroke(Stroke::new(1.0, HAIRLINE_STRONG))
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
                                    egui::Button::new(RichText::new(&label).monospace().size(11.0).color(if active { APPLE_GREEN } else { INK_PRIMARY }))
                                        .fill(BG_RECESSED)
                                        .stroke(Stroke::new(1.0, if active { APPLE_GREEN } else { HAIRLINE })),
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
                    self.run_darner_cli("Проверка и перевод шейдеров", vec!["shaders".into(), ".".into()]);
                }
                if row_action_button(ui, "Догреть", INK_PRIMARY) {
                    self.run_darner_cli("Прогрев используемых пайплайнов", vec!["preload".into(), "--used".into(), ".".into()]);
                }
            });

            if let Some(ref inst) = self.install {
                let game_dir = inst.game_dir.clone();
                setting_row(ui, "Системные каталоги", Some("Быстрый доступ в Проводнике Windows"), true, |ui| {
                    if ui.link(RichText::new("Сохранения").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&darner_home().join("data")); }
                    ui.label(RichText::new("·").color(INK_MUTED));
                    if ui.link(RichText::new("Кэш").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&darner_home().join("cache")); }
                    ui.label(RichText::new("·").color(INK_MUTED));
                    if ui.link(RichText::new("Логи").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&darner_home().join("logs")); }
                    ui.label(RichText::new("·").color(INK_MUTED));
                    if ui.link(RichText::new("Папка игры").color(APPLE_BLUE)).clicked() { runner::open_in_explorer(&game_dir); }
                });
            }

            self.ui_wallpaper_controls(ui, true);
        });
    }

    fn ui_engine(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "ExtremeUtility", "Основные настройки с подсказками · системные флаги шины/CPU скрыты в «Авто».");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
                beta_badge_with_popover(ui, "engine_opt");
                if row_action_button(ui, "Авто-оптимизация", INK_SECONDARY) {
                    self.run_individual_optimization();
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
            EngineSubTab::Advanced => {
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
                        "Потоки: THIN={} · WIDE={} · UNDER={} · LAND={} · Лимит VRAM: {}% · SUBMIT_SPLIT={} · TRIM={}с",
                        self.darner.thin_threads,
                        self.darner.wide_threads,
                        self.darner.under_threads,
                        self.darner.land_threads,
                        self.darner.texture_room_pct,
                        self.darner.submit_split,
                        self.darner.allocator_trim_s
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
                        setting_row(ui, "WAIT_RESIDENT (синхронное ожидание)", Some("Держите выключенным для устранения фризов"), true, |ui| {
                            apple_switch(ui, &mut self.darner.wait_resident);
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
                        setting_row(ui, "Пресет модели DLSS", None, true, |ui| {
                            segmented_str(ui, &mut self.darner.dlss_preset, &[("auto", "Auto"), ("c", "C"), ("d", "D"), ("e", "E"), ("j", "J"), ("k", "K")]);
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
                        ("Прогрев кэша (Preload)", "Убирает фризы", APPLE_GREEN, "Заранее переводит 26 000+ шейдеров. Без прогрева игра тормозит и фризит при каждом новом эффекте."),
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

    fn ui_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Клавиатура и мышь", "Нажмите «Назначить» и выберите любую клавишу, кнопку мыши или колесо. Esc отменяет выбор.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if row_action_button(ui, "Сохранить", APPLE_GREEN)
                    && let Some(ref inst) = self.install
                {
                    match self.bindings.save_to_file(&inst.bindings_ini) {
                        Ok(()) => self.notify("Раскладка сохранена", APPLE_GREEN),
                        Err(e) => self.notify(e, APPLE_RED),
                    }
                }
                if row_action_button(ui, "ПК GTA (RU/EN)", INK_PRIMARY) {
                    self.bindings = BindingsProfile::pc_gta_recommended();
                    self.notify("Установлена полная раскладка ПК GTA", APPLE_GREEN);
                }
                if row_action_button(ui, "Классика", INK_SECONDARY) {
                    self.bindings = BindingsProfile::classic_darner();
                    self.notify("Установлена классическая раскладка", INK_SECONDARY);
                }
            });
        });
        ui.add_space(16.0);

        group_header(ui, "Режим ввода и чувствительность");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Включить мышь и клавиатуру (MNK=1)", None, false, |ui| {
                apple_switch(ui, &mut self.darner.mnk);
            });
            setting_row(ui, "Только клавиши из bindings.ini", Some("Отключает случайные нажатия старой раскладки"), true, |ui| {
                apple_switch(ui, &mut self.darner.bindings_only);
            });
            setting_row(ui, "Space = ручник в авто, LShift/LCtrl = наклон", Some("Пешком Space по-прежнему отвечает за прыжок"), true, |ui| {
                apple_switch(ui, &mut self.darner.drive_space_rb);
            });
            setting_row(ui, "Фиксированная физическая раскладка RU/EN", Some("WASD и буквы работают независимо от языка Windows"), true, |ui| {
                apple_switch(ui, &mut self.darner.ime_english);
            });
            setting_row(ui, "Не автоцентрировать камеру в транспорте (F8)", None, true, |ui| {
                apple_switch(ui, &mut self.darner.vehicle_autocenter_off);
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
        });

        ui.add_space(16.0);
        group_header(ui, "Назначение клавиш");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            for idx in 0..self.bindings.entries.len() {
                if idx > 0 {
                    inset_hairline(ui);
                }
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

    fn ui_shaders_tools(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Оптимизация и кэш", "Встроенные системные оптимизаторы Windows и подготовка кэша ExtremeUtility.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_launch_action(ui, true);
            });
        });
        ui.add_space(16.0);

        let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
        egui::Frame::new()
            .fill(card_fill(self.bg_texture.is_some()))
            .stroke(Stroke::new(1.0, HAIRLINE))
            .corner_radius(CornerRadius::same(12))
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
        let jobs = self.hw.logical_threads.max(2).to_string();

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
        group_header(ui, "Подготовка шейдеров и библиотек");
        ui.add_space(6.0);
        settings_group(ui, |ui| {
            setting_row(ui, "Перевести шейдеры (shaders)", Some("Компиляция шейдеров Xbox DXBC -> DXIL"), false, |ui| {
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

    fn ui_logs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_title(ui, "Журналы и FPS", "Телеметрия запусков ExtremeUtility (папка logs).");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if row_action_button(ui, "Обновить", INK_PRIMARY) {
                    self.log_entries = list_logs(&darner_home().join("logs"));
                    self.selected_log_idx = 0;
                    self.log_analysis = self.log_entries.first().and_then(|e| analyze_log(&e.path).ok());
                }
            });
        });
        ui.add_space(14.0);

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
            }
        });

        if let Some(ref a) = self.log_analysis {
            ui.add_space(14.0);
            egui::Frame::new()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0, HAIRLINE))
                .corner_radius(CornerRadius::same(12))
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
                            kpi_metric(&mut cols[0], avg_title, &avg_val, INK_PRIMARY);
                            kpi_metric(&mut cols[1], "Мин / Макс", &format!("{:.0} / {:.0}", a.fps_min(), a.fps_max()), INK_PRIMARY);
                            kpi_metric(&mut cols[2], "Спайки >50 мс", &a.over_50ms_samples.to_string(), if a.over_50ms_samples > 0 { APPLE_AMBER } else { APPLE_GREEN });
                        } else {
                            kpi_metric(&mut cols[0], "Средний FPS", "—", INK_MUTED);
                            kpi_metric(&mut cols[1], "Мин / Макс", "—", INK_MUTED);
                            kpi_metric(&mut cols[2], "Спайки >50 мс", "0", INK_MUTED);
                        }
                        kpi_metric(&mut cols[3], "Очередь no room", &a.no_room_count.to_string(), if a.no_room_count > 0 { APPLE_RED } else { APPLE_GREEN });
                        kpi_metric(&mut cols[4], "ERROR / WARN", &format!("{} / {}", a.error_lines.len(), a.warn_lines.len()), if a.error_lines.is_empty() { APPLE_GREEN } else { APPLE_AMBER });
                    });
                });

            ui.add_space(12.0);
            fps_sparkline(ui, &a.fps_samples, &a.frame_ms_samples);

            if !a.streamline_line.is_empty() || !a.vram_last.is_empty() || !a.library_last.is_empty() {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0, HAIRLINE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if !a.streamline_line.is_empty() {
                            ui.label(RichText::new(&a.streamline_line).monospace().size(11.0).color(APPLE_GREEN));
                        }
                        if !a.vram_last.is_empty() {
                            ui.label(RichText::new(&a.vram_last).monospace().size(11.0).color(INK_SECONDARY));
                        }
                        if !a.library_last.is_empty() {
                            ui.label(RichText::new(&a.library_last).monospace().size(11.0).color(INK_MUTED));
                        }
                    });
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Поиск по строкам:").size(12.5).color(INK_SECONDARY));
                ui.add(egui::TextEdit::singleline(&mut self.log_filter).desired_width(280.0));
            });
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(BG_RECESSED)
                .stroke(Stroke::new(1.0, HAIRLINE))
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
                            ui.label(RichText::new(line).monospace().size(11.0).color(INK_SECONDARY));
                        }
                    });
                });
        }
    }

    fn render_about_modal(&mut self, ctx: &egui::Context) {
        let modal_id = ctx.viewport_id().0.with("about_modal");
        let modal = egui::Modal::new(modal_id)
            .area(egui::Modal::default_area(modal_id).fade_in(false))
            .backdrop_color(Color32::from_rgba_unmultiplied(10, 10, 12, 195))
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(30, 30, 35))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(68, 68, 78)))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ctx, |ui| {
                ui.set_width(374.0);
                ui.vertical_centered(|ui| {
                    paint_app_emblem(ui, 64.0);
                    ui.add_space(12.0);
                    ui.label(RichText::new("Extreme Launcher").family(display_family()).size(22.0).color(INK_PRIMARY));
                    ui.label(RichText::new("Extreme Launcher для GTA VI · ExtremeUtility").size(13.0).color(INK_SECONDARY));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("LauncherGTAVI - by @lirika  ·  v{APP_VERSION}"))
                            .monospace()
                            .size(11.0)
                            .color(INK_MUTED),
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
                    .fill(Color32::from_rgb(24, 24, 28))
                    .stroke(Stroke::new(1.0, HAIRLINE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Автор лаунчера").size(12.5).color(INK_SECONDARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.link(RichText::new("@uslirika").family(bold_family()).size(12.5).color(APPLE_BLUE)).clicked() {
                                    runner::open_url(TELEGRAM_URL);
                                }
                            });
                        });
                        ui.add_space(6.0);
                        hairline(ui);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Видеокарта").size(12.0).color(INK_SECONDARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(&gpu).size(11.5).color(INK_PRIMARY));
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Система").size(12.0).color(INK_SECONDARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(&cpu_ram).size(11.5).color(INK_MUTED));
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

    fn ui_wallpaper_controls(&mut self, ui: &mut egui::Ui, top_hairline: bool) {
        let bg_name = self
            .lcfg
            .background_image
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| "Монохромный графит (по умолчанию)".to_owned());
        let has_bg = self.bg_texture.is_some();
        let mut picked_bg: Option<PathBuf> = None;
        let mut want_clear_bg = false;
        setting_row(ui, "Фоновое изображение", Some(&bg_name), top_hairline, |ui| {
            if has_bg && row_action_button(ui, "Сбросить", INK_SECONDARY) {
                want_clear_bg = true;
            }
            if row_action_button(ui, "Выбрать фон...", INK_PRIMARY)
                && let Some(img_path) = rfd::FileDialog::new()
                    .add_filter("Изображения", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
            {
                picked_bg = Some(img_path);
            }
        });
        if let Some(p) = picked_bg {
            self.set_background_image(ui.ctx(), p);
        } else if want_clear_bg {
            self.clear_background_image();
        }

        if self.bg_texture.is_some() {
            let mut dim_pct = (self.lcfg.background_dim * 100.0).round().clamp(35.0, 95.0) as u32;
            let mut changed_dim = false;
            setting_row(
                ui,
                "Затемнение фона",
                Some("Сохраняет читаемость текста и кнопок поверх изображения"),
                true,
                |ui| {
                    if apple_slider_u32(ui, &mut dim_pct, 35, 95, "%") {
                        changed_dim = true;
                    }
                },
            );
            if changed_dim {
                self.lcfg.background_dim = dim_pct as f32 / 100.0;
                let _ = self.lcfg.save();
            }
        }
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
                ui.label(RichText::new(format!("v{APP_VERSION} Beta")).monospace().size(12.0).color(INK_PRIMARY));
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
                    self.updater.check_async(self.logger.clone(), false);
                }
            });

            if let Some(ref dev_notice) = ota.developer_notice
                && !dev_notice.trim().is_empty()
            {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    status_dot(ui, APPLE_AMBER, &format!("Сообщение разработчика: {dev_notice}"));
                });
            }

            if ota.phase == UpdatePhase::Available
                && let Some(ref upd) = ota.available
            {
                inset_hairline(ui);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    let mb = (upd.asset_size as f64) / (1024.0 * 1024.0);
                    ui.label(
                        RichText::new(format!("Пакет: {} ({mb:.1} МБ)", upd.asset_name))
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

        // 4. Appearance Wallpaper
        group_header(ui, "Оформление лаунчера");
        ui.add_space(5.0);
        settings_group(ui, |ui| {
            self.ui_wallpaper_controls(ui, false);
        });
    }

    fn render_beta_disclaimer_modal(&mut self, ctx: &egui::Context) {
        let modal_id = ctx.viewport_id().0.with("beta_disclaimer_gate");
        let _modal = egui::Modal::new(modal_id)
            .area(egui::Modal::default_area(modal_id).fade_in(false))
            .backdrop_color(Color32::from_rgba_unmultiplied(8, 8, 10, 225))
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(28, 28, 33))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(72, 72, 82)))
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
                                    .color(INK_PRIMARY),
                            );
                            ui.add_space(6.0);
                            beta_badge_with_popover(ui, "gate_beta");
                        });
                        ui.label(
                            RichText::new(format!("Extreme Launcher (LauncherGTAVI - by @lirika) · v{APP_VERSION}"))
                                .size(12.0)
                                .color(INK_MUTED),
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
                        .color(INK_SECONDARY),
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
                    BetaAgreementChoice::Unselected => (INK_MUTED, "Выберите один из вариантов выше для активации кнопки «Продолжить»."),
                    BetaAgreementChoice::Declined => (APPLE_RED, "Вы не согласились с условиями Beta-версии — продолжить нельзя."),
                    BetaAgreementChoice::Accepted => (APPLE_GREEN, "Согласие выбрано. Можно перейти к работе с лаунчером."),
                };
                ui.label(RichText::new(hint_txt).size(11.5).color(hint_col));

                ui.add_space(18.0);
                hairline(ui);
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    let exit_btn = ui.add(
                        egui::Button::new(RichText::new("Выйти").family(bold_family()).size(13.5).color(INK_PRIMARY))
                            .fill(Color32::from_rgb(44, 44, 50))
                            .stroke(Stroke::new(1.0, HAIRLINE_STRONG))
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
        let _ = lcfg.save();
    } else if lcfg.config_schema_version < CURRENT_CONFIG_SCHEMA {
        darner.migrate_from_older_schema(hw, &lcfg.selected_profile);
        lcfg.config_schema_version = CURRENT_CONFIG_SCHEMA;
        let _ = darner.save_to_file(&inst.settings_txt);
        let _ = lcfg.save();
        logger.info("Выполнена авто-миграция конфига на профиль стабильности v1.0.6 (SUBMIT_SPLIT=0, Probe Neutral, без FrameGen-голодания VRAM)");
    }
}

fn preset_card_copy(preset: ProfilePreset) -> (&'static str, &'static str, &'static str) {
    match preset {
        ProfilePreset::Auto => ("Auto", "Рекомендуется", "Подбор под ваш ПК"),
        ProfilePreset::Low => ("Low", "Макс. FPS", "540p · DLSS Perf · Low Tex"),
        ProfilePreset::Medium => ("Medium", "Баланс 60+", "720p · DLSS Quality · Half Tex"),
        ProfilePreset::High => ("High", "1080→1440", "Series X · DLSS Quality · Med Tex"),
        ProfilePreset::Ultra => ("Ultra", "Качество", "Series X 1440p · Full Tex"),
        ProfilePreset::MaxFps => ("MaxFPS", "FrameGen 2×", "540p · DLSS Balanced · 2× FG"),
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
    let mut show_about = false;
    let mut capture_disclaimer = false;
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
            "logs" => Tab::LogsDiag,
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
                show_about,
                show_beta_gate,
                capture_bg,
                capture_out,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::BetaAgreementChoice;

    #[test]
    fn beta_agreement_requires_explicit_acceptance() {
        assert!(!BetaAgreementChoice::Unselected.can_continue());
        assert!(!BetaAgreementChoice::Declined.can_continue());
        assert!(BetaAgreementChoice::Accepted.can_continue());
    }
}
