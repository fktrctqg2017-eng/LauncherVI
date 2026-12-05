use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Sense, Stroke,
    pos2, vec2,
};
use std::sync::Arc;

// Apple macOS Dark Mode calibrated neutral palette (zero neon, zero muddy gray, crisp hairlines)
pub const BG_BASE: Color32 = Color32::from_rgb(20, 20, 22);       // #141416
pub const BG_RAIL: Color32 = Color32::from_rgb(26, 26, 29);       // #1A1A1D
pub const BG_SURFACE: Color32 = Color32::from_rgb(32, 32, 36);    // #202024 (Grouped card)
pub const BG_ELEVATED: Color32 = Color32::from_rgb(44, 44, 50);   // #2C2C32 (Active thumb / hover)
pub const BG_RECESSED: Color32 = Color32::from_rgb(15, 15, 17);   // #0F0F11 (Segmented well / keycap)
pub const HAIRLINE: Color32 = Color32::from_rgb(46, 46, 52);      // #2E2E34 (1px Apple divider)
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgb(64, 64, 72);

// Restrained Apple System Accents
pub const CTA_BG: Color32 = Color32::from_rgb(245, 245, 247);     // #F5F5F7 Apple pure alabaster CTA
pub const CTA_INK: Color32 = Color32::from_rgb(20, 20, 22);       // #141416

pub const APPLE_GREEN: Color32 = Color32::from_rgb(48, 209, 88);  // #30D158
pub const APPLE_AMBER: Color32 = Color32::from_rgb(255, 159, 10); // #FF9F0A
pub const APPLE_RED: Color32 = Color32::from_rgb(255, 69, 58);    // #FF453A
pub const APPLE_BLUE: Color32 = Color32::from_rgb(10, 132, 255);  // #0A84FF

pub const INK_PRIMARY: Color32 = Color32::from_rgb(245, 245, 247);   // #F5F5F7
pub const INK_SECONDARY: Color32 = Color32::from_rgb(152, 152, 158); // #98989E
pub const INK_MUTED: Color32 = Color32::from_rgb(102, 102, 110);     // #66666E

pub fn display_family() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Configures crisp Cyrillic desktop typography (`Segoe UI` + `Segoe UI Semibold/Bold` + `Cascadia Mono`).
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
    ctx.set_theme(egui::Theme::Dark);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.slider_width = 160.0;
    style.spacing.interact_size.y = 26.0;
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG_BASE;
    style.visuals.window_fill = BG_SURFACE;
    style.visuals.extreme_bg_color = BG_RECESSED;
    style.visuals.faint_bg_color = BG_SURFACE;
    style.visuals.selection.bg_fill = BG_ELEVATED;
    style.visuals.selection.stroke = Stroke::new(1.0, INK_PRIMARY);
    style.visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, HAIRLINE);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 38, 43);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, HAIRLINE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 52, 59);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, HAIRLINE_STRONG);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(64, 64, 72);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, INK_SECONDARY);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(7);
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).family(display_family()).size(24.0).color(INK_PRIMARY));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).size(13.0).color(INK_SECONDARY));
}

pub fn group_header(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).family(bold_family()).size(12.5).color(INK_SECONDARY));
}

pub fn hairline(ui: &mut egui::Ui) {
    let rect = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
    ui.painter().rect_filled(rect, 0.0, HAIRLINE);
}

/// Renders an inset hairline divider typical of macOS System Settings grouped lists.
pub fn inset_hairline(ui: &mut egui::Ui) {
    let rect = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
    let line = egui::Rect::from_min_max(pos2(rect.left() + 16.0, rect.top()), pos2(rect.right() - 16.0, rect.bottom()));
    ui.painter().rect_filled(line, 0.0, HAIRLINE);
}

/// Renders a macOS System Settings grouped container card (`12px` radius, calm `1px` border).
pub fn settings_group(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, HAIRLINE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add_contents(ui);
        });
}

