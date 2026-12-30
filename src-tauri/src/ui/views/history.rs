//! Exact Wispr Flow **History** UX (`hub.scss` Modules 206 & 144):
//! - Clean serif header row with right-aligned search field & `Transcribe File` action
//! - Animated underline tabs (`All` | `Saved` | `Diffs`)
//! - Chronological day-grouped `16px` hairline tables with hover-revealed Lucide icon actions

use super::{HistoryTab, ViewState};
use crate::managers::transcription_jobs::TranscriptionJob;
use crate::settings::RecordingRetentionPeriod;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Palette};
use crate::ui::widgets::{self, ButtonVariant};
use eframe::egui::{self, CornerRadius, Id, Ui};
use std::collections::HashMap;
use std::time::{Duration, Instant};

fn is_diff_entry(e: &crate::managers::history::HistoryEntry) -> bool {
    e.post_processed_text.as_deref().is_some_and(|pp| {
        !pp.trim().is_empty() && !pp.split_whitespace().eq(e.transcription_text.split_whitespace())
    })
}

pub fn render_header(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    // Header row: title left, search + action right
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("History")
                .family(theme::serif_family())
                .size(30.0)
                .color(p.foreground),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::wispr_button(ui, p, "Transcribe File", ButtonVariant::Primary, true).clicked() {
                // Run native file picker off the UI thread so the window and Flow Bar never freeze.
                std::thread::spawn(|| {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Audio / Video",
                            &["wav", "mp3", "m4a", "flac", "ogg", "opus", "webm", "mp4", "aiff"],
                        )
                        .pick_file()
                    {
                        bridge::transcribe_file(path);
                    }
                });
            }
            ui.add_space(6.0);
            widgets::search_field(ui, p, &mut vs.history_search, "Search transcripts...", 220.0);
        });
    });
    ui.add_space(10.0);

    let total_count = snap.history.len();
    let saved_count = snap.history.iter().filter(|e| e.saved).count();
    let diffs_count = snap.history.iter().filter(|e| is_diff_entry(e)).count();

    let all_label = format!("All  {total_count}");
    let saved_label = format!("Saved  {saved_count}");
    let diffs_label = format!("Polished Diffs  {diffs_count}");

    // Module 144 animated underline tabs with right-aligned Clear All action
    let tabs = [
        (HistoryTab::All, all_label.as_str()),
        (HistoryTab::Saved, saved_label.as_str()),
        (HistoryTab::Diffs, diffs_label.as_str()),
    ];
    let confirm_id = Id::new("history_clear_all_confirm_at");
    let armed_at: Option<Instant> = ui.data(|d| d.get_temp(confirm_id));
    let is_armed = armed_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
    if armed_at.is_some() && !is_armed {
        ui.data_mut(|d| d.remove::<Instant>(confirm_id));
    }

    let tabs_top = ui.cursor().top();
    if let Some(next) = widgets::underline_tabs(ui, p, "history_tabs", &tabs, vs.history_tab) {
        vs.history_tab = next;
    }
    let tabs_bottom = ui.min_rect().bottom();

    if !snap.history.is_empty() {
        let row_h = (tabs_bottom - tabs_top).max(30.0);
        let right_x = ui.max_rect().right();
        let mid_y = tabs_top + row_h * 0.5 - 1.0;
        let btn_area = egui::Rect::from_min_max(
            egui::Pos2::new(right_x - 190.0, tabs_top),
            egui::Pos2::new(right_x, tabs_bottom - 2.0),
        );
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(btn_area)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if is_armed {
                    let confirm_btn = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new("Confirm clear")
                                    .size(12.0)
                                    .strong()
                                    .color(p.destructive),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if confirm_btn.clicked() {
                        ui.data_mut(|d| d.remove::<Instant>(confirm_id));
                        bridge::clear_all_history();
                    }
                    let cancel_btn = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new("Cancel")
                                    .size(12.0)
                                    .color(p.foreground_tertiary),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if cancel_btn.clicked() {
                        ui.data_mut(|d| d.remove::<Instant>(confirm_id));
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                } else {
                    let (cr, cresp) = ui.allocate_exact_size(egui::vec2(78.0, 24.0), egui::Sense::click());
                    let col = if cresp.hovered() {
                        p.destructive
                    } else {
                        p.foreground_tertiary
                    };
                    crate::ui::icons::paint(
                        ui.painter(),
                        egui::Pos2::new(cr.left() + 8.0, mid_y),
                        13.0,
                        Icon::Trash,
                        col,
                        1.5,
                    );
                    ui.painter().text(
                        egui::Pos2::new(cr.left() + 20.0, mid_y),
                        egui::Align2::LEFT_CENTER,
                        "Clear All",
                        egui::FontId::proportional(12.0),
                        col,
                    );
                    if cresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if cresp.on_hover_text("Delete all history entries and voice files").clicked() {
                        ui.data_mut(|d| d.insert_temp(confirm_id, Instant::now()));
                    }
                }
            },
        );
    }
}

