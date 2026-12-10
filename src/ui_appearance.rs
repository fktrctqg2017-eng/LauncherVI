use crate::detect::{DetectedInstallation, LauncherConfig};
use crate::theme::{
    self, EffectStyle, PROCEDURAL_WALLPAPERS, THEME_PRESETS, ThemeMode, apple_cta_button,
    apple_slider_f32, apple_slider_u32, apple_switch, bold_family, card_fill, display_family,
    draw_rgb_color_picker, group_header, hairline, inset_hairline, page_title, row_action_button,
    segmented_control, segmented_str, setting_row, setting_row_tagged, settings_group, status_dot,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, vec2};
use std::path::PathBuf;

pub enum WallpaperAction {
    None,
    PickCustom(PathBuf),
    SelectPreset(String),
    ResetAll,
}

pub enum OnboardingEvent {
    None,
    PickGameFolder,
    RunAutoScan,
    SetInputMode(&'static str),
    Finish { run_auto_opt: bool },
}

pub fn render_appearance_tab(
    ui: &mut egui::Ui,
    lcfg: &mut LauncherConfig,
    has_custom_bg_tex: bool,
    sys_is_light: bool,
    show_surface_tint: &mut bool,
) -> (bool, WallpaperAction) {
    let pal = theme::palette();
    let mut changed = false;
    let mut wp_action = WallpaperAction::None;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            page_title(
                ui,
                "Темы и оформление",
                "Системная, светлая, тёмная и кастомная RGB-палитра, обои и визуальные эффекты.",
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if row_action_button(ui, "Сбросить всё", pal.ink_secondary) {
                lcfg.theme = theme::ThemeSettings::default();
                lcfg.background_dim = 0.78;
                wp_action = WallpaperAction::ResetAll;
                changed = true;
            }
        });
    });
    ui.add_space(16.0);

    // 0. Curated 1-Click Style Presets 2.0
    group_header(ui, "Готовые стили 2.0 (в один клик)");
    ui.add_space(6.0);
    let gap = 8.0;
    let card_w = ((ui.available_width() - gap * 3.0) / 4.0).max(140.0);
    for row in 0..2 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for col in 0..4 {
                let p = &THEME_PRESETS[row * 4 + col];
                let selected = lcfg.theme.mode == p.mode
                    && lcfg.theme.accent_rgb == p.accent_rgb
                    && lcfg.theme.preset_wallpaper.as_deref() == p.wallpaper;
                let swatch = Color32::from_rgb(p.accent_rgb[0], p.accent_rgb[1], p.accent_rgb[2]);
                let (rect, resp) = ui.allocate_exact_size(vec2(card_w, 58.0), egui::Sense::click());
                let bg = if selected {
                    pal.bg_elevated
                } else if resp.hovered() {
                    pal.bg_btn_hovered
                } else {
                    card_fill(has_custom_bg_tex || lcfg.theme.preset_wallpaper.is_some())
                };
                let stroke = if selected {
                    Stroke::new(1.6, swatch)
                } else if resp.hovered() {
                    Stroke::new(1.0, pal.hairline_strong)
                } else {
                    Stroke::new(1.0, pal.hairline)
                };
                ui.painter().rect(
                    rect,
                    CornerRadius::same(pal.radius.min(12)),
                    bg,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + 14.0, rect.top() + 19.0),
                    5.0,
                    swatch,
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 26.0, rect.top() + 19.0),
                    egui::Align2::LEFT_CENTER,
                    p.name,
                    egui::FontId::new(13.0, bold_family()),
                    pal.ink_primary,
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 12.0, rect.bottom() - 16.0),
                    egui::Align2::LEFT_CENTER,
                    p.tagline,
                    egui::FontId::proportional(10.5),
                    pal.ink_muted,
                );
                if resp.clicked() {
                    lcfg.theme.apply_style_preset(p);
                    if p.wallpaper.is_some() {
                        wp_action = WallpaperAction::SelectPreset(p.wallpaper.unwrap_or_default().to_owned());
                    } else {
                        wp_action = WallpaperAction::ResetAll;
                    }
                    changed = true;
                }
            }
        });
        if row == 0 {
            ui.add_space(gap);
        }
    }

    ui.add_space(16.0);

    // 1. Theme Mode & RGB Custom Studio
    group_header(ui, "Цветовая тема и палитра");
    ui.add_space(6.0);
    settings_group(ui, |ui| {
        let sys_hint = if sys_is_light { "Windows сейчас: Светлая" } else { "Windows сейчас: Тёмная" };
        setting_row_tagged(
            ui,
            "Режим темы лаунчера",
            Some(("2.0", pal.accent)),
            Some(&format!("Автоматически следует за Windows или задаётся вручную ({sys_hint})")),
            false,
            |ui| {
                if segmented_control(
                    ui,
                    &mut lcfg.theme.mode,
                    &[
                        (ThemeMode::System, "Системная"),
                        (ThemeMode::Dark, "Тёмная"),
                        (ThemeMode::Light, "Светлая"),
                        (ThemeMode::Custom, "RGB-своя"),
                    ],
                ) {
                    changed = true;
                }
            },
        );

        if lcfg.theme.mode == ThemeMode::Custom {
            setting_row(
                ui,
                "Базовый тон интерфейса (для RGB)",
                Some("Тёмный контраст или светлый дневной фон под ваш акцентный цвет"),
                true,
                |ui| {
                    if segmented_control(
                        ui,
                        &mut lcfg.theme.custom_is_light,
                        &[(false, "Тёмная основа"), (true, "Светлая основа")],
                    ) {
                        changed = true;
                    }
                },
            );

            inset_hairline(ui);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Акцентный цвет (RGB-панель)")
                                .family(bold_family())
                                .size(13.0)
                                .color(pal.ink_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if *show_surface_tint {
                                "Скрыть оттенок фона"
                            } else {
                                "Настроить оттенок фона"
                            };
                            if row_action_button(ui, label, pal.ink_secondary) {
                                *show_surface_tint = !*show_surface_tint;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if draw_rgb_color_picker(ui, &mut lcfg.theme.accent_rgb) {
                        changed = true;
                    }

                    if *show_surface_tint {
                        ui.add_space(12.0);
                        hairline(ui);
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Оттенок поверхностей и карточек")
                                .family(bold_family())
                                .size(12.5)
                                .color(pal.ink_secondary),
                        );
                        ui.add_space(6.0);
                        if draw_rgb_color_picker(ui, &mut lcfg.theme.surface_tint_rgb) {
                            changed = true;
                        }
                    }
                });
            });
        }
    });

    ui.add_space(16.0);

    // 2. Geometry & Frosted Surfaces
    group_header(ui, "Карточки и геометрия");
    ui.add_space(6.0);
    settings_group(ui, |ui| {
        let mut rad = u32::from(lcfg.theme.card_radius);
        setting_row(
            ui,
            "Скругление углов карточек",
            Some("От строгого минимализма (6 px) до мягкого стиля (20 px)"),
            false,
            |ui| {
                if apple_slider_u32(ui, &mut rad, 6, 20, "px") {
                    lcfg.theme.card_radius = rad as u8;
                    changed = true;
                }
            },
        );
        let mut opac = u32::from(lcfg.theme.card_opacity);
        setting_row(
            ui,
            "Непрозрачность карточек поверх обоев",
            Some("Меньше значение — сильнее просвечивают фоновые обои и свечение"),
            true,
            |ui| {
                if apple_slider_u32(ui, &mut opac, 58, 98, "%") {
                    lcfg.theme.card_opacity = opac as u8;
                    changed = true;
                }
            },
        );
        let mut zoom_key = if lcfg.theme.ui_zoom < 0.95 {
            0u8
        } else if lcfg.theme.ui_zoom > 1.06 {
            2u8
        } else {
            1u8
        };
        setting_row(
            ui,
            "Масштаб интерфейса (UI Scale)",
            Some("Компактный режим для небольших экранов или крупный шрифт"),
            true,
            |ui| {
                if segmented_control(ui, &mut zoom_key, &[(0u8, "90%"), (1u8, "100%"), (2u8, "112%")]) {
                    lcfg.theme.ui_zoom = match zoom_key {
                        0 => 0.90,
                        2 => 1.12,
                        _ => 1.0,
                    };
                    changed = true;
                }
            },
        );
        setting_row(
            ui,
            "Компактная боковая панель",
            Some("Уменьшает ширину левого меню, отдавая больше места настройкам"),
            true,
            |ui| {
                if apple_switch(ui, &mut lcfg.theme.compact_sidebar) {
                    changed = true;
                }
            },
        );
        setting_row(
            ui,
            "Телеметрия CPU / ОЗУ / VRAM в шапке",
            Some("Показывает живую нагрузку системы и видеопамяти в верхней панели"),
            true,
            |ui| {
                if apple_switch(ui, &mut lcfg.theme.show_header_telemetry) {
                    changed = true;
                }
            },
        );
        setting_row(
            ui,
            "Акцентное свечение рамок",
            Some("Мягкий цветной контур вокруг ключевых кнопок и активного статуса"),
            true,
            |ui| {
                if apple_switch(ui, &mut lcfg.theme.accent_glow) {
                    changed = true;
                }
            },
        );
    });

    ui.add_space(16.0);

    // 3. Wallpapers (Custom Photo + Built-in Artistic Presets)
    group_header(ui, "Обои и фон");
    ui.add_space(6.0);
    settings_group(ui, |ui| {
        let wp_label = if has_custom_bg_tex {
            lcfg.background_image
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|n| format!("Своё фото: {n}"))
                .unwrap_or_else(|| "Своё изображение".to_owned())
        } else if let Some(ref preset) = lcfg.theme.preset_wallpaper {
            let name = PROCEDURAL_WALLPAPERS
                .iter()
                .find(|(id, _)| *id == preset.as_str())
                .map(|(_, title)| *title)
                .unwrap_or(preset.as_str());
            format!("Встроенный фон: {name}")
        } else {
            "Чистый фон темы (по умолчанию)".to_owned()
        };

        setting_row(ui, "Фоновое изображение", Some(&wp_label), false, |ui| {
            if (has_custom_bg_tex || lcfg.theme.preset_wallpaper.is_some())
                && row_action_button(ui, "Сбросить", pal.ink_secondary)
            {
                wp_action = WallpaperAction::ResetAll;
            }
            if row_action_button(ui, "Выбрать файл...", pal.accent)
                && let Some(img_path) = rfd::FileDialog::new()
                    .add_filter("Изображения", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
            {
                wp_action = WallpaperAction::PickCustom(img_path);
            }
        });

        inset_hairline(ui);
        egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Встроенные арт-обои (мгновенно без загрузки файлов)")
                        .size(12.0)
                        .color(pal.ink_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for &(id, title) in PROCEDURAL_WALLPAPERS {
                        let active = !has_custom_bg_tex && lcfg.theme.preset_wallpaper.as_deref() == Some(id);
                        if row_action_button(ui, title, if active { pal.green } else { pal.ink_primary }) {
                            wp_action = WallpaperAction::SelectPreset(id.to_owned());
                        }
                    }
                });
            });
        });

        if has_custom_bg_tex || lcfg.theme.preset_wallpaper.is_some() {
            let mut dim_pct = (lcfg.background_dim * 100.0).round().clamp(35.0, 95.0) as u32;
            setting_row(
                ui,
                "Затемнение фона",
                Some("Поддерживает высокую читаемость текста поверх любых обоев"),
                true,
                |ui| {
                    if apple_slider_u32(ui, &mut dim_pct, 35, 95, "%") {
                        lcfg.background_dim = dim_pct as f32 / 100.0;
                        changed = true;
                    }
                },
            );
        }
    });

    ui.add_space(16.0);

    // 4. Visual Effects + Low-Spec Toggle
    group_header(ui, "Визуальные эффекты и производительность UI");
    ui.add_space(6.0);
    settings_group(ui, |ui| {
        setting_row_tagged(
            ui,
            "Лёгкий режим (для слабых ПК)",
            Some(("Экономия CPU/GPU", pal.green)),
            Some("Отключает фоновые анимации и снижает частоту перерисовки интерфейса в простое"),
            false,
            |ui| {
                if apple_switch(ui, &mut lcfg.theme.low_spec_mode) {
                    changed = true;
                }
            },
        );
        setting_row(
            ui,
            "Анимация фоновых эффектов",
            Some("Поддерживает мягкое свечение, летающие частицы или плавную аврору в цвет темы"),
            true,
            |ui| {
                ui.add_enabled_ui(!lcfg.theme.low_spec_mode, |ui| {
                    if segmented_control(
                        ui,
                        &mut lcfg.theme.effects_style,
                        &[
                            (EffectStyle::Off, "Выкл"),
                            (EffectStyle::SoftGlow, "Свечение"),
                            (EffectStyle::Particles, "Частицы"),
                            (EffectStyle::Aurora, "Аврора"),
                        ],
                    ) {
                        changed = true;
                    }
                });
            },
        );
        if !lcfg.theme.low_spec_mode && lcfg.theme.effects_style != EffectStyle::Off {
            setting_row(
                ui,
                "Яркость эффектов",
                Some("Регулирует прозрачность и глубину свечения в фоне"),
                true,
                |ui| {
                    if apple_slider_f32(ui, &mut lcfg.theme.effects_intensity, 0.15, 1.0, 0.05, 2) {
                        changed = true;
                    }
                },
            );
        }
    });

    (changed, wp_action)
}