/// Renders a single row inside `settings_group`: label + optional subtitle on left, custom control on right.
pub fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    divider: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
    setting_row_tagged(ui, title, None, subtitle, divider, control);
}

/// Renders a single row inside `settings_group` with an optional impact badge pill (`(label, color)`).
pub fn setting_row_tagged(
    ui: &mut egui::Ui,
    title: &str,
    badge: Option<(&str, Color32)>,
    subtitle: Option<&str>,
    divider: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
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
                            ui.add(egui::Label::new(RichText::new(title).size(13.0).color(INK_PRIMARY)).wrap());
                            if let Some((tag, col)) = badge {
                                let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 26);
                                let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 90));
                                egui::Frame::new()
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(tag).size(10.0).color(col));
                                    });
                            }
                        });
                        if let Some(sub) = subtitle {
                            ui.add(egui::Label::new(RichText::new(sub).size(11.5).color(INK_MUTED)).wrap());
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
            });
        });
}

/// Draws a clean 6px status indicator dot followed by crisp text.
pub fn status_dot(ui: &mut egui::Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.3, color);
        ui.label(RichText::new(text).size(12.0).color(INK_SECONDARY));
    });
}

/// Renders an authentic Apple iOS/macOS capsule toggle switch.
pub fn apple_switch(ui: &mut egui::Ui, value: &mut bool) -> bool {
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
        APPLE_GREEN
    } else if resp.hovered() {
        Color32::from_rgb(68, 68, 76)
    } else {
        Color32::from_rgb(54, 54, 60)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 11.0, bg);
    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), how_on);
    painter.circle_filled(pos2(knob_x, rect.center().y), 8.5, Color32::WHITE);
    changed
}

