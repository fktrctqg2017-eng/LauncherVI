use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Sense, Stroke,
    pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock, RwLock};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};

pub const BG_BASE: Color32 = Color32::from_rgb(20, 20, 22);
pub const BG_RAIL: Color32 = Color32::from_rgb(26, 26, 29);
pub const BG_SURFACE: Color32 = Color32::from_rgb(32, 32, 36);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(44, 44, 50);
pub const BG_RECESSED: Color32 = Color32::from_rgb(15, 15, 17);
pub const HAIRLINE: Color32 = Color32::from_rgb(46, 46, 52);
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgb(64, 64, 72);

pub const CTA_BG: Color32 = Color32::from_rgb(245, 245, 247);

pub const APPLE_GREEN: Color32 = Color32::from_rgb(48, 209, 88);
pub const APPLE_AMBER: Color32 = Color32::from_rgb(255, 159, 10);
pub const APPLE_RED: Color32 = Color32::from_rgb(255, 69, 58);
pub const APPLE_BLUE: Color32 = Color32::from_rgb(10, 132, 255);

pub const INK_PRIMARY: Color32 = Color32::from_rgb(245, 245, 247);
pub const INK_SECONDARY: Color32 = Color32::from_rgb(152, 152, 158);
pub const INK_MUTED: Color32 = Color32::from_rgb(102, 102, 110);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectStyle {
    Off,
    #[default]
    SoftGlow,
    Particles,
    Aurora,
}

fn default_accent() -> [u8; 3] {
    [10, 132, 255]
}

fn default_surface_tint() -> [u8; 3] {
    [28, 30, 38]
}

fn default_radius() -> u8 {
    12
}

fn default_opacity() -> u8 {
    88
}

fn default_intensity() -> f32 {
    0.55
}

fn default_ui_zoom() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug)]
pub struct ThemePreset {
    pub name: &'static str,
    pub tagline: &'static str,
    pub mode: ThemeMode,
    pub custom_is_light: bool,
    pub accent_rgb: [u8; 3],
    pub surface_tint_rgb: [u8; 3],
    pub wallpaper: Option<&'static str>,
    pub effects_style: EffectStyle,
}

pub const THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset {
        name: "Vice Neon",
        tagline: "Неон Майами и розовый акцент",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [255, 56, 136],
        surface_tint_rgb: [44, 24, 52],
        wallpaper: Some("vice_sunset"),
        effects_style: EffectStyle::Aurora,
    },
    ThemePreset {
        name: "Leonida Night",
        tagline: "Глубокий фиолетово-синий драйв",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [120, 96, 255],
        surface_tint_rgb: [26, 28, 46],
        wallpaper: Some("night_grid"),
        effects_style: EffectStyle::Particles,
    },
    ThemePreset {
        name: "Graphite Pro",
        tagline: "Строгий классический вид",
        mode: ThemeMode::Dark,
        custom_is_light: false,
        accent_rgb: [10, 132, 255],
        surface_tint_rgb: [28, 30, 38],
        wallpaper: None,
        effects_style: EffectStyle::SoftGlow,
    },
    ThemePreset {
        name: "Emerald Boost",
        tagline: "Изумрудная тема FPS и кэша",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [48, 209, 88],
        surface_tint_rgb: [20, 42, 34],
        wallpaper: Some("emerald_mist"),
        effects_style: EffectStyle::SoftGlow,
    },
    ThemePreset {
        name: "Amber GT",
        tagline: "Янтарный спорт и контраст",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [255, 159, 10],
        surface_tint_rgb: [46, 34, 20],
        wallpaper: Some("synth_horizon"),
        effects_style: EffectStyle::Aurora,
    },
    ThemePreset {
        name: "Crimson HUD",
        tagline: "Агрессивный алый профиль",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [255, 69, 58],
        surface_tint_rgb: [46, 22, 24],
        wallpaper: Some("graphite_mono"),
        effects_style: EffectStyle::Particles,
    },
    ThemePreset {
        name: "Nordic Ice",
        tagline: "Холодный ледяной океан",
        mode: ThemeMode::Custom,
        custom_is_light: false,
        accent_rgb: [56, 212, 220],
        surface_tint_rgb: [18, 38, 48],
        wallpaper: Some("deep_ocean"),
        effects_style: EffectStyle::SoftGlow,
    },
    ThemePreset {
        name: "Pure Light",
        tagline: "Чистый дневной свет",
        mode: ThemeMode::Light,
        custom_is_light: true,
        accent_rgb: [0, 112, 240],
        surface_tint_rgb: [236, 240, 248],
        wallpaper: None,
        effects_style: EffectStyle::Off,
    },
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeSettings {
    #[serde(default)]
    pub mode: ThemeMode,
    #[serde(default = "default_accent")]
    pub accent_rgb: [u8; 3],
    #[serde(default = "default_surface_tint")]
    pub surface_tint_rgb: [u8; 3],
    #[serde(default)]
    pub custom_is_light: bool,
    #[serde(default = "default_radius")]
    pub card_radius: u8,
    #[serde(default = "default_opacity")]
    pub card_opacity: u8,
    #[serde(default)]
    pub effects_style: EffectStyle,
    #[serde(default = "default_intensity")]
    pub effects_intensity: f32,
    #[serde(default)]
    pub low_spec_mode: bool,
    #[serde(default)]
    pub preset_wallpaper: Option<String>,
    #[serde(default = "default_ui_zoom")]
    pub ui_zoom: f32,
    #[serde(default)]
    pub compact_sidebar: bool,
    #[serde(default = "default_true")]
    pub show_header_telemetry: bool,
    #[serde(default = "default_true")]
    pub accent_glow: bool,
}

impl ThemeSettings {
    pub fn apply_style_preset(&mut self, p: &ThemePreset) {
        self.mode = p.mode;
        self.custom_is_light = p.custom_is_light;
        self.accent_rgb = p.accent_rgb;
        self.surface_tint_rgb = p.surface_tint_rgb;
        self.preset_wallpaper = p.wallpaper.map(str::to_owned);
        if !self.low_spec_mode {
            self.effects_style = p.effects_style;
        }
    }
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Dark,
            accent_rgb: default_accent(),
            surface_tint_rgb: default_surface_tint(),
            custom_is_light: false,
            card_radius: default_radius(),
            card_opacity: default_opacity(),
            effects_style: EffectStyle::SoftGlow,
            effects_intensity: default_intensity(),
            low_spec_mode: false,
            preset_wallpaper: None,
            ui_zoom: default_ui_zoom(),
            compact_sidebar: false,
            show_header_telemetry: true,
            accent_glow: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub is_light: bool,
    pub bg_base: Color32,
    pub bg_rail: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_recessed: Color32,
    pub bg_btn_inactive: Color32,
    pub bg_btn_hovered: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub ink_primary: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub accent: Color32,
    pub cta_bg: Color32,
    pub cta_hover: Color32,
    pub cta_ink: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub blue: Color32,
    pub radius: u8,
    pub card_opacity_alpha: u8,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::from_settings(&ThemeSettings::default(), false)
    }
}