/// Renders a streamlined 3-step first-launch onboarding modal (Theme -> Game folder -> Input & Auto-Opt).
pub fn render_onboarding_modal(
    ctx: &egui::Context,
    step: &mut usize,
    lcfg: &mut LauncherConfig,
    install: Option<&DetectedInstallation>,
    input_mode: &str,
    scanning: bool,
) -> (bool /*theme_changed*/, OnboardingEvent) {
    let pal = theme::palette();
    let mut theme_changed = false;
    let mut event = OnboardingEvent::None;

    let modal_id = ctx.viewport_id().0.with("onboarding_wizard_modal");
    egui::Modal::new(modal_id)
        .area(egui::Modal::default_area(modal_id).fade_in(false))
        .backdrop_color(Color32::from_rgba_unmultiplied(8, 8, 12, 200))
        .frame(
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0, pal.hairline_strong))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::same(26)),
        )
        .show(ctx, |ui| {
            ui.set_width(560.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Мастер запуска · Extreme Launcher 2.0")
                            .family(display_family())
                            .size(19.0)
                            .color(pal.ink_primary),
                    );
                    ui.label(
                        RichText::new(format!("Быстрая настройка перед стартом · Шаг {} из 3", (*step + 1).min(3)))
                            .size(12.0)
                            .color(pal.ink_secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if row_action_button(ui, "Пропустить", pal.ink_muted) {
                        event = OnboardingEvent::Finish { run_auto_opt: false };
                    }
                });
            });

            ui.add_space(12.0);
            hairline(ui);
            ui.add_space(14.0);

            match *step {
                0 => {
                    ui.label(RichText::new("1. Выберите стиль оформления").family(bold_family()).size(14.0).color(pal.ink_primary));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Позже во вкладке «Темы и вид» вы сможете настроить любой RGB-оттенок, обои и эффекты.")
                            .size(12.0)
                            .color(pal.ink_secondary),
                    );
                    ui.add_space(10.0);
                    if segmented_control(
                        ui,
                        &mut lcfg.theme.mode,
                        &[
                            (ThemeMode::System, "Системная"),
                            (ThemeMode::Dark, "Тёмная"),
                            (ThemeMode::Light, "Светлая"),
                            (ThemeMode::Custom, "RGB"),
                        ],
                    ) {
                        theme_changed = true;
                    }
                    if lcfg.theme.mode == ThemeMode::Custom {
                        ui.add_space(12.0);
                        if draw_rgb_color_picker(ui, &mut lcfg.theme.accent_rgb) {
                            theme_changed = true;
                        }
                    }
                }
                1 => {
                    ui.label(RichText::new("2. Проверка папки с игрой").family(bold_family()).size(14.0).color(pal.ink_primary));
                    ui.add_space(6.0);
                    let valid = install.is_some_and(DetectedInstallation::is_valid);
                    let path_txt = install
                        .map(|i| i.game_dir.display().to_string())
                        .unwrap_or_else(|| "Папка игры пока не выбрана".to_owned());
                    egui::Frame::new()
                        .fill(card_fill(false))
                        .stroke(Stroke::new(1.0, pal.hairline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            status_dot(
                                ui,
                                if valid { pal.green } else { pal.amber },
                                if valid { "ExtremeUtility и game_scarlett_master.exe найдены" } else { "Нужно указать папку Game" },
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new(path_txt).monospace().size(11.5).color(pal.ink_secondary));
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!scanning, egui::Button::new(if scanning { "Поиск..." } else { "Автопоиск по дискам" })).clicked() {
                            event = OnboardingEvent::RunAutoScan;
                        }
                        if row_action_button(ui, "Выбрать папку Game...", pal.accent) {
                            event = OnboardingEvent::PickGameFolder;
                        }
                    });
                }
                _ => {
                    ui.label(RichText::new("3. Устройство ввода и автонастройка").family(bold_family()).size(14.0).color(pal.ink_primary));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Выберите основное управление для запуска игры. Настройки потоков CPU и VRAM автоматически подстроятся под ваш ПК.")
                            .size(12.0)
                            .color(pal.ink_secondary),
                    );
                    ui.add_space(10.0);
                    let mut mode = input_mode.to_owned();
                    if segmented_str(
                        ui,
                        &mut mode,
                        &[
                            ("keyboard", "Клавиатура + мышь"),
                            ("gamepad", "Геймпад Xbox"),
                            ("dualsense", "DualSense"),
                        ],
                    ) {
                        let chosen = match mode.as_str() {
                            "gamepad" => "gamepad",
                            "dualsense" => "dualsense",
                            _ => "keyboard",
                        };
                        event = OnboardingEvent::SetInputMode(chosen);
                    }
                    ui.add_space(12.0);
                    status_dot(
                        ui,
                        pal.green,
                        "При нажатии «Применить и начать» профиль адаптируется под ваше железо.",
                    );
                }
            }

            ui.add_space(18.0);
            hairline(ui);
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                if *step > 0 && row_action_button(ui, "Назад", pal.ink_secondary) {
                    *step -= 1;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if *step < 2 {
                        if apple_cta_button(ui, "Далее", vec2(118.0, 32.0), true).clicked() {
                            *step += 1;
                        }
                    } else if apple_cta_button(ui, "Применить и начать", vec2(174.0, 32.0), true).clicked() {
                        event = OnboardingEvent::Finish { run_auto_opt: true };
                    }
                });
            });
        });

    (theme_changed, event)
}