/// Shared renderer for Apple macOS UISegmentedControl.
fn segmented_index(ui: &mut egui::Ui, labels: &[&str], active_idx: Option<usize>) -> Option<usize> {
    let mut clicked = None;
    let font = egui::FontId::new(12.0, bold_family());
    let widths: Vec<f32> = labels
        .iter()
        .map(|lbl| {
            let g = ui.painter().layout_no_wrap((*lbl).to_owned(), font.clone(), INK_PRIMARY);
            (g.size().x + 20.0).max(46.0)
        })
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + 6.0;
    let (outer, _) = ui.allocate_exact_size(vec2(total_w, 28.0), Sense::hover());
    ui.painter().rect(outer, 8.0, BG_RECESSED, Stroke::new(1.0, HAIRLINE), egui::StrokeKind::Inside);

    let mut x = outer.left() + 3.0;
    for (idx, lbl) in labels.iter().enumerate() {
        let w = widths[idx];
        let seg = egui::Rect::from_min_max(pos2(x, outer.top() + 3.0), pos2(x + w, outer.bottom() - 3.0));
        let resp = ui.interact(seg, ui.scope_id().with(("seg", idx, *lbl)), Sense::click());
        let active = active_idx == Some(idx);
        if active {
            ui.painter().rect(
                seg,
                6.0,
                BG_ELEVATED,
                Stroke::new(1.0, Color32::from_rgb(68, 68, 76)),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(seg, 6.0, Color32::from_rgb(28, 28, 32));
        }
        let col = if active || resp.hovered() { INK_PRIMARY } else { INK_SECONDARY };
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

/// Renders a quiet rounded action button sized cleanly for System Settings rows.
pub fn row_action_button(ui: &mut egui::Ui, label: &str, color: Color32) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(color))
            .fill(Color32::from_rgb(40, 40, 46))
            .stroke(Stroke::new(1.0, HAIRLINE_STRONG))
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
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fill = if !enabled {
        Color32::from_rgb(56, 56, 62)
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
        if enabled { ink } else { INK_MUTED },
    );
    resp
}

/// Renders the primary authoritative alabaster Apple CTA button cleanly centered.
pub fn apple_cta_button(ui: &mut egui::Ui, label: &str, size: egui::Vec2, enabled: bool) -> egui::Response {
    paint_cta_button(ui, label, size, CTA_BG, Color32::WHITE, CTA_INK, enabled)
}

/// Renders a cleanly centered danger CTA button (for stopping an active session).
pub fn apple_danger_button(ui: &mut egui::Ui, label: &str, size: egui::Vec2) -> egui::Response {
    paint_cta_button(ui, label, size, APPLE_RED, Color32::from_rgb(255, 92, 82), Color32::WHITE, true)
}

/// Draws a clean 1.4px geometric sidebar glyph matching Apple SF Symbols restraint.
pub fn paint_sidebar_glyph(painter: &egui::Painter, rect: egui::Rect, idx: usize, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.4, color);
    match idx {
        // Play triangle
        0 => {
            let pts = vec![pos2(c.x - 3.5, c.y - 4.5), pos2(c.x + 4.5, c.y), pos2(c.x - 3.5, c.y + 4.5)];
            painter.add(egui::Shape::closed_line(pts, s));
        }
        // Horizontal sliders
        1 => {
            for (dy, kx) in [(-3.5, c.x - 1.5), (0.5, c.x + 2.0), (4.5, c.x - 2.5)] {
                painter.line_segment([pos2(c.x - 5.5, c.y + dy), pos2(c.x + 5.5, c.y + dy)], s);
                painter.circle_filled(pos2(kx, c.y + dy), 1.8, color);
            }
        }
        // Display monitor
        2 => {
            let scr = egui::Rect::from_center_size(pos2(c.x, c.y - 1.0), vec2(11.5, 8.5));
            painter.rect_stroke(scr, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([pos2(c.x - 3.0, c.y + 5.2), pos2(c.x + 3.0, c.y + 5.2)], s);
        }
        // Keyboard / control keycap
        3 => {
            let kb = egui::Rect::from_center_size(c, vec2(11.5, 9.0));
            painter.rect_stroke(kb, 2.2, s, egui::StrokeKind::Middle);
            painter.line_segment([pos2(c.x - 3.0, c.y + 1.5), pos2(c.x + 3.0, c.y + 1.5)], s);
            painter.circle_filled(pos2(c.x - 2.5, c.y - 1.5), 0.9, color);
            painter.circle_filled(pos2(c.x + 2.5, c.y - 1.5), 0.9, color);
        }
        // Stacked layers
        4 => {
            for dy in [-3.2, 0.2, 3.6] {
                painter.line_segment([pos2(c.x - 5.5, c.y + dy), pos2(c.x, c.y + dy + 1.8)], s);
                painter.line_segment([pos2(c.x, c.y + dy + 1.8), pos2(c.x + 5.5, c.y + dy)], s);
            }
        }
        // Pulse waveform (Logs & Diagnostics)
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
        // Precision settings gear
        _ => {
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
    }
}

/// Renders a clean Apple-style horizontal slider with filled track, circular thumb, and monospace readout.
fn paint_slider(ui: &mut egui::Ui, norm: &mut f32, readout: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (readout_box, _) = ui.allocate_exact_size(vec2(68.0, 24.0), Sense::hover());
        ui.painter().rect(readout_box, 6.0, BG_RECESSED, Stroke::new(1.0, HAIRLINE), egui::StrokeKind::Inside);
        ui.painter().text(
            readout_box.center(),
            egui::Align2::CENTER_CENTER,
            readout,
            egui::FontId::monospace(11.5),
            INK_PRIMARY,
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
        painter.rect_filled(rail, 2.0, Color32::from_rgb(52, 52, 58));

        let kx = egui::lerp(x0..=x1, norm.clamp(0.0, 1.0));
        let fill = egui::Rect::from_min_max(pos2(x0, cy - 2.0), pos2(kx, cy + 2.0));
        painter.rect_filled(fill, 2.0, INK_PRIMARY);

        let r = if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 };
        painter.circle_filled(pos2(kx, cy), r, Color32::WHITE);
        painter.circle_stroke(pos2(kx, cy), r, Stroke::new(1.0, Color32::from_rgb(40, 40, 45)));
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

/// Draws a restrained monochrome KPI readout inside a clean summary strip.
pub fn kpi_metric(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(value).family(display_family()).size(21.0).color(accent));
        ui.label(RichText::new(label).size(11.5).color(INK_MUTED));
    });
}