impl ThemePalette {
    pub fn from_settings(s: &ThemeSettings, sys_is_light: bool) -> Self {
        let is_light = match s.mode {
            ThemeMode::System => sys_is_light,
            ThemeMode::Light => true,
            ThemeMode::Dark => false,
            ThemeMode::Custom => s.custom_is_light,
        };

        let accent = if s.mode == ThemeMode::Custom {
            Color32::from_rgb(s.accent_rgb[0], s.accent_rgb[1], s.accent_rgb[2])
        } else if is_light {
            Color32::from_rgb(0, 112, 240)
        } else {
            APPLE_BLUE
        };

        let (base_bg, rail_bg, surf_bg, elev_bg, rec_bg, btn_idle, btn_hov, hair, hair_strong, ink_p, ink_s, ink_m) =
            if is_light {
                (
                    Color32::from_rgb(242, 243, 247),
                    Color32::from_rgb(233, 236, 242),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(225, 229, 238),
                    Color32::from_rgb(229, 232, 239),
                    Color32::from_rgb(237, 240, 246),
                    Color32::from_rgb(224, 228, 236),
                    Color32::from_rgb(210, 214, 224),
                    Color32::from_rgb(178, 184, 198),
                    Color32::from_rgb(20, 22, 28),
                    Color32::from_rgb(76, 82, 96),
                    Color32::from_rgb(122, 129, 144),
                )
            } else {
                (
                    BG_BASE,
                    BG_RAIL,
                    BG_SURFACE,
                    BG_ELEVATED,
                    BG_RECESSED,
                    Color32::from_rgb(38, 38, 43),
                    Color32::from_rgb(52, 52, 59),
                    HAIRLINE,
                    HAIRLINE_STRONG,
                    INK_PRIMARY,
                    INK_SECONDARY,
                    INK_MUTED,
                )
            };

        let tint = Color32::from_rgb(s.surface_tint_rgb[0], s.surface_tint_rgb[1], s.surface_tint_rgb[2]);
        let tint_mix = |base: Color32, weight: f32| -> Color32 {
            if s.mode == ThemeMode::Custom {
                blend_color(base, tint, weight)
            } else {
                base
            }
        };

        let bg_base = tint_mix(base_bg, 0.34);
        let bg_rail = tint_mix(rail_bg, 0.32);
        let bg_surface = tint_mix(surf_bg, if is_light { 0.14 } else { 0.28 });
        let bg_elevated = tint_mix(elev_bg, 0.28);
        let bg_recessed = tint_mix(rec_bg, 0.30);

        let (cta_bg, cta_hover) = if s.mode == ThemeMode::Custom {
            (accent, blend_color(accent, Color32::WHITE, 0.16))
        } else if is_light {
            (accent, Color32::from_rgb(20, 126, 250))
        } else {
            (CTA_BG, Color32::WHITE)
        };
        let cta_ink = contrast_ink_for(cta_bg);

        let (green, amber, red, blue) = if is_light {
            (
                Color32::from_rgb(24, 158, 66),
                Color32::from_rgb(204, 114, 0),
                Color32::from_rgb(218, 42, 34),
                accent,
            )
        } else {
            (APPLE_GREEN, APPLE_AMBER, APPLE_RED, accent)
        };

        let alpha = ((s.card_opacity.clamp(55, 98) as f32 / 100.0) * 255.0).round() as u8;

        Self {
            is_light,
            bg_base,
            bg_rail,
            bg_surface,
            bg_elevated,
            bg_recessed,
            bg_btn_inactive: tint_mix(btn_idle, 0.22),
            bg_btn_hovered: tint_mix(btn_hov, 0.22),
            hairline: tint_mix(hair, 0.18),
            hairline_strong: tint_mix(hair_strong, 0.18),
            ink_primary: ink_p,
            ink_secondary: ink_s,
            ink_muted: ink_m,
            accent,
            cta_bg,
            cta_hover,
            cta_ink,
            green,
            amber,
            red,
            blue,
            radius: s.card_radius.clamp(6, 20),
            card_opacity_alpha: alpha,
        }
    }
}

static ACTIVE_PALETTE: OnceLock<RwLock<ThemePalette>> = OnceLock::new();

pub fn palette() -> ThemePalette {
    *ACTIVE_PALETTE
        .get_or_init(|| RwLock::new(ThemePalette::default()))
        .read()
        .unwrap_or_else(|e| e.into_inner())
}

fn set_palette(pal: ThemePalette) {
    let lock = ACTIVE_PALETTE.get_or_init(|| RwLock::new(ThemePalette::default()));
    *lock.write().unwrap_or_else(|e| e.into_inner()) = pal;
}

pub fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
    )
}

pub fn contrast_ink_for(bg: Color32) -> Color32 {
    let lum = 0.2126 * (bg.r() as f32) + 0.7152 * (bg.g() as f32) + 0.0722 * (bg.b() as f32);
    if lum > 150.0 {
        Color32::from_rgb(20, 20, 24)
    } else {
        Color32::WHITE
    }
}

/// Reads Windows personalization registry setting (`AppsUseLightTheme`: 1 = Light, 0 = Dark).
pub fn detect_windows_light_theme() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings; `hkey` closed below on success.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return false;
    }
    let mut val = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `val` is a 4-byte aligned u32 matching `size`.
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            (&raw mut val).cast(),
            &mut size,
        )
    };
    // SAFETY: valid handle opened above.
    unsafe { RegCloseKey(hkey) };
    rc == ERROR_SUCCESS && val != 0
}

pub fn display_family() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Configures crisp Cyrillic desktop typography once on app startup and applies initial theme.
pub fn setup_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let load = |fonts: &mut FontDefinitions, name: &str, path: &str| -> bool {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            true
        } else {
            false
        }
    };

    if load(&mut fonts, "segoe-reg", r"C:\Windows\Fonts\segoeui.ttf")
        && let Some(f) = fonts.families.get_mut(&FontFamily::Proportional)
    {
        f.insert(0, "segoe-reg".to_owned());
    }
    let has_semi = load(&mut fonts, "segoe-semi", r"C:\Windows\Fonts\seguisb.ttf");
    let has_bold = load(&mut fonts, "segoe-bold", r"C:\Windows\Fonts\segoeuib.ttf");
    if has_semi {
        fonts.families.insert(bold_family(), vec!["segoe-semi".to_owned(), "segoe-reg".to_owned()]);
    } else if has_bold {
        fonts.families.insert(bold_family(), vec!["segoe-bold".to_owned(), "segoe-reg".to_owned()]);
    }
    if has_bold {
        fonts.families.insert(display_family(), vec!["segoe-bold".to_owned(), "segoe-reg".to_owned()]);
    } else {
        fonts.families.insert(display_family(), vec!["segoe-reg".to_owned()]);
    }

    let mono_loaded = load(&mut fonts, "cascadia", r"C:\Windows\Fonts\CascadiaMono.ttf")
        || load(&mut fonts, "consola", r"C:\Windows\Fonts\consola.ttf");
    if mono_loaded
        && let Some(f) = fonts.families.get_mut(&FontFamily::Monospace)
    {
        if fonts.font_data.contains_key("cascadia") {
            f.insert(0, "cascadia".to_owned());
        } else if fonts.font_data.contains_key("consola") {
            f.insert(0, "consola".to_owned());
        }
    }

    ctx.set_fonts(fonts);
    let _ = sync_theme(ctx, &ThemeSettings::default(), false);
}

