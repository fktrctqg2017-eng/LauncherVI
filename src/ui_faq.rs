use crate::faq::{FAQ_ITEMS, FaqCategory, FaqJump, filter_faq};
use crate::theme::{
    self, bold_family, card_fill, page_title, row_action_button, settings_group, status_dot,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

pub fn render_faq_tab(
    ui: &mut egui::Ui,
    category: &mut FaqCategory,
    query: &mut String,
    has_bg: bool,
) -> Option<FaqJump> {
    let pal = theme::palette();
    let mut jump_to: Option<FaqJump> = None;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            page_title(
                ui,
                "F.A.Q и Справка",
                "Подробный справочник по всем функциям лаунчера, оптимизации, сохранениям и решению проблем.",
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("Статей: {}", FAQ_ITEMS.len()))
                    .monospace()
                    .size(12.0)
                    .color(pal.ink_muted),
            );
        });
    });
    ui.add_space(14.0);

    // Search + category chips
    settings_group(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Поиск по справке:").size(12.5).color(pal.ink_secondary));
                    let edit = egui::TextEdit::singleline(query)
                        .desired_width((ui.available_width() - 96.0).max(200.0))
                        .hint_text("fps, вирус, preload, сохранения, 0x8007000E, геймпад...");
                    ui.add(edit);
                    if !query.is_empty() && row_action_button(ui, "Очистить", pal.ink_secondary) {
                        query.clear();
                    }
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for &(cat, label) in &FaqCategory::ALL {
                        let active = *category == cat;
                        let fill = if active { pal.accent } else { pal.bg_recessed };
                        let txt_col = if active { pal.cta_ink } else { pal.ink_secondary };
                        let btn = egui::Button::new(RichText::new(label).size(12.0).color(txt_col))
                            .fill(fill)
                            .stroke(Stroke::new(1.0, if active { pal.accent } else { pal.hairline }))
                            .corner_radius(CornerRadius::same(8));
                        if ui.add(btn).clicked() {
                            *category = cat;
                        }
                    }
                });
            });
        });
    });

    ui.add_space(14.0);
    let results = filter_faq(*category, query);
    if results.is_empty() {
        settings_group(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::same(18)).show(ui, |ui| {
                status_dot(ui, pal.amber, "По вашему запросу ничего не найдено — попробуйте другое ключевое слово или выберите категорию «Всё».");
            });
        });
        return None;
    }

    for item in results {
        egui::Frame::new()
            .fill(card_fill(has_bg))
            .stroke(Stroke::new(1.0, pal.hairline))
            .corner_radius(CornerRadius::same(pal.radius))
            .inner_margin(egui::Margin::symmetric(16, 13))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2((ui.available_width() - 120.0).max(240.0), 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(item.question)
                                        .family(bold_family())
                                        .size(13.5)
                                        .color(pal.ink_primary),
                                )
                                .wrap(),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let badge_bg = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 28);
                        let badge_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 95));
                        egui::Frame::new()
                            .fill(badge_bg)
                            .stroke(badge_stroke)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                ui.label(RichText::new(item.badge).size(10.5).color(pal.accent));
                            });
                    });
                });
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(RichText::new(item.answer).size(12.5).color(pal.ink_secondary)).wrap(),
                );
                if let Some((target, btn_lbl)) = item.jump {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if row_action_button(ui, btn_lbl, pal.accent) {
                            jump_to = Some(target);
                        }
                    });
                }
            });
        ui.add_space(10.0);
    }

    jump_to
}
