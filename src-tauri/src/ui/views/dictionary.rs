//! Exact Wispr Flow **Dictionary** UX (`hub.scss` Modules 324 & 144):
//! - Clean serif header row with right-aligned search field & `Add Word` pill CTA
//! - Animated underline tabs (`All Words` | `Settings`)
//! - Single rounded `16px` embedded table with `1px` hairline dividers & hover-revealed icon actions
//! - Authentic `.emptyContainer` soft tertiary card when empty

use super::{DictTab, ViewState};
use crate::shortcut;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, mix_color, Palette};
use crate::ui::widgets::{self, ButtonVariant};
use eframe::egui::{self, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui};

pub fn render(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;

    // Header row: title left, search + Add Word right
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Dictionary")
                .family(theme::serif_family())
                .size(30.0)
                .color(p.foreground),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::wispr_button(ui, p, "Add Word", ButtonVariant::Primary, true).clicked() {
                if vs.dict_tab != DictTab::Words {
                    vs.dict_tab = DictTab::Words;
                    vs.dict_adding = true;
                } else {
                    vs.dict_adding = !vs.dict_adding;
                }
            }
            if vs.dict_tab == DictTab::Words {
                ui.add_space(6.0);
                widgets::search_field(ui, p, &mut vs.dict_search, "Search words...", 190.0);
            }
        });
    });
    ui.add_space(10.0);

    // Module 144 animated underline tabs
    let words_label = format!("All Words  {}", s.custom_words.len());
    let tabs = [
        (DictTab::Words, words_label.as_str()),
        (DictTab::Settings, "Matching"),
    ];
    if let Some(next) = widgets::underline_tabs(ui, p, "dict_tabs", &tabs, vs.dict_tab) {
        vs.dict_tab = next;
    }
    ui.add_space(16.0);

    match vs.dict_tab {
        DictTab::Settings => {
            widgets::setting_row(
                ui,
                p,
                "Correction Threshold",
                "Fuzzy match sensitivity. Lower values require closer spelling (stricter); higher values match more loosely.",
                |ui| {
                    let mut thr = s.word_correction_threshold as f32;
                    if widgets::wispr_slider(ui, p, "dict_thr", &mut thr, 0.0, 1.0, 160.0) {
                        let val = thr as f64;
                        bridge::run_settings_action(move |app| shortcut::change_word_correction_threshold_setting(app, val));
                    }
                },
            );
            return;
        }
        DictTab::Words => {}
    }

    // Inline add composer (opens on Add Word click, submits on Enter or Add)
    if vs.dict_adding {
        let box_w = (ui.available_width() - 2.0).max(200.0);
        egui::Frame::NONE
            .fill(p.background_tertiary)
            .stroke(Stroke::new(1.0, p.border_strong))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width((box_w - 28.0).max(160.0));
                ui.horizontal(|ui| {
                    let input_w = (box_w - 200.0).max(160.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut vs.custom_word_draft)
                            .desired_width(input_w)
                            .hint_text("e.g. Saystroke, Kubeconfig, colleague name..."),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let add = widgets::wispr_button(ui, p, "Add", ButtonVariant::Primary, true).clicked();
                    if widgets::wispr_button(ui, p, "Cancel", ButtonVariant::Ghost, true).clicked() {
                        vs.dict_adding = false;
                        vs.custom_word_draft.clear();
                    }
                    if enter || add {
                        let word = vs.custom_word_draft.trim().to_string();
                        if !word.is_empty() {
                            bridge::add_custom_word(word);
                            vs.custom_word_draft.clear();
                            resp.request_focus();
                        }
                    }
                });
            });
        ui.add_space(14.0);
    }

    let query = vs.dict_search.trim().to_lowercase();
    let filtered: Vec<&String> = s
        .custom_words
        .iter()
        .filter(|w| query.is_empty() || w.to_lowercase().contains(&query))
        .collect();

    if filtered.is_empty() {
        // Exact Module 324 .emptyContainer
        let empty_w = (ui.available_width() - 48.0).max(180.0);
        egui::Frame::NONE
            .fill(p.background_tertiary)
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::symmetric(24, 42))
            .show(ui, |ui| {
                ui.set_width(empty_w);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(if s.custom_words.is_empty() {
                            "No words yet"
                        } else {
                            "No matching words"
                        })
                        .size(16.0)
                        .strong()
                        .color(p.foreground),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Teach Saystroke names, acronyms, and terms so transcripts spell them right.")
                            .size(13.5)
                            .color(p.foreground_tertiary),
                    );
                    if s.custom_words.is_empty() && !vs.dict_adding {
                        ui.add_space(14.0);
                        if widgets::wispr_button(ui, p, "Add your first word", ButtonVariant::Secondary, true).clicked() {
                            vs.dict_adding = true;
                        }
                    }
                });
            });
        return;
    }

    // Single rounded `16px` table (Module 324 .table)
    let table_w = (ui.available_width() - 2.0).max(200.0);
    let count = filtered.len();
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(table_w);
            ui.set_max_width(table_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            for (idx, word) in filtered.into_iter().enumerate() {
                let row_id = Id::new(("dict_word_row", idx, word));
                let last_rect = ui.data(|d| d.get_temp::<Rect>(row_id));
                let any_popup = ui.memory(|m| m.any_popup_open());
                let is_hovered = !any_popup && last_rect.is_some_and(|r| ui.rect_contains_pointer(r));
                let hover_t = ui.ctx().animate_bool_responsive(row_id.with("hov"), is_hovered);
                let row_bg = mix_color(p.card, p.background_tertiary, hover_t);
                let rounding = match (idx == 0, idx + 1 == count) {
                    (true, true) => CornerRadius::same(15),
                    (true, false) => CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 },
                    (false, true) => CornerRadius { nw: 0, ne: 0, sw: 15, se: 15 },
                    (false, false) => CornerRadius::ZERO,
                };

                let resp = egui::Frame::NONE
                    .fill(row_bg)
                    .corner_radius(rounding)
                    .inner_margin(egui::Margin { left: 16, right: 10, top: 12, bottom: 12 })
                    .show(ui, |ui| {
                        ui.set_width((table_w - 26.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(word).size(14.0).color(p.foreground));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if widgets::icon_action_btn(ui, p, ("d_del", idx, word), Icon::Trash, "Remove", hover_t, Some(p.destructive)) {
                                    bridge::remove_custom_word(word.clone());
                                }
                                if widgets::icon_action_btn(ui, p, ("d_copy", idx, word), Icon::Copy, "Copy", hover_t, None) {
                                    ui.ctx().copy_text(word.clone());
                                    bridge::push_event(bridge::BackendEvent::ActionFeedback {
                                        ok: true,
                                        message: "Copied term".into(),
                                    });
                                }
                            });
                        });
                    });
                ui.data_mut(|d| d.insert_temp(row_id, resp.response.rect));

                if idx + 1 < count {
                    let (dr, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), Sense::hover());
                    ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                }
            }
        });
    let _ = StrokeKind::Inside;
}