/// Applies `ThemeSettings` to active palette and updates egui style visuals cleanly.
pub fn sync_theme(ctx: &egui::Context, settings: &ThemeSettings, sys_is_light: bool) -> ThemePalette {
    let pal = ThemePalette::from_settings(settings, sys_is_light);
    set_palette(pal);

    let egui_mode = if pal.is_light { egui::Theme::Light } else { egui::Theme::Dark };
    ctx.set_theme(egui_mode);
    ctx.set_zoom_factor(settings.ui_zoom.clamp(0.88, 1.16));

    let mut style = (*ctx.style_of(egui_mode)).clone();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.slider_width = 160.0;
    style.spacing.interact_size.y = 26.0;
    style.visuals.dark_mode = !pal.is_light;
    style.visuals.panel_fill = pal.bg_base;
    style.visuals.window_fill = pal.bg_surface;
    style.visuals.extreme_bg_color = pal.bg_recessed;
    style.visuals.faint_bg_color = pal.bg_surface;
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 72);
    style.visuals.selection.stroke = Stroke::new(1.0, pal.accent);
    style.visuals.hyperlink_color = pal.blue;

    let btn_r = CornerRadius::same((pal.radius / 2).clamp(5, 9));
    style.visuals.widgets.noninteractive.bg_fill = pal.bg_surface;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.hairline);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    style.visuals.widgets.inactive.bg_fill = pal.bg_btn_inactive;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.hairline);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    style.visuals.widgets.inactive.corner_radius = btn_r;
    style.visuals.widgets.hovered.bg_fill = pal.bg_btn_hovered;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.hairline_strong);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    style.visuals.widgets.hovered.corner_radius = btn_r;
    style.visuals.widgets.active.bg_fill = pal.bg_elevated;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.ink_primary);
    style.visuals.widgets.active.corner_radius = btn_r;

    ctx.set_style_of(egui_mode, style);
    pal
}

pub fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let pal = palette();
    ui.label(RichText::new(title).family(display_family()).size(24.0).color(pal.ink_primary));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).size(13.0).color(pal.ink_secondary));
}

pub fn group_header(ui: &mut egui::Ui, text: &str) {
    let pal = palette();
    ui.label(RichText::new(text).family(bold_family()).size(12.5).color(pal.ink_secondary));
}

pub fn hairline(ui: &mut egui::Ui) {
    let pal = palette();
    let rect = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
    ui.painter().rect_filled(rect, 0.0, pal.hairline);
}

pub fn inset_hairline(ui: &mut egui::Ui) {
    let pal = palette();
    let rect = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
    let line = egui::Rect::from_min_max(pos2(rect.left() + 16.0, rect.top()), pos2(rect.right() - 16.0, rect.bottom()));
    ui.painter().rect_filled(line, 0.0, pal.hairline);
}

pub fn settings_group(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let pal = palette();
    let fill = Color32::from_rgba_unmultiplied(pal.bg_surface.r(), pal.bg_surface.g(), pal.bg_surface.b(), pal.card_opacity_alpha);
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, pal.hairline))
        .corner_radius(CornerRadius::same(pal.radius))
        .inner_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add_contents(ui);
        });
}

pub fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    divider: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
    setting_row_tagged(ui, title, None, subtitle, divider, control);
}

pub fn setting_row_tagged(
    ui: &mut egui::Ui,
    title: &str,
    badge: Option<(&str, Color32)>,
    subtitle: Option<&str>,
    divider: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
    let pal = palette();
    if divider {
        inset_hairline(ui);
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let total_w = ui.available_width();
                ui.allocate_ui_with_layout(
                    vec2((total_w * 0.46).max(210.0), 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add(egui::Label::new(RichText::new(title).size(13.0).color(pal.ink_primary)).wrap());
                            if let Some((tag, col)) = badge {
                                let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if pal.is_light { 34 } else { 26 });
                                let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 100));
                                egui::Frame::new()
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                        ui.label(RichText::new(tag).size(10.0).color(col));
                                    });
                            }
                        });
                        if let Some(sub) = subtitle {
                            ui.add(egui::Label::new(RichText::new(sub).size(11.5).color(pal.ink_muted)).wrap());
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
            });
        });
}

pub fn status_dot(ui: &mut egui::Ui, color: Color32, text: &str) {
    let pal = palette();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.3, color);
        ui.label(RichText::new(text).size(12.0).color(pal.ink_secondary));
    });
}

/// Multi-line wrapping variant of [`status_dot`] for notices, toasts, and diagnostics
/// so long text wraps cleanly inside its card instead of expanding horizontal layout width.
pub fn status_dot_wrapped(ui: &mut egui::Ui, color: Color32, text: &str) {
    let pal = palette();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.3, color);
        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(pal.ink_secondary)).wrap());
    });
}

pub fn apple_switch(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let pal = palette();
    let mut changed = false;
    let size = vec2(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        changed = true;
        resp.mark_changed();
    }
    let how_on = ui.ctx().animate_bool_responsive(resp.id, *value);
    let bg = if *value {
        pal.green
    } else if resp.hovered() {
        pal.bg_btn_hovered
    } else if pal.is_light {
        Color32::from_rgb(198, 204, 216)
    } else {
        Color32::from_rgb(54, 54, 60)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 11.0, bg);
    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), how_on);
    painter.circle_filled(pos2(knob_x, rect.center().y), 8.5, Color32::WHITE);
    changed
}

fn segmented_index(ui: &mut egui::Ui, labels: &[&str], active_idx: Option<usize>) -> Option<usize> {
    let pal = palette();
    let mut clicked = None;
    let font = egui::FontId::new(12.0, bold_family());
    let widths: Vec<f32> = labels
        .iter()
        .map(|lbl| {
            let g = ui.painter().layout_no_wrap((*lbl).to_owned(), font.clone(), pal.ink_primary);
            (g.size().x + 20.0).max(46.0)
        })
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + 6.0;
    let (outer, _) = ui.allocate_exact_size(vec2(total_w, 28.0), Sense::hover());
    ui.painter().rect(outer, 8.0, pal.bg_recessed, Stroke::new(1.0, pal.hairline), egui::StrokeKind::Inside);

    let mut x = outer.left() + 3.0;
    for (idx, lbl) in labels.iter().enumerate() {
        let w = widths[idx];
        let seg = egui::Rect::from_min_max(pos2(x, outer.top() + 3.0), pos2(x + w, outer.bottom() - 3.0));
        let resp = ui.interact(seg, ui.scope_id().with(("seg", idx, *lbl)), Sense::click());
        let active = active_idx == Some(idx);
        if active {
            let thumb = if pal.is_light { pal.bg_surface } else { pal.bg_elevated };
            ui.painter().rect(
                seg,
                6.0,
                thumb,
                Stroke::new(1.0, pal.hairline_strong),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(seg, 6.0, pal.bg_btn_hovered);
        }
        let col = if active || resp.hovered() { pal.ink_primary } else { pal.ink_secondary };
        ui.painter().text(seg.center(), egui::Align2::CENTER_CENTER, lbl, font.clone(), col);
        if resp.clicked() && !active {
            clicked = Some(idx);
        }
        x += w;
    }
    clicked
}

pub fn segmented_control<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let active = options.iter().position(|(v, _)| *v == *current);
    if let Some(idx) = segmented_index(ui, &labels, active) {
        *current = options[idx].0;
        return true;
    }
    false
}