/// Draws a clean Apple Health-style monochrome + semantic FPS area & line chart.
pub fn fps_sparkline(ui: &mut egui::Ui, fps: &[f32], frame_ms: &[f32]) {
    let desired = vec2(ui.available_width().max(260.0), 132.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(12), BG_SURFACE, Stroke::new(1.0, HAIRLINE), egui::StrokeKind::Inside);

    if fps.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Нет замеров кадрового времени в выбранном журнале",
            egui::FontId::proportional(12.5),
            INK_MUTED,
        );
        return;
    }

    let inner = rect.shrink2(vec2(16.0, 14.0));
    let raw_max = fps.iter().copied().reduce(f32::max).unwrap_or(60.0);
    let max_fps = (raw_max * 1.12).max(75.0);

    let y_60 = inner.bottom() - (60.0 / max_fps).clamp(0.0, 1.0) * inner.height();
    painter.line_segment(
        [pos2(inner.left(), y_60), pos2(inner.right(), y_60)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(48, 209, 88, 90)),
    );
    painter.text(
        pos2(inner.left(), (y_60 - 3.0).min(inner.bottom() - 2.0)),
        egui::Align2::LEFT_BOTTOM,
        "60 FPS",
        egui::FontId::monospace(10.0),
        APPLE_GREEN,
    );
    painter.text(
        pos2(inner.right(), inner.top()),
        egui::Align2::RIGHT_TOP,
        format!("{max_fps:.0} FPS"),
        egui::FontId::monospace(10.0),
        INK_MUTED,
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
            APPLE_RED
        } else if val < 48.0 {
            APPLE_AMBER
        } else {
            Color32::from_rgba_unmultiplied(245, 245, 247, 56)
        };
        painter.rect_filled(bar_rect, 2.0, col);

        if resp.hovered()
            && let Some(pointer) = resp.hover_pos()
            && (pointer.x - center_x).abs() <= slot_w * 0.5
        {
            painter.line_segment(
                [pos2(center_x, inner.top()), pos2(center_x, inner.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 245, 247, 70)),
            );
            painter.circle_filled(pos2(center_x, top_y), 4.5, INK_PRIMARY);
            resp.clone().on_hover_text(format!("{val:.1} FPS ({ms:.1} мс/кадр)"));
        }
    }

    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.8, INK_PRIMARY)));
        if count <= 40 {
            for pt in pts {
                painter.circle_filled(pt, 3.0, BG_BASE);
                painter.circle_stroke(pt, 3.0, Stroke::new(1.5, INK_PRIMARY));
            }
        }
    }
}

/// Renders a sleek Apple-minimalist Telegram pill button with a painted paper-plane icon.
pub fn telegram_pill_button(ui: &mut egui::Ui) -> bool {
    let size = vec2(96.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(38, 49, 64)
    } else {
        Color32::from_rgb(28, 35, 45)
    };
    let border = if resp.hovered() {
        Color32::from_rgb(64, 128, 192)
    } else {
        Color32::from_rgb(46, 66, 88)
    };
    ui.painter().rect(rect, CornerRadius::same(13), bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);

    // Crisp vector paper-plane icon
    let ic = pos2(rect.left() + 15.0, rect.center().y);
    let plane_col = Color32::from_rgb(56, 178, 248);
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
        INK_PRIMARY,
    );
    resp.clicked()
}