pub fn render_body(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    jobs: &HashMap<i64, TranscriptionJob>,
    playing_entry_id: Option<i64>,
) {
    let total_count = snap.history.len();
    let query = vs.history_search.trim().to_lowercase();
    let filtered: Vec<_> = snap
        .history
        .iter()
        .filter(|e| match vs.history_tab {
            HistoryTab::All => true,
            HistoryTab::Saved => e.saved,
            HistoryTab::Diffs => is_diff_entry(e),
        })
        .filter(|e| {
            if query.is_empty() {
                return true;
            }
            e.transcription_text.to_lowercase().contains(&query)
                || e.post_processed_text
                    .as_deref()
                    .is_some_and(|t| t.to_lowercase().contains(&query))
                || e.title.to_lowercase().contains(&query)
                || e.source_name
                    .as_deref()
                    .is_some_and(|s| s.to_lowercase().contains(&query))
                || e.language
                    .as_deref()
                    .is_some_and(|l| l.to_lowercase().contains(&query))
        })
        .collect();

    if filtered.is_empty() {
        egui::Frame::NONE
            .fill(p.background_tertiary)
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::symmetric(24, 38))
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 48.0).max(180.0));
                ui.vertical_centered(|ui| {
                    let msg = if snap.history.is_empty() {
                        if snap.settings.recording_retention_period == RecordingRetentionPeriod::DontSave {
                            "History saving is turned off"
                        } else {
                            "No dictations yet"
                        }
                    } else if vs.history_tab == HistoryTab::Saved {
                        "No saved dictations"
                    } else if vs.history_tab == HistoryTab::Diffs {
                        "No post-processed diffs yet"
                    } else {
                        "No matching transcripts"
                    };
                    ui.label(egui::RichText::new(msg).size(15.5).strong().color(p.foreground));
                    ui.add_space(4.0);
                    let hint = if snap.history.is_empty()
                        && snap.settings.recording_retention_period == RecordingRetentionPeriod::DontSave
                    {
                        "Voice files and transcripts are not saved. Change this in Settings → Advanced → Recording Retention."
                    } else {
                        "Hover any dictation row to copy, play audio, star, retry, or delete."
                    };
                    ui.label(
                        egui::RichText::new(hint)
                            .size(13.0)
                            .color(p.foreground_tertiary),
                    );
                });
            });
        if snap.has_more_history && !query.is_empty() {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                if widgets::wispr_button(
                    ui,
                    p,
                    &format!("Load More ({total_count} loaded)"),
                    ButtonVariant::Ghost,
                    true,
                )
                .clicked()
                {
                    bridge::load_more_history();
                }
            });
        }
        return;
    }

    let show_diffs = vs.history_tab == HistoryTab::Diffs || vs.history_tab == HistoryTab::All;
    widgets::dictation_day_groups(ui, p, "history", &filtered, show_diffs, Some(jobs), playing_entry_id, None);

    if snap.has_more_history {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            if widgets::wispr_button(
                ui,
                p,
                &format!("Load More ({total_count} loaded)"),
                ButtonVariant::Ghost,
                true,
            )
            .clicked()
            {
                bridge::load_more_history();
            }
        });
    }
}