pub fn segmented_str(ui: &mut egui::Ui, current: &mut String, options: &[(&str, &str)]) -> bool {
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let active = options.iter().position(|(v, _)| *v == current.as_str());
    if let Some(idx) = segmented_index(ui, &labels, active) {
        *current = options[idx].0.to_owned();
        return true;
    }
    false
}

pub fn row_action_button(ui: &mut egui::Ui, label: &str, color: Color32) -> bool {
    let pal = palette();
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(color))
            .fill(pal.bg_btn_inactive)
            .stroke(Stroke::new(1.0, pal.hairline_strong))
            .corner_radius(CornerRadius::same(7))
            .min_size(vec2(88.0, 26.0)),
    )
    .clicked()
}

fn paint_cta_button(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    bg: Color32,
    bg_hover: Color32,
    ink: Color32,
    enabled: bool,
) -> egui::Response {
    let pal = palette();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fill = if !enabled {
        pal.bg_btn_inactive
    } else if resp.is_pointer_button_down_on() {
        bg.gamma_multiply(0.92)
    } else if resp.hovered() {
        bg_hover
    } else {
        bg
    };
    ui.painter().rect_filled(rect, 9.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(13.5, bold_family()),
        if enabled { ink } else { pal.ink_muted },
    );
    resp
}

pub fn apple_cta_button(ui: &mut egui::Ui, label: &str, size: egui::Vec2, enabled: bool) -> egui::Response {
    let pal = palette();
    paint_cta_button(ui, label, size, pal.cta_bg, pal.cta_hover, pal.cta_ink, enabled)
}

pub fn apple_danger_button(ui: &mut egui::Ui, label: &str, size: egui::Vec2) -> egui::Response {
    let pal = palette();
    paint_cta_button(ui, label, size, pal.red, blend_color(pal.red, Color32::WHITE, 0.14), Color32::WHITE, true)
}

/// Draws a clean 1.4px geometric sidebar glyph matching Apple SF Symbols restraint.
pub fn paint_sidebar_glyph(painter: &egui::Painter, rect: egui::Rect, idx: usize, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.4, color);
    match idx {
        // 0: Play triangle (Обзор и запуск)
        0 => {
            let pts = vec![pos2(c.x - 3.5, c.y - 4.5), pos2(c.x + 4.5, c.y), pos2(c.x - 3.5, c.y + 4.5)];
            painter.add(egui::Shape::closed_line(pts, s));
        }
        // 1: Horizontal sliders (ExtremeUtility)
        1 => {
            for (dy, kx) in [(-3.5, c.x - 1.5), (0.5, c.x + 2.0), (4.5, c.x - 2.5)] {
                painter.line_segment([pos2(c.x - 5.5, c.y + dy), pos2(c.x + 5.5, c.y + dy)], s);
                painter.circle_filled(pos2(kx, c.y + dy), 1.8, color);
            }
        }
        // 2: Display monitor (Графика XML)
        2 => {
            let scr = egui::Rect::from_center_size(pos2(c.x, c.y - 1.0), vec2(11.5, 8.5));
            painter.rect_stroke(scr, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([pos2(c.x - 3.0, c.y + 5.2), pos2(c.x + 3.0, c.y + 5.2)], s);
        }
        // 3: Gamepad / control keycap (Управление)
        3 => {
            let kb = egui::Rect::from_center_size(c, vec2(11.5, 9.0));
            painter.rect_stroke(kb, 2.2, s, egui::StrokeKind::Middle);
            painter.line_segment([pos2(c.x - 3.0, c.y + 1.5), pos2(c.x + 3.0, c.y + 1.5)], s);
            painter.circle_filled(pos2(c.x - 2.5, c.y - 1.5), 0.9, color);
            painter.circle_filled(pos2(c.x + 2.5, c.y - 1.5), 0.9, color);
        }
        // 4: Stacked layers (Оптимизация и кэш)
        4 => {
            for dy in [-3.2, 0.2, 3.6] {
                painter.line_segment([pos2(c.x - 5.5, c.y + dy), pos2(c.x, c.y + dy + 1.8)], s);
                painter.line_segment([pos2(c.x, c.y + dy + 1.8), pos2(c.x + 5.5, c.y + dy)], s);
            }
        }
        // 5: Pulse waveform (Журналы и FPS)
        5 => {
            let pts = vec![
                pos2(c.x - 6.0, c.y + 1.0),
                pos2(c.x - 2.5, c.y + 1.0),
                pos2(c.x - 0.8, c.y - 4.5),
                pos2(c.x + 1.5, c.y + 4.5),
                pos2(c.x + 3.2, c.y + 1.0),
                pos2(c.x + 6.0, c.y + 1.0),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        // 6: Color palette / Swatch wheel (Темы и вид)
        6 => {
            painter.circle_stroke(c, 5.5, s);
            painter.circle_filled(pos2(c.x - 2.0, c.y - 1.5), 1.1, color);
            painter.circle_filled(pos2(c.x + 2.0, c.y - 1.5), 1.1, color);
            painter.circle_filled(pos2(c.x, c.y + 2.2), 1.1, color);
        }
        // 7: Help / F.A.Q book circle
        7 => {
            painter.circle_stroke(c, 5.5, s);
            painter.text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::new(10.0, bold_family()), color);
        }
        // 8: Precision settings gear (Настройки)
        8 => {
            painter.circle_stroke(c, 3.0, s);
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_3;
                let (sn, cs) = angle.sin_cos();
                painter.line_segment(
                    [pos2(c.x + cs * 4.4, c.y + sn * 4.4), pos2(c.x + cs * 6.0, c.y + sn * 6.0)],
                    Stroke::new(1.5, color),
                );
            }
        }
        // 9+: Lightning bolt (Экспериментально)
        _ => {
            let pts = vec![
                pos2(c.x + 1.5, c.y - 5.5),
                pos2(c.x - 3.2, c.y + 0.4),
                pos2(c.x + 0.4, c.y + 0.4),
                pos2(c.x - 1.5, c.y + 5.5),
                pos2(c.x + 3.2, c.y - 0.4),
                pos2(c.x - 0.4, c.y - 0.4),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
    }
}

fn paint_slider(ui: &mut egui::Ui, norm: &mut f32, readout: &str) -> bool {
    let pal = palette();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (readout_box, _) = ui.allocate_exact_size(vec2(68.0, 24.0), Sense::hover());
        ui.painter().rect(readout_box, 6.0, pal.bg_recessed, Stroke::new(1.0, pal.hairline), egui::StrokeKind::Inside);
        ui.painter().text(
            readout_box.center(),
            egui::Align2::CENTER_CENTER,
            readout,
            egui::FontId::monospace(11.5),
            pal.ink_primary,
        );

        let track_w = 160.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(track_w, 24.0), Sense::click_and_drag());
        let pad = 8.0;
        let x0 = rect.left() + pad;
        let x1 = rect.right() - pad;
        if (resp.dragged() || resp.clicked())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            *norm = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            changed = true;
        }
        let painter = ui.painter();
        let cy = rect.center().y;
        let rail = egui::Rect::from_min_max(pos2(x0, cy - 2.0), pos2(x1, cy + 2.0));
        painter.rect_filled(rail, 2.0, pal.hairline_strong);

        let kx = egui::lerp(x0..=x1, norm.clamp(0.0, 1.0));
        let fill = egui::Rect::from_min_max(pos2(x0, cy - 2.0), pos2(kx, cy + 2.0));
        painter.rect_filled(fill, 2.0, pal.accent);

        let r = if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 };
        painter.circle_filled(pos2(kx, cy), r, Color32::WHITE);
        painter.circle_stroke(pos2(kx, cy), r, Stroke::new(1.0, pal.hairline_strong));
    });
    changed
}