/// Renders a crisp Apple-style selectable option row with radio indicator, title, and subtitle.
pub fn apple_radio_row(
    ui: &mut egui::Ui,
    selected: bool,
    title: &str,
    subtitle: &str,
    positive_accent: bool,
) -> egui::Response {
    let w = ui.available_width();
    let h = 54.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let accent = if positive_accent { APPLE_GREEN } else { APPLE_RED };
    let (fill, stroke) = if selected {
        let tint = if positive_accent {
            Color32::from_rgba_unmultiplied(48, 209, 88, 26)
        } else {
            Color32::from_rgba_unmultiplied(255, 69, 58, 26)
        };
        (tint, Stroke::new(1.2, accent))
    } else if resp.hovered() {
        (Color32::from_rgb(44, 44, 50), Stroke::new(1.0, HAIRLINE_STRONG))
    } else {
        (BG_RECESSED, Stroke::new(1.0, HAIRLINE))
    };

    let p = ui.painter();
    p.rect(rect, CornerRadius::same(11), fill, stroke, egui::StrokeKind::Inside);

    let radio_center = pos2(rect.left() + 22.0, rect.center().y);
    if selected {
        p.circle_filled(radio_center, 8.5, accent);
        p.circle_filled(radio_center, 3.2, Color32::WHITE);
    } else {
        p.circle_stroke(radio_center, 8.5, Stroke::new(1.4, INK_MUTED));
    }

    p.text(
        pos2(rect.left() + 42.0, rect.top() + 18.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::new(13.5, bold_family()),
        INK_PRIMARY,
    );
    p.text(
        pos2(rect.left() + 42.0, rect.top() + 36.5),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(11.5),
        INK_SECONDARY,
    );
    resp
}

/// Renders a crisp `Beta` badge with a custom Apple-style hover popover explaining its Beta status.
pub fn beta_badge_with_popover(ui: &mut egui::Ui, id_salt: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 20.0), Sense::hover());
    let fill = if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 159, 10, 46)
    } else {
        Color32::from_rgba_unmultiplied(255, 159, 10, 26)
    };
    let stroke_col = Color32::from_rgba_unmultiplied(255, 159, 10, 115);
    ui.painter().rect(rect, CornerRadius::same(10), fill, Stroke::new(1.0, stroke_col), egui::StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Beta",
        egui::FontId::new(10.5, bold_family()),
        APPLE_AMBER,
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
                    .fill(Color32::from_rgb(36, 36, 42))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(76, 76, 86)))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.set_max_width(pop_w - 28.0);
                        ui.horizontal(|ui| {
                            status_dot(ui, APPLE_AMBER, "");
                            ui.add_space(-6.0);
                            ui.label(RichText::new("Beta-функция").family(bold_family()).size(12.5).color(INK_PRIMARY));
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Эта функция Beta, помеченная разработчиком, означает, что она находится в разработке и может работать неправильно.")
                                    .size(11.5)
                                    .color(INK_SECONDARY),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

/// Paints a crisp Apple squircle emblem (`VI`) at arbitrary logical size for the About window.
pub fn paint_app_emblem(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same((size * 0.24) as u8),
        Color32::from_rgb(28, 28, 32),
        Stroke::new(1.0, Color32::from_rgb(72, 72, 82)),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "VI",
        egui::FontId::new(size * 0.42, display_family()),
        INK_PRIMARY,
    );
}

/// Returns frosted semi-opaque card background when a custom wallpaper is active.
pub fn card_fill(has_wallpaper: bool) -> Color32 {
    if has_wallpaper {
        Color32::from_rgba_unmultiplied(24, 24, 28, 224)
    } else {
        BG_SURFACE
    }
}

/// Loads PNG/JPG/WebP wallpaper safely, caps to 1920x1080, and uploads an egui texture.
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

/// Paints a custom wallpaper inside `rect` with aspect-fill (cover) UV cropping plus a dark scrim.
pub fn paint_background_cover(painter: &egui::Painter, rect: egui::Rect, tex: &egui::TextureHandle, dim: f32) {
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
    let alpha = (dim.clamp(0.25, 0.96) * 255.0).round() as u8;
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(16, 16, 18, alpha));
}

/// Generates a crisp 64x64 Apple-style monochrome squircle app icon (`VI`).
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