pub fn apple_slider_u32(ui: &mut egui::Ui, val: &mut u32, min: u32, max: u32, suffix: &str) -> bool {
    let span = max.saturating_sub(min).max(1) as f32;
    let mut norm = (val.saturating_sub(min) as f32 / span).clamp(0.0, 1.0);
    let label = if suffix.is_empty() { format!("{val}") } else { format!("{val}{suffix}") };
    if paint_slider(ui, &mut norm, &label) {
        *val = min + (norm * span).round() as u32;
        return true;
    }
    false
}

pub fn apple_slider_f32(ui: &mut egui::Ui, val: &mut f32, min: f32, max: f32, step: f32, decimals: usize) -> bool {
    let span = (max - min).max(1e-6);
    let mut norm = ((*val - min) / span).clamp(0.0, 1.0);
    let label = format!("{:.decimals$}", *val);
    if paint_slider(ui, &mut norm, &label) {
        let raw = min + norm * span;
        *val = if step > 0.0 { ((raw / step).round() * step).clamp(min, max) } else { raw };
        return true;
    }
    false
}

pub fn kpi_metric(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    let pal = palette();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(value).family(display_family()).size(21.0).color(accent));
        ui.label(RichText::new(label).size(11.5).color(pal.ink_muted));
    });
}

pub fn fps_sparkline(ui: &mut egui::Ui, fps: &[f32], frame_ms: &[f32]) {
    let pal = palette();
    let desired = vec2(ui.available_width().max(260.0), 132.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(pal.radius), pal.bg_surface, Stroke::new(1.0, pal.hairline), egui::StrokeKind::Inside);

    if fps.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Нет замеров кадрового времени в выбранном журнале",
            egui::FontId::proportional(12.5),
            pal.ink_muted,
        );
        return;
    }

    let inner = rect.shrink2(vec2(16.0, 14.0));
    let raw_max = fps.iter().copied().reduce(f32::max).unwrap_or(60.0);
    let max_fps = (raw_max * 1.12).max(75.0);

    let y_60 = inner.bottom() - (60.0 / max_fps).clamp(0.0, 1.0) * inner.height();
    painter.line_segment(
        [pos2(inner.left(), y_60), pos2(inner.right(), y_60)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 105)),
    );
    painter.text(
        pos2(inner.left(), (y_60 - 3.0).min(inner.bottom() - 2.0)),
        egui::Align2::LEFT_BOTTOM,
        "60 FPS",
        egui::FontId::monospace(10.0),
        pal.green,
    );
    painter.text(
        pos2(inner.right(), inner.top()),
        egui::Align2::RIGHT_TOP,
        format!("{max_fps:.0} FPS"),
        egui::FontId::monospace(10.0),
        pal.ink_muted,
    );

    let count = fps.len().min(120);
    let step = (fps.len() as f32 / count as f32).max(1.0);
    let slot_w = inner.width() / count as f32;
    let bar_w = (slot_w * 0.45).clamp(2.0, 10.0);
    let mut pts = Vec::with_capacity(count);
    for idx in 0..count {
        let src_idx = ((idx as f32) * step) as usize;
        let val = fps.get(src_idx).copied().unwrap_or(0.0);
        let ms = frame_ms.get(src_idx).copied().unwrap_or(0.0);
        let norm = (val / max_fps).clamp(0.04, 1.0);
        let bar_h = norm * inner.height();
        let center_x = inner.left() + (idx as f32 + 0.5) * slot_w;
        let top_y = inner.bottom() - bar_h;
        pts.push(pos2(center_x, top_y));
        let bar_rect = egui::Rect::from_min_max(
            pos2(center_x - bar_w * 0.5, top_y),
            pos2(center_x + bar_w * 0.5, inner.bottom()),
        );
        let col = if ms > 50.0 {
            pal.red
        } else if val < 48.0 {
            pal.amber
        } else {
            Color32::from_rgba_unmultiplied(pal.ink_primary.r(), pal.ink_primary.g(), pal.ink_primary.b(), 56)
        };
        painter.rect_filled(bar_rect, 2.0, col);

        if resp.hovered()
            && let Some(pointer) = resp.hover_pos()
            && (pointer.x - center_x).abs() <= slot_w * 0.5
        {
            painter.line_segment(
                [pos2(center_x, inner.top()), pos2(center_x, inner.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(pal.ink_primary.r(), pal.ink_primary.g(), pal.ink_primary.b(), 70)),
            );
            painter.circle_filled(pos2(center_x, top_y), 4.5, pal.ink_primary);
            resp.clone().on_hover_text(format!("{val:.1} FPS ({ms:.1} мс/кадр)"));
        }
    }

    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.8, pal.ink_primary)));
        if count <= 40 {
            for pt in pts {
                painter.circle_filled(pt, 3.0, pal.bg_base);
                painter.circle_stroke(pt, 3.0, Stroke::new(1.5, pal.ink_primary));
            }
        }
    }
}

pub fn telegram_pill_button(ui: &mut egui::Ui) -> bool {
    let pal = palette();
    let size = vec2(96.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if pal.is_light {
        if resp.hovered() { Color32::from_rgb(214, 232, 250) } else { Color32::from_rgb(228, 240, 252) }
    } else if resp.hovered() {
        Color32::from_rgb(38, 49, 64)
    } else {
        Color32::from_rgb(28, 35, 45)
    };
    let border = if pal.is_light {
        Color32::from_rgb(130, 180, 232)
    } else if resp.hovered() {
        Color32::from_rgb(64, 128, 192)
    } else {
        Color32::from_rgb(46, 66, 88)
    };
    ui.painter().rect(rect, CornerRadius::same(13), bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);

    let ic = pos2(rect.left() + 15.0, rect.center().y);
    let plane_col = Color32::from_rgb(44, 158, 235);
    let tri = vec![
        pos2(ic.x - 5.0, ic.y + 0.5),
        pos2(ic.x + 5.0, ic.y - 4.0),
        pos2(ic.x + 1.5, ic.y + 4.5),
    ];
    ui.painter().add(egui::Shape::convex_polygon(tri, plane_col, Stroke::NONE));
    ui.painter().line_segment(
        [pos2(ic.x - 1.2, ic.y + 1.8), pos2(ic.x + 5.0, ic.y - 4.0)],
        Stroke::new(1.1, bg),
    );

    ui.painter().text(
        pos2(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Telegram",
        egui::FontId::new(12.0, bold_family()),
        pal.ink_primary,
    );
    resp.clicked()
}

pub fn apple_radio_row(
    ui: &mut egui::Ui,
    selected: bool,
    title: &str,
    subtitle: &str,
    positive_accent: bool,
) -> egui::Response {
    let pal = palette();
    let w = ui.available_width();
    let h = 54.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let accent = if positive_accent { pal.green } else { pal.red };
    let (fill, stroke) = if selected {
        let tint = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
        (tint, Stroke::new(1.2, accent))
    } else if resp.hovered() {
        (pal.bg_btn_hovered, Stroke::new(1.0, pal.hairline_strong))
    } else {
        (pal.bg_recessed, Stroke::new(1.0, pal.hairline))
    };

    let p = ui.painter();
    p.rect(rect, CornerRadius::same(11), fill, stroke, egui::StrokeKind::Inside);

    let radio_center = pos2(rect.left() + 22.0, rect.center().y);
    if selected {
        p.circle_filled(radio_center, 8.5, accent);
        p.circle_filled(radio_center, 3.2, Color32::WHITE);
    } else {
        p.circle_stroke(radio_center, 8.5, Stroke::new(1.4, pal.ink_muted));
    }

    p.text(
        pos2(rect.left() + 42.0, rect.top() + 18.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::new(13.5, bold_family()),
        pal.ink_primary,
    );
    p.text(
        pos2(rect.left() + 42.0, rect.top() + 36.5),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(11.5),
        pal.ink_secondary,
    );
    resp
}

pub fn beta_badge_with_popover(ui: &mut egui::Ui, id_salt: &str) {
    let pal = palette();
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 20.0), Sense::hover());
    let fill = if resp.hovered() {
        Color32::from_rgba_unmultiplied(pal.amber.r(), pal.amber.g(), pal.amber.b(), 46)
    } else {
        Color32::from_rgba_unmultiplied(pal.amber.r(), pal.amber.g(), pal.amber.b(), 26)
    };
    let stroke_col = Color32::from_rgba_unmultiplied(pal.amber.r(), pal.amber.g(), pal.amber.b(), 115);
    ui.painter().rect(rect, CornerRadius::same(10), fill, Stroke::new(1.0, stroke_col), egui::StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Beta",
        egui::FontId::new(10.5, bold_family()),
        pal.amber,
    );

    if resp.hovered() {
        let screen = ui.ctx().content_rect();
        let pop_w = 296.0_f32;
        let pop_x = (rect.center().x - pop_w * 0.5).clamp(screen.left() + 12.0, (screen.right() - pop_w - 12.0).max(12.0));
        let pop_y = (rect.bottom() + 8.0).min((screen.bottom() - 110.0).max(12.0));
        egui::Area::new(ui.scope_id().with(("beta_pop", id_salt)))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos2(pop_x, pop_y))
            .fade_in(false)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(pal.bg_surface)
                    .stroke(Stroke::new(1.0, pal.hairline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.set_max_width(pop_w - 28.0);
                        ui.horizontal(|ui| {
                            status_dot(ui, pal.amber, "");
                            ui.add_space(-6.0);
                            ui.label(RichText::new("Beta-функция").family(bold_family()).size(12.5).color(pal.ink_primary));
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Эта функция Beta, помеченная разработчиком, означает, что она находится в разработке и может работать неправильно.")
                                    .size(11.5)
                                    .color(pal.ink_secondary),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

pub fn paint_app_emblem(ui: &mut egui::Ui, size: f32) {
    let pal = palette();
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same((size * 0.24) as u8),
        pal.bg_recessed,
        Stroke::new(1.2, pal.accent),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "VI",
        egui::FontId::new(size * 0.42, display_family()),
        pal.ink_primary,
    );
}

pub fn card_fill(has_bg_visual: bool) -> Color32 {
    let pal = palette();
    if has_bg_visual {
        Color32::from_rgba_unmultiplied(pal.bg_surface.r(), pal.bg_surface.g(), pal.bg_surface.b(), pal.card_opacity_alpha)
    } else {
        pal.bg_surface
    }
}

pub fn load_background_texture(ctx: &egui::Context, path: &std::path::Path) -> Result<egui::TextureHandle, String> {
    let img = image::open(path).map_err(|e| format!("Не удалось открыть {}: {e}", path.display()))?;
    let resized = if img.width() > 1920 || img.height() > 1080 {
        img.thumbnail(1920, 1080)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok(ctx.load_texture("custom_wallpaper", color_img, egui::TextureOptions::LINEAR))
}

pub fn paint_background_cover(painter: &egui::Painter, rect: egui::Rect, tex: &egui::TextureHandle, dim: f32) {
    let pal = palette();
    let tex_sz = tex.resolution_vec2();
    let mut uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if tex_sz.x > 0.0 && tex_sz.y > 0.0 && rect.width() > 0.0 && rect.height() > 0.0 {
        let tex_ar = tex_sz.x / tex_sz.y;
        let view_ar = rect.width() / rect.height();
        if view_ar > tex_ar {
            let keep_h = tex_ar / view_ar;
            let pad = (1.0 - keep_h) * 0.5;
            uv = egui::Rect::from_min_max(pos2(0.0, pad), pos2(1.0, 1.0 - pad));
        } else {
            let keep_w = view_ar / tex_ar;
            let pad = (1.0 - keep_w) * 0.5;
            uv = egui::Rect::from_min_max(pos2(pad, 0.0), pos2(1.0 - pad, 1.0));
        }
    }
    painter.image(tex.id(), rect, uv, Color32::WHITE);
    let scrim = if pal.is_light {
        Color32::from_rgb(245, 246, 250)
    } else {
        Color32::from_rgb(16, 16, 18)
    };
    let alpha = (dim.clamp(0.25, 0.96) * 255.0).round() as u8;
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(scrim.r(), scrim.g(), scrim.b(), alpha));
}

pub const PROCEDURAL_WALLPAPERS: &[(&str, &str)] = &[
    ("vice_sunset", "Vice Sunset"),
    ("night_grid", "Leonida Night"),
    ("deep_ocean", "Deep Ocean"),
    ("emerald_mist", "Palm Mist"),
    ("synth_horizon", "Synth Horizon"),
    ("graphite_mono", "Carbon Silk"),
];

/// Paints sleek multi-layer gradient wallpaper presets when the user picks a built-in artistic background.
pub fn paint_procedural_wallpaper(painter: &egui::Painter, rect: egui::Rect, preset: &str, dim: f32) {
    let (c_top, c_mid, c_bot, orb_a, orb_b) = match preset {
        "vice_sunset" => (
            Color32::from_rgb(28, 18, 42),
            Color32::from_rgb(66, 28, 68),
            Color32::from_rgb(24, 22, 34),
            Color32::from_rgb(255, 86, 138),
            Color32::from_rgb(255, 168, 76),
        ),
        "deep_ocean" => (
            Color32::from_rgb(12, 26, 44),
            Color32::from_rgb(18, 52, 78),
            Color32::from_rgb(14, 20, 28),
            Color32::from_rgb(10, 148, 255),
            Color32::from_rgb(56, 212, 200),
        ),
        "emerald_mist" => (
            Color32::from_rgb(14, 28, 24),
            Color32::from_rgb(22, 54, 46),
            Color32::from_rgb(16, 20, 20),
            Color32::from_rgb(48, 209, 88),
            Color32::from_rgb(42, 168, 190),
        ),
        "synth_horizon" => (
            Color32::from_rgb(24, 14, 34),
            Color32::from_rgb(52, 24, 62),
            Color32::from_rgb(18, 14, 24),
            Color32::from_rgb(255, 140, 40),
            Color32::from_rgb(210, 62, 175),
        ),
        "graphite_mono" => (
            Color32::from_rgb(20, 22, 26),
            Color32::from_rgb(34, 36, 42),
            Color32::from_rgb(14, 15, 18),
            Color32::from_rgb(210, 82, 74),
            Color32::from_rgb(150, 158, 176),
        ),
        _ => (
            Color32::from_rgb(16, 18, 28),
            Color32::from_rgb(26, 30, 48),
            Color32::from_rgb(14, 15, 20),
            Color32::from_rgb(112, 96, 255),
            Color32::from_rgb(10, 132, 255),
        ),
    };

    let bands = 14usize;
    let h_step = rect.height() / bands as f32;
    for i in 0..bands {
        let t = i as f32 / (bands - 1) as f32;
        let col = if t < 0.5 {
            blend_color(c_top, c_mid, t * 2.0)
        } else {
            blend_color(c_mid, c_bot, (t - 0.5) * 2.0)
        };
        let r = egui::Rect::from_min_max(
            pos2(rect.left(), rect.top() + i as f32 * h_step),
            pos2(rect.right(), rect.top() + (i + 1) as f32 * h_step + 1.0),
        );
        painter.rect_filled(r, 0.0, col);
    }

    let r1 = rect.width().min(rect.height()) * 0.42;
    painter.circle_filled(
        pos2(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.28),
        r1,
        Color32::from_rgba_unmultiplied(orb_a.r(), orb_a.g(), orb_a.b(), 34),
    );
    painter.circle_filled(
        pos2(rect.left() + rect.width() * 0.78, rect.top() + rect.height() * 0.68),
        r1 * 1.15,
        Color32::from_rgba_unmultiplied(orb_b.r(), orb_b.g(), orb_b.b(), 28),
    );

    let scrim_alpha = ((dim.clamp(0.25, 0.95) - 0.22).max(0.1) * 180.0).round() as u8;
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(12, 12, 16, scrim_alpha));
}

/// Paints subtle GPU-light ambient visual effects (glow / floating bokeh / aurora) respecting `low_spec_mode`.
pub fn paint_ambient_effects(
    painter: &egui::Painter,
    rect: egui::Rect,
    time_s: f64,
    pal: ThemePalette,
    settings: &ThemeSettings,
) {
    if settings.low_spec_mode || settings.effects_style == EffectStyle::Off {
        return;
    }
    let intensity = settings.effects_intensity.clamp(0.1, 1.0);
    let accent = pal.accent;
    let sec = blend_color(accent, pal.green, 0.45);
    let t = time_s as f32;

    match settings.effects_style {
        EffectStyle::Off => {}
        EffectStyle::SoftGlow => {
            let max_a = intensity * if pal.is_light { 24.0 } else { 32.0 };
            let x1 = rect.left() + rect.width() * (0.28 + 0.08 * (t * 0.35).sin());
            let y1 = rect.top() + rect.height() * (0.22 + 0.06 * (t * 0.27).cos());
            let x2 = rect.left() + rect.width() * (0.76 + 0.07 * (t * 0.31).cos());
            let y2 = rect.top() + rect.height() * (0.72 + 0.07 * (t * 0.23).sin());
            let rad = rect.width().min(rect.height()) * 0.44;
            for (scale, mult) in [(1.0, 0.14_f32), (0.74, 0.22), (0.50, 0.28), (0.28, 0.36)] {
                let a1 = (max_a * mult).round() as u8;
                let a2 = (max_a * mult * 0.72).round() as u8;
                painter.circle_filled(pos2(x1, y1), rad * scale, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a1));
                painter.circle_filled(pos2(x2, y2), rad * 0.88 * scale, Color32::from_rgba_unmultiplied(sec.r(), sec.g(), sec.b(), a2));
            }
        }
        EffectStyle::Particles => {
            for i in 0..18usize {
                let fi = i as f32;
                let seed_x = ((fi * 0.618_034) % 1.0) + 0.04 * (t * (0.22 + (fi % 4.0) * 0.05) + fi).sin();
                let seed_y = ((fi * 0.381_966) - t * (0.018 + (fi % 3.0) * 0.006)).rem_euclid(1.0);
                let pos = pos2(rect.left() + seed_x.clamp(0.02, 0.98) * rect.width(), rect.top() + seed_y * rect.height());
                let rad = 2.0 + (fi % 5.0) * 1.1;
                let alpha = (intensity * (18.0 + (fi % 4.0) * 8.0)) as u8;
                let c = if i % 3 == 0 { sec } else { accent };
                painter.circle_filled(pos, rad, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha));
            }
        }
        EffectStyle::Aurora => {
            let mut pts_top = Vec::with_capacity(14);
            let mut pts_mid = Vec::with_capacity(14);
            for i in 0..=13 {
                let u = i as f32 / 13.0;
                let x = rect.left() + u * rect.width();
                let y1 = rect.top() + rect.height() * (0.18 + 0.06 * (u * 5.0 + t * 0.55).sin());
                let y2 = rect.top() + rect.height() * (0.34 + 0.07 * (u * 4.2 - t * 0.42).cos());
                pts_top.push(pos2(x, y1));
                pts_mid.push(pos2(x, y2));
            }
            let a = (intensity * if pal.is_light { 36.0 } else { 44.0 }) as u8;
            painter.add(egui::Shape::line(pts_top, Stroke::new(26.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a))));
            painter.add(egui::Shape::line(pts_mid, Stroke::new(20.0, Color32::from_rgba_unmultiplied(sec.r(), sec.g(), sec.b(), a / 2))));
        }
    }
}

pub const RGB_QUICK_SWATCHES: &[(&str, [u8; 3])] = &[
    ("Apple Blue", [10, 132, 255]),
    ("Vice Pink", [255, 45, 120]),
    ("Emerald", [48, 209, 88]),
    ("Amber Gold", [255, 159, 10]),
    ("Neon Violet", [175, 82, 222]),
    ("Crimson", [255, 69, 58]),
    ("Cyan Ice", [50, 173, 230]),
    ("Silver Mono", [235, 235, 240]),
];

pub fn rgb_to_hsv([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - rf).abs() < 1e-6 {
        ((gf - bf) / d).rem_euclid(6.0) / 6.0
    } else if (max - gf).abs() < 1e-6 {
        ((bf - rf) / d + 2.0) / 6.0
    } else {
        ((rf - gf) / d + 4.0) / 6.0
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    ]
}

/// Interactive RGB color studio with 2D Saturation/Value spectrum, Hue bar, R/G/B sliders, and presets.
pub fn draw_rgb_color_picker(ui: &mut egui::Ui, rgb: &mut [u8; 3]) -> bool {
    let pal = palette();
    let mut changed = false;
    let (mut h, mut s, mut v) = rgb_to_hsv(*rgb);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;

        // 2D SV spectrum pad (grid of crisp cells)
        let pad_sz = vec2(176.0, 118.0);
        let (sv_rect, sv_resp) = ui.allocate_exact_size(pad_sz, Sense::click_and_drag());
        let cols = 16usize;
        let rows = 12usize;
        let cw = sv_rect.width() / cols as f32;
        let ch = sv_rect.height() / rows as f32;
        for ry in 0..rows {
            let pv = 1.0 - (ry as f32 + 0.5) / rows as f32;
            for cx in 0..cols {
                let ps = (cx as f32 + 0.5) / cols as f32;
                let [r, g, b] = hsv_to_rgb(h, ps, pv);
                let cell = egui::Rect::from_min_max(
                    pos2(sv_rect.left() + cx as f32 * cw, sv_rect.top() + ry as f32 * ch),
                    pos2(sv_rect.left() + (cx + 1) as f32 * cw + 0.5, sv_rect.top() + (ry + 1) as f32 * ch + 0.5),
                );
                ui.painter().rect_filled(cell, 0.0, Color32::from_rgb(r, g, b));
            }
        }
        ui.painter().rect_stroke(sv_rect, 6.0, Stroke::new(1.0, pal.hairline_strong), egui::StrokeKind::Inside);
        if (sv_resp.clicked() || sv_resp.dragged())
            && let Some(pos) = sv_resp.interact_pointer_pos()
        {
            s = ((pos.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
            v = 1.0 - ((pos.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
            *rgb = hsv_to_rgb(h, s, v);
            changed = true;
        }
        let cross = pos2(sv_rect.left() + s * sv_rect.width(), sv_rect.top() + (1.0 - v) * sv_rect.height());
        ui.painter().circle_stroke(cross, 5.5, Stroke::new(2.0, Color32::WHITE));
        ui.painter().circle_stroke(cross, 6.5, Stroke::new(1.0, Color32::BLACK));

        // Vertical Hue rainbow strip
        let (hue_rect, hue_resp) = ui.allocate_exact_size(vec2(20.0, 118.0), Sense::click_and_drag());
        let h_steps = 24usize;
        let hh = hue_rect.height() / h_steps as f32;
        for i in 0..h_steps {
            let [r, g, b] = hsv_to_rgb(i as f32 / h_steps as f32, 1.0, 1.0);
            let seg = egui::Rect::from_min_max(
                pos2(hue_rect.left(), hue_rect.top() + i as f32 * hh),
                pos2(hue_rect.right(), hue_rect.top() + (i + 1) as f32 * hh + 0.5),
            );
            ui.painter().rect_filled(seg, 0.0, Color32::from_rgb(r, g, b));
        }
        ui.painter().rect_stroke(hue_rect, 5.0, Stroke::new(1.0, pal.hairline_strong), egui::StrokeKind::Inside);
        if (hue_resp.clicked() || hue_resp.dragged())
            && let Some(pos) = hue_resp.interact_pointer_pos()
        {
            h = ((pos.y - hue_rect.top()) / hue_rect.height()).clamp(0.0, 0.999);
            *rgb = hsv_to_rgb(h, s.max(0.2), v.max(0.25));
            changed = true;
        }
        let hy = hue_rect.top() + h * hue_rect.height();
        ui.painter().line_segment(
            [pos2(hue_rect.left() - 2.0, hy), pos2(hue_rect.right() + 2.0, hy)],
            Stroke::new(2.5, Color32::WHITE),
        );

        // Right side: R/G/B channels + HEX badge + quick presets
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let preview_col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                ui.painter().rect(sw, 6.0, preview_col, Stroke::new(1.0, pal.hairline_strong), egui::StrokeKind::Inside);
                ui.label(
                    RichText::new(format!("#{:02X}{:02X}{:02X} · RGB({}, {}, {})", rgb[0], rgb[1], rgb[2], rgb[0], rgb[1], rgb[2]))
                        .monospace()
                        .size(12.0)
                        .color(pal.ink_primary),
                );
            });

            for (ch_idx, label, col) in [(0, "R", pal.red), (1, "G", pal.green), (2, "B", pal.blue)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).monospace().size(11.5).color(col));
                    let mut val_u32 = u32::from(rgb[ch_idx]);
                    if apple_slider_u32(ui, &mut val_u32, 0, 255, "") {
                        rgb[ch_idx] = val_u32.min(255) as u8;
                        changed = true;
                    }
                });
            }
        });
    });

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for &(name, sw) in RGB_QUICK_SWATCHES {
            let active = *rgb == sw;
            let col = Color32::from_rgb(sw[0], sw[1], sw[2]);
            let btn = egui::Button::new(RichText::new(name).size(11.5).color(pal.ink_primary))
                .fill(pal.bg_recessed)
                .stroke(Stroke::new(if active { 1.5 } else { 1.0 }, if active { col } else { pal.hairline }))
                .corner_radius(CornerRadius::same(7));
            if ui.add(btn).on_hover_text(format!("#{:02X}{:02X}{:02X}", sw[0], sw[1], sw[2])).clicked() {
                *rgb = sw;
                changed = true;
            }
        }
    });

    changed
}

pub fn build_app_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = (x as f32 - center).abs();
            let dy = (y as f32 - center).abs();
            let corner = (dx - 19.0).max(0.0).hypot((dy - 19.0).max(0.0));
            if corner > 12.0 {
                continue;
            }
            let mut r = 24u8;
            let mut g = 24u8;
            let mut b = 27u8;

            if corner > 10.6 {
                r = 68;
                g = 68;
                b = 76;
            }

            let fx = x as f32;
            let fy = y as f32;
            let in_v_l = (fx - (14.5 + (fy - 19.0) * 0.27)).abs() < 2.4 && (19.0..=45.0).contains(&fy);
            let in_v_r = (fx - (29.5 - (fy - 19.0) * 0.27)).abs() < 2.4 && (19.0..=45.0).contains(&fy);
            let in_i = (40.5..=45.5).contains(&fx) && (19.0..=45.0).contains(&fy);
            if in_v_l || in_v_r || in_i {
                r = 245;
                g = 245;
                b = 247;
            }

            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    egui::IconData { rgba, width: size as u32, height: size as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hsv_roundtrip_and_palette_contrast() {
        for orig in [[10, 132, 255], [255, 45, 120], [48, 209, 88], [240, 240, 245]] {
            let (h, s, v) = rgb_to_hsv(orig);
            let back = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!((orig[i] as i32 - back[i] as i32).abs() <= 2);
            }
        }
        assert_eq!(contrast_ink_for(Color32::from_rgb(245, 245, 247)), Color32::from_rgb(20, 20, 24));
        assert_eq!(contrast_ink_for(Color32::from_rgb(10, 132, 255)), Color32::WHITE);

        let light_pal = ThemePalette::from_settings(
            &ThemeSettings {
                mode: ThemeMode::System,
                ..Default::default()
            },
            true,
        );
        assert!(light_pal.is_light);
        assert!(light_pal.bg_base.r() > 220);
        assert!(light_pal.ink_primary.r() < 40);

        let mut st = ThemeSettings::default();
        st.apply_style_preset(&THEME_PRESETS[0]);
        assert_eq!(st.mode, ThemeMode::Custom);
        assert_eq!(st.accent_rgb, THEME_PRESETS[0].accent_rgb);
        assert_eq!(st.preset_wallpaper.as_deref(), THEME_PRESETS[0].wallpaper);
    }
}
