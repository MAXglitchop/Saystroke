//! Cozy Spokenly-inspired **Home** dictation tracker backed by Handy's
//! privacy-safe persistent `stats.json` (tracks totals, streaks, speaking pace,
//! time saved, and Top Apps even when **Don't save history** is active or after
//! **Clear All** wipes `history.db`).

use super::{NavSection, ViewState};
use crate::stats::{day_level, format_duration_smart, format_number, split_duration_hero};
use crate::ui::bridge::AppSnapshot;
use crate::ui::focused_app;
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Palette};
use crate::ui::widgets::{self, ButtonVariant};
use chrono::{Datelike, Duration, Local, NaiveDate, Timelike};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, Id, Pos2, Rect, Sense, Stroke, TextureOptions, Ui,
};
use std::f32::consts::PI;

struct HomeTheme {
    card_bg: Color32,
    card_border: Color32,
    accent: Color32,
    accent_glow: Color32,
    track_col: Color32,
    typing_bar: Color32,
    bright: Color32,
    muted: Color32,
    subtle: Color32,
    green_bg: Color32,
    green_border: Color32,
    green_fg: Color32,
    trophy_pill_bg: Color32,
    trophy_pill_border: Color32,
    trophy_pill_fg: Color32,
    pad_x: f32,
    pad_y: f32,
}

impl HomeTheme {
    fn from_palette(p: &Palette, spacious: bool) -> Self {
        let (pad_x, pad_y) = if spacious { (22.0, 20.0) } else { (18.0, 16.0) };
        if p.is_dark {
            Self {
                card_bg: p.card,
                card_border: p.border,
                accent: Color32::from_rgb(0xa9, 0x82, 0xd6),
                accent_glow: Color32::from_rgb(0xc8, 0xac, 0xe8),
                track_col: Color32::from_rgb(0x35, 0x30, 0x2a),
                typing_bar: Color32::from_rgb(0x7a, 0x72, 0x67),
                bright: p.foreground,
                muted: Color32::from_rgb(0xa3, 0x9a, 0x8d),
                subtle: Color32::from_rgb(0x78, 0x70, 0x66),
                green_bg: Color32::from_rgb(0x1c, 0x36, 0x27),
                green_border: Color32::from_rgb(0x28, 0x52, 0x3b),
                green_fg: Color32::from_rgb(0x4c, 0xd9, 0x8a),
                trophy_pill_bg: Color32::from_rgb(0x33, 0x2e, 0x28),
                trophy_pill_border: Color32::from_rgb(0x43, 0x3d, 0x35),
                trophy_pill_fg: Color32::from_rgb(0xb8, 0xaf, 0xa1),
                pad_x,
                pad_y,
            }
        } else {
            Self {
                card_bg: p.card,
                card_border: p.border,
                accent: Color32::from_rgb(0x7d, 0x53, 0xa6),
                accent_glow: Color32::from_rgb(0xa4, 0x80, 0xc8),
                track_col: Color32::from_rgb(0xe5, 0xdc, 0xca),
                typing_bar: Color32::from_rgb(0x8f, 0x86, 0x78),
                bright: p.foreground,
                muted: Color32::from_rgb(0x63, 0x5a, 0x4e),
                subtle: Color32::from_rgb(0x8a, 0x80, 0x72),
                green_bg: Color32::from_rgb(0xdc, 0xf1, 0xe1),
                green_border: Color32::from_rgb(0xbc, 0xdf, 0xc4),
                green_fg: Color32::from_rgb(0x19, 0x6f, 0x3b),
                trophy_pill_bg: Color32::from_rgb(0xe8, 0xdf, 0xce),
                trophy_pill_border: Color32::from_rgb(0xd5, 0xc9, 0xb4),
                trophy_pill_fg: Color32::from_rgb(0x5c, 0x53, 0x47),
                pad_x,
                pad_y,
            }
        }
    }
}

pub fn render(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    playing_entry_id: Option<i64>,
    display_wpm: f32,
    nav: &mut NavSection,
) {
    let s = &snap.settings;
    let today = Local::now().date_naive();
    let stats = snap.stats.compute(today);

    let is_cloud = s.stt_mode == crate::settings::SttMode::Cloud;
    let has_active_engine = if is_cloud {
        s.cloud_stt_ready()
    } else {
        !s.selected_model.is_empty()
    };
    let shortcut_str = s
        .bindings
        .get("transcribe")
        .map(|b| b.current_binding.as_str())
        .unwrap_or("Ctrl+Space");

    let hour = Local::now().hour();
    let greeting = if hour < 12 {
        "Good morning"
    } else if hour < 18 {
        "Good afternoon"
    } else {
        "Good evening"
    };

    let total_w = ui.available_width();
    let spacious = total_w >= 1100.0;
    let ht = HomeTheme::from_palette(p, spacious);
    let title_sz = if spacious { 32.0 } else { 28.0 };

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(greeting)
                .family(theme::serif_family())
                .size(title_sz)
                .color(p.foreground),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::keycap_shortcut(ui, p, shortcut_str);
        });
    });
    ui.add_space(if spacious { 20.0 } else { 14.0 });

    // Setup prompt only when no model is configured yet
    if !has_active_engine {
        let (prompt_title, prompt_body) = if is_cloud {
            (
                "Finish setting up Cloud API",
                "Add your API key, Base URL, and model ID under Models → Your API Keys.",
            )
        } else {
            (
                "Pick a local voice model",
                "Download a Whisper or Parakeet model, or configure a Cloud API provider.",
            )
        };
        egui::Frame::NONE
            .fill(ht.card_bg)
            .stroke(Stroke::new(1.0, ht.card_border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::symmetric(20, 14))
            .show(ui, |ui| {
                ui.set_width((total_w - 42.0).max(200.0));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(prompt_title)
                                .size(13.5)
                                .strong()
                                .color(ht.bright),
                        );
                        ui.label(egui::RichText::new(prompt_body).size(12.0).color(ht.muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::wispr_button(ui, p, "Models", ButtonVariant::Primary, true)
                            .clicked()
                        {
                            *nav = NavSection::Models;
                        }
                    });
                });
            });
        ui.add_space(16.0);
    }

    // === Cozy Spokenly-style 3-column Bento Grid ===
    let gap = if spacious { 16.0 } else { 14.0 };
    let wide = total_w >= 720.0;
    let orig_spacing_x = ui.spacing().item_spacing.x;

    let col_w = if wide {
        ((total_w - gap * 2.0) / 3.0).max(190.0)
    } else {
        total_w
    };
    let streak_w = if wide { col_w * 2.0 + gap } else { total_w };
    let top_row_h = if spacious { 312.0 } else { 260.0 };
    let bot_row_h = if spacious { 226.0 } else { 206.0 };

    if wide {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            render_streak_card(ui, p, &ht, snap, vs, &stats, today, streak_w, top_row_h);
            render_pace_card(ui, &ht, &stats, display_wpm, col_w, top_row_h);
        });
        ui.add_space(gap);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            render_words_card(ui, &ht, &stats, col_w, bot_row_h);
            render_time_saved_card(ui, &ht, &stats, col_w, bot_row_h);
            render_top_apps_card(ui, &ht, vs, &stats, col_w, bot_row_h);
        });
    } else {
        render_streak_card(ui, p, &ht, snap, vs, &stats, today, total_w, 248.0);
        ui.add_space(gap);
        render_pace_card(ui, &ht, &stats, display_wpm, total_w, 244.0);
        ui.add_space(gap);
        render_words_card(ui, &ht, &stats, total_w, 178.0);
        ui.add_space(gap);
        render_time_saved_card(ui, &ht, &stats, total_w, 198.0);
        ui.add_space(gap);
        render_top_apps_card(ui, &ht, vs, &stats, total_w, 214.0);
    }
    ui.spacing_mut().item_spacing.x = orig_spacing_x;

    // Show Recent dictations only when history actually contains saved entries
    let refs: Vec<_> = snap.history.iter().collect();
    if !refs.is_empty() {
        ui.add_space(20.0);
        let max_rows = if ui.ctx().screen_rect().height() >= 860.0 {
            4
        } else {
            2
        };
        ui.label(egui::RichText::new("RECENT").size(10.5).strong().color(ht.subtle));
        ui.add_space(6.0);
        widgets::dictation_day_groups(
            ui,
            p,
            "home",
            &refs,
            false,
            None,
            playing_entry_id,
            Some(max_rows),
        );
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::wispr_button(ui, p, "View All History →", ButtonVariant::Ghost, true)
                    .clicked()
                {
                    *nav = NavSection::History;
                }
            });
        });
    }
}

fn card_frame(
    ui: &mut Ui,
    ht: &HomeTheme,
    width: f32,
    height: f32,
    add_contents: impl FnOnce(&mut Ui, f32),
) {
    let inner_w = (width - ht.pad_x * 2.0).max(120.0);
    let inner_h = (height - ht.pad_y * 2.0).max(80.0);
    egui::Frame::NONE
        .fill(ht.card_bg)
        .stroke(Stroke::new(1.0, ht.card_border))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::symmetric(ht.pad_x as i8, ht.pad_y as i8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                ui.spacing_mut().interact_size.y = 18.0;
                ui.set_min_size(egui::vec2(inner_w, inner_h));
                ui.set_max_size(egui::vec2(inner_w, inner_h));
                add_contents(ui, inner_w);
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_streak_card(
    ui: &mut Ui,
    p: &Palette,
    ht: &HomeTheme,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    stats: &crate::stats::ComputedHomeStats,
    today: NaiveDate,
    width: f32,
    height: f32,
) {
    let end_date = today - Duration::days(vs.home_streak_offset as i64 * 182);
    // Align heatmap to Sunday..Saturday columns ending on the week containing `end_date`.
    let days_from_sun = end_date.weekday().num_days_from_sunday() as i64;
    let last_col_sun = end_date - Duration::days(days_from_sun);
    let num_cols: usize = 26;
    let first_date = last_col_sun - Duration::days((num_cols as i64 - 1) * 7);
    let range_label = format!("{} – {}", first_date.format("%b"), end_date.format("%b %Y"));
    let can_go_earlier =
        snap.stats.has_any_day() && snap.stats.earliest_date(today) < first_date;
    let can_go_later = vs.home_streak_offset > 0;

    card_frame(ui, ht, width, height, |ui, inner_w| {
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Streak")
                        .size(13.5)
                        .strong()
                        .color(ht.bright),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (nr, nresp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
                    if can_go_later && nresp.hovered() {
                        ui.painter().circle_filled(nr.center(), 11.0, ht.track_col);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let ncol = if can_go_later {
                        if nresp.hovered() { ht.bright } else { ht.muted }
                    } else {
                        ht.subtle.gamma_multiply(0.45)
                    };
                    paint_chevron(ui.painter(), nr.center(), 1.0, ncol);
                    if can_go_later && nresp.clicked() {
                        vs.home_streak_offset = (vs.home_streak_offset - 1).max(0);
                    }

                    ui.label(egui::RichText::new(&range_label).size(11.5).color(ht.muted));

                    let (pr, presp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
                    if can_go_earlier && presp.hovered() {
                        ui.painter().circle_filled(pr.center(), 11.0, ht.track_col);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let pcol = if can_go_earlier {
                        if presp.hovered() { ht.bright } else { ht.muted }
                    } else {
                        ht.subtle.gamma_multiply(0.45)
                    };
                    paint_chevron(ui.painter(), pr.center(), -1.0, pcol);
                    if can_go_earlier && presp.clicked() {
                        vs.home_streak_offset += 1;
                    }
                });
            },
        );

        ui.add_space(10.0);
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 38.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    egui::RichText::new(stats.current_streak.to_string())
                        .size(34.0)
                        .strong()
                        .color(ht.bright),
                );
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    let day_lbl = if stats.current_streak == 1 {
                        "day"
                    } else {
                        "days"
                    };
                    ui.label(egui::RichText::new(day_lbl).size(13.5).color(ht.muted));
                });

                if stats.longest_streak > 0 {
                    ui.add_space(8.0);
                    let pill_txt = format!(
                        "Longest {} {}",
                        stats.longest_streak,
                        if stats.longest_streak == 1 {
                            "day"
                        } else {
                            "days"
                        }
                    );
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        egui::Frame::NONE
                            .fill(ht.trophy_pill_bg)
                            .stroke(Stroke::new(1.0, ht.trophy_pill_border))
                            .corner_radius(CornerRadius::same(255))
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (tr, _) =
                                        ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
                                    paint_duolingo_trophy(ui.painter(), tr.center(), 14.5, p.is_dark);
                                    ui.label(
                                        egui::RichText::new(pill_txt)
                                            .size(11.5)
                                            .strong()
                                            .color(ht.trophy_pill_fg),
                                    );
                                });
                            });
                    });
                }
            },
        );

        ui.add_space(14.0);
        // Responsive 26×7 heatmap grid filling card width cleanly
        let gap = if inner_w >= 680.0 { 6.0 } else { 4.5 };
        let avail_h = ui.available_height();
        let label_band_h = 18.0;
        let max_cell_by_h = ((avail_h - label_band_h - 6.0 * gap) / 7.0).max(8.0);
        let cell_by_w = ((inner_w - (num_cols as f32 - 1.0) * gap) / num_cols as f32).max(8.0);
        let cell = cell_by_w.min(max_cell_by_h).min(36.0);
        let cell_r = if cell >= 18.0 { 5 } else { 4 };
        let grid_w = num_cols as f32 * cell + (num_cols as f32 - 1.0) * gap;
        let grid_h = 7.0 * cell + 6.0 * gap;
        let extra_v = (avail_h - label_band_h - grid_h).max(0.0);
        ui.add_space(extra_v * 0.5);

        let start_x = ui.cursor().left() + ((inner_w - grid_w) * 0.5).max(0.0);

        // Month labels row aligned above each month's first week column
        let label_y = ui.cursor().top() + 7.0;
        let mut last_label_x = -100.0_f32;
        for c in 0..num_cols {
            let col_start = first_date + Duration::days(c as i64 * 7);
            let col_end = col_start + Duration::days(6);
            let label_month = if c == 0 {
                None
            } else if col_start.day() <= 7 {
                Some(col_start)
            } else if col_end.month() != col_start.month() && col_end.day() <= 7 {
                Some(col_end)
            } else {
                None
            };
            if let Some(mdate) = label_month {
                let lx = start_x + c as f32 * (cell + gap);
                if lx - last_label_x >= 34.0 {
                    let mname = match mdate.month() {
                        1 => "Jan",
                        2 => "Feb",
                        3 => "Mar",
                        4 => "Apr",
                        5 => "May",
                        6 => "Jun",
                        7 => "Jul",
                        8 => "Aug",
                        9 => "Sept",
                        10 => "Oct",
                        11 => "Nov",
                        _ => "Dec",
                    };
                    ui.painter().text(
                        Pos2::new(lx, label_y),
                        egui::Align2::LEFT_CENTER,
                        mname,
                        egui::FontId::proportional(11.0),
                        ht.muted,
                    );
                    last_label_x = lx;
                }
            }
        }
        ui.add_space(label_band_h);

        let (grid_rect, _) = ui.allocate_exact_size(egui::vec2(inner_w, grid_h), Sense::hover());
        let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
        let mut hovered_info: Option<(String, u64, u64)> = None;

        for c in 0..num_cols {
            for r in 0..7 {
                let date = first_date + Duration::days(c as i64 * 7 + r as i64);
                let x = start_x + c as f32 * (cell + gap);
                let y = grid_rect.top() + r as f32 * (cell + gap);
                let rect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(cell, cell));
                if date > today {
                    continue;
                }
                let key = date.format("%Y-%m-%d").to_string();
                let (words, dicts) = snap
                    .stats
                    .daily
                    .get(&key)
                    .map(|d| (d.words, d.dictations))
                    .unwrap_or((0, 0));
                let lvl = day_level(words);
                let fill = match (p.is_dark, lvl) {
                    (true, 0) => ht.track_col,
                    (true, 1) => Color32::from_rgb(0x4b, 0x38, 0x63),
                    (true, 2) => Color32::from_rgb(0x6d, 0x4f, 0x92),
                    (true, 3) => Color32::from_rgb(0x8e, 0x69, 0xba),
                    (true, _) => ht.accent,
                    (false, 0) => ht.track_col,
                    (false, 1) => Color32::from_rgb(0xdf, 0xd1, 0xed),
                    (false, 2) => Color32::from_rgb(0xc0, 0xa3, 0xde),
                    (false, 3) => Color32::from_rgb(0x9d, 0x79, 0xc4),
                    (false, _) => ht.accent,
                };
                ui.painter().rect_filled(rect, CornerRadius::same(cell_r), fill);
                if date == today {
                    let ring_col = if lvl == 0 {
                        ht.muted.gamma_multiply(0.55)
                    } else {
                        ht.accent_glow.gamma_multiply(0.75)
                    };
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(cell_r),
                        Stroke::new(1.25, ring_col),
                        egui::StrokeKind::Inside,
                    );
                }
                if pointer.is_some_and(|pt| rect.contains(pt)) {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(cell_r),
                        Stroke::new(1.4, ht.bright),
                        egui::StrokeKind::Outside,
                    );
                    hovered_info = Some((date.format("%b %d, %Y").to_string(), words, dicts));
                }
            }
        }
        if let Some((dstr, words, dicts)) = hovered_info {
            let tip = if words > 0 {
                format!(
                    "{dstr} · {} words · {dicts} {}",
                    format_number(words),
                    if dicts == 1 { "dictation" } else { "dictations" }
                )
            } else {
                format!("{dstr} · No dictations")
            };
            egui::show_tooltip_at_pointer(
                ui.ctx(),
                ui.layer_id(),
                Id::new("home_heatmap_tip"),
                |ui| {
                    ui.label(egui::RichText::new(tip).size(11.5).color(p.foreground));
                },
            );
        }
    });
}

fn render_pace_card(
    ui: &mut Ui,
    ht: &HomeTheme,
    stats: &crate::stats::ComputedHomeStats,
    display_wpm: f32,
    width: f32,
    height: f32,
) {
    card_frame(ui, ht, width, height, |ui, inner_w| {
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Speaking pace")
                        .size(13.5)
                        .strong()
                        .color(ht.bright),
                );
            },
        );
        ui.add_space(10.0);

        let wpm_val = if stats.pace_wpm.is_some() {
            if display_wpm > 1.0 {
                display_wpm
            } else {
                stats.pace_wpm.unwrap_or(0.0)
            }
        } else {
            0.0
        };
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 38.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let val_str = if stats.pace_wpm.is_some() {
                    format!("{:.0}", wpm_val)
                } else {
                    "–".to_string()
                };
                ui.label(
                    egui::RichText::new(val_str)
                        .size(34.0)
                        .strong()
                        .color(ht.bright),
                );
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        egui::RichText::new("words per minute")
                            .size(12.5)
                            .color(ht.muted),
                    );
                });
            },
        );
        ui.add_space(2.0);
        let sub = match stats.pace_vs_typing {
            Some(mult) => format!("{mult:.1}× faster than typing"),
            None => "Measured after your first dictation".to_string(),
        };
        ui.label(egui::RichText::new(sub).size(12.0).color(ht.muted));

        ui.add_space(10.0);
        let foot_h = 18.0;
        let gauge_h = (ui.available_height() - foot_h - 10.0).clamp(88.0, 152.0);
        let (gr, _) = ui.allocate_exact_size(egui::vec2(inner_w, gauge_h), Sense::hover());
        let stroke_w = if inner_w >= 340.0 { 13.0 } else { 11.5 };
        let radius = ((gr.width() * 0.40).min(gr.height() - 26.0)).max(38.0);
        let center = Pos2::new(gr.center().x, gr.bottom() - 20.0);

        let arc_point = |t: f32| -> Pos2 {
            let angle = PI * (1.0 - t.clamp(0.0, 1.0));
            Pos2::new(center.x + radius * angle.cos(), center.y - radius * angle.sin())
        };

        let segs = 120usize;
        let frac = (wpm_val / 200.0).clamp(0.0, 1.0);
        // Single-mesh seamless rounded-cap arcs (zero AA seam between arc & end-cap circles!)
        paint_seamless_arc(ui.painter(), center, radius, stroke_w, 0.0, 1.0, segs, ht.track_col);
        if frac > 0.005 {
            let active_segs = ((segs as f32 * frac).ceil() as usize).max(16);
            paint_seamless_arc(ui.painter(), center, radius, stroke_w, 0.0, frac, active_segs, ht.accent);
        }

        // Crisp 40 WPM ("Typing") reference tick (rounded pill flush across the arc)
        let t_typing = 40.0 / 200.0;
        let ang_t = PI * (1.0 - t_typing);
        let dir = egui::vec2(ang_t.cos(), -ang_t.sin());
        let p_out = center + dir * (radius + stroke_w * 0.54);
        let p_in = center + dir * (radius - stroke_w * 0.54);
        paint_rounded_tick(ui.painter(), p_in, p_out, 2.4, ht.bright.gamma_multiply(0.92));
        let lbl_pos = center + dir * (radius - stroke_w * 1.45) + egui::vec2(14.0, 6.0);
        ui.painter().text(
            lbl_pos,
            egui::Align2::LEFT_CENTER,
            "Typing",
            egui::FontId::proportional(11.0),
            ht.muted,
        );

        // Seamless active knob ring drawn on top of the arc endpoint
        if frac > 0.005 {
            let end_pt = arc_point(frac);
            ui.painter().circle_filled(end_pt, stroke_w * 0.66, ht.accent);
            ui.painter().circle_filled(end_pt, stroke_w * 0.31, ht.card_bg);
        }

        // 0 / 200 axis labels
        ui.painter().text(
            Pos2::new(center.x - radius, center.y + 17.0),
            egui::Align2::CENTER_CENTER,
            "0",
            egui::FontId::proportional(11.0),
            ht.subtle,
        );
        ui.painter().text(
            Pos2::new(center.x + radius, center.y + 17.0),
            egui::Align2::CENTER_CENTER,
            "200",
            egui::FontId::proportional(11.0),
            ht.subtle,
        );

        ui.add_space((ui.available_height() - foot_h).max(8.0));
        let foot = if stats.total_dictations > 0 {
            format!(
                "{} {} measured",
                format_number(stats.total_dictations),
                if stats.total_dictations == 1 {
                    "dictation"
                } else {
                    "dictations"
                }
            )
        } else {
            "Compared against 40 WPM typing".to_string()
        };
        ui.label(egui::RichText::new(foot).size(11.5).color(ht.subtle));
    });
}

/// Draws a single-mesh anti-aliased semicircular arc (`t0..=t1` mapped onto
/// `PI..=0`) with integrated rounded end caps so there is zero AA overlap seam
/// at the `0` or `200` ends.
fn paint_seamless_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    stroke_w: f32,
    t0: f32,
    t1: f32,
    segs: usize,
    color: Color32,
) {
    let hw = stroke_w * 0.5;
    let aa = 0.85_f32;
    let hw_in = hw - 0.35;
    let hw_out = hw + aa;
    let transparent = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    let mut mesh = egui::Mesh::default();
    let push = |m: &mut egui::Mesh, pos: Pos2, col: Color32| -> u32 {
        let idx = m.vertices.len() as u32;
        m.colored_vertex(pos, col);
        idx
    };

    let arc_ang = |t: f32| PI * (1.0 - t.clamp(0.0, 1.0));
    let n = segs.max(8);

    // Body strip: 4 vertices per station (inner_aa, inner, outer, outer_aa)
    let mut rows = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = t0 + (t1 - t0) * (i as f32 / n as f32);
        let a = arc_ang(t);
        let dir = egui::vec2(a.cos(), -a.sin());
        let i_aa = push(&mut mesh, center + dir * (radius - hw_out), transparent);
        let i_s = push(&mut mesh, center + dir * (radius - hw_in), color);
        let o_s = push(&mut mesh, center + dir * (radius + hw_in), color);
        let o_aa = push(&mut mesh, center + dir * (radius + hw_out), transparent);
        rows.push((i_aa, i_s, o_s, o_aa));
    }
    for w in rows.windows(2) {
        let (a0, a1, a2, a3) = w[0];
        let (b0, b1, b2, b3) = w[1];
        // Inner AA feather
        mesh.add_triangle(a0, a1, b1);
        mesh.add_triangle(a0, b1, b0);
        // Solid body
        mesh.add_triangle(a1, a2, b2);
        mesh.add_triangle(a1, b2, b1);
        // Outer AA feather
        mesh.add_triangle(a2, a3, b3);
        mesh.add_triangle(a2, b3, b2);
    }

    // Helper to add a seamless rounded semicircle cap sharing the body boundary vertices
    let add_cap = |m: &mut egui::Mesh,
                   t_end: f32,
                   is_start: bool,
                   row: (u32, u32, u32, u32)| {
        let a = arc_ang(t_end);
        let radial = egui::vec2(a.cos(), -a.sin());
        // Outward tangent from the arc body at this endpoint
        let out_tan = if is_start {
            // t decreases -> angle increases -> tangent (-sin a, -cos a)
            egui::vec2(-a.sin(), -a.cos())
        } else {
            // t increases -> angle decreases -> tangent (+sin a, +cos a)
            egui::vec2(a.sin(), a.cos())
        };
        let cap_c = center + radial * radius;
        let ctr = push(m, cap_c, color);
        let cap_segs = 18usize;
        // Start from outer boundary (+radial), sweep through out_tan to inner (-radial)
        let mut prev_s = row.2;
        let mut prev_aa = row.3;
        for j in 1..=cap_segs {
            let (s_idx, aa_idx) = if j == cap_segs {
                (row.1, row.0)
            } else {
                let phi = PI * (j as f32 / cap_segs as f32);
                let v = radial * phi.cos() + out_tan * phi.sin();
                (
                    push(m, cap_c + v * hw_in, color),
                    push(m, cap_c + v * hw_out, transparent),
                )
            };
            m.add_triangle(ctr, prev_s, s_idx);
            m.add_triangle(prev_s, prev_aa, aa_idx);
            m.add_triangle(prev_s, aa_idx, s_idx);
            prev_s = s_idx;
            prev_aa = aa_idx;
        }
    };

    add_cap(&mut mesh, t0, true, rows[0]);
    add_cap(&mut mesh, t1, false, rows[n]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Draws a crisp rounded-cap reference tick perpendicular to the arc.
fn paint_rounded_tick(painter: &egui::Painter, a: Pos2, b: Pos2, width: f32, color: Color32) {
    let dir = b - a;
    let len = dir.length();
    if len <= 1e-4 {
        return;
    }
    let u = dir / len;
    let n = egui::vec2(-u.y, u.x);
    let hw = width * 0.5;
    let cap_r = hw;
    let sa = a + u * cap_r;
    let sb = b - u * cap_r;
    // Build one closed convex rounded-stadium polygon (no separate overlapping line+circles!)
    let mut pts = Vec::with_capacity(20);
    for j in 0..=8 {
        let phi = PI * (j as f32 / 8.0);
        // Around sb from +n through +u to -n
        pts.push(sb + n * (phi.cos() * cap_r) + u * (phi.sin() * cap_r));
    }
    for j in 0..=8 {
        let phi = PI * (j as f32 / 8.0);
        // Around sa from -n through -u to +n
        pts.push(sa - n * (phi.cos() * cap_r) - u * (phi.sin() * cap_r));
    }
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn render_words_card(
    ui: &mut Ui,
    ht: &HomeTheme,
    stats: &crate::stats::ComputedHomeStats,
    width: f32,
    height: f32,
) {
    let os_name = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    card_frame(ui, ht, width, height, |ui, inner_w| {
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Words dictated")
                        .size(13.5)
                        .strong()
                        .color(ht.bright),
                );
            },
        );
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(format_number(stats.total_words))
                .size(34.0)
                .strong()
                .color(ht.bright),
        );
        ui.add_space(2.0);
        let sub = if stats.total_dictations > 0 {
            format!(
                "{} {}",
                format_number(stats.total_dictations),
                if stats.total_dictations == 1 {
                    "dictation"
                } else {
                    "dictations"
                }
            )
        } else {
            "Ready to record".to_string()
        };
        ui.label(egui::RichText::new(sub).size(12.0).color(ht.muted));

        // Bottom row: 18px label + 7px gap + 6px bar = 31px
        ui.add_space((ui.available_height() - 31.0).max(8.0));
        let pct = if stats.total_words > 0 { 100 } else { 0 };
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (mr, _) = ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
                paint_monitor(ui.painter(), mr.center(), ht.muted);
                ui.label(egui::RichText::new(os_name).size(12.5).color(ht.bright));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {pct}%",
                            format_number(stats.total_words)
                        ))
                        .size(12.0)
                        .color(ht.muted),
                    );
                });
            },
        );
        ui.add_space(7.0);
        paint_progress_bar(
            ui,
            inner_w,
            if stats.total_words > 0 { 1.0 } else { 0.0 },
            ht.track_col,
            ht.accent,
        );
    });
}

fn render_time_saved_card(
    ui: &mut Ui,
    ht: &HomeTheme,
    stats: &crate::stats::ComputedHomeStats,
    width: f32,
    height: f32,
) {
    card_frame(ui, ht, width, height, |ui, inner_w| {
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Time saved")
                        .size(13.5)
                        .strong()
                        .color(ht.bright),
                );
                if stats.week_time_saved_secs >= 0.5 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::NONE
                            .fill(ht.green_bg)
                            .stroke(Stroke::new(1.0, ht.green_border))
                            .corner_radius(CornerRadius::same(255))
                            .inner_margin(egui::Margin::symmetric(9, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "+{} this week",
                                        format_duration_smart(stats.week_time_saved_secs)
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(ht.green_fg),
                                );
                            });
                    });
                }
            },
        );
        ui.add_space(10.0);

        let hero_parts = split_duration_hero(stats.time_saved_secs);
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 38.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (idx, (num, unit)) in hero_parts.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(7.0);
                    }
                    ui.label(
                        egui::RichText::new(num)
                            .size(34.0)
                            .strong()
                            .color(ht.bright),
                    );
                    ui.vertical(|ui| {
                        ui.add_space(16.0);
                        ui.label(egui::RichText::new(*unit).size(13.5).color(ht.muted));
                    });
                }
            },
        );

        // Two bar rows at bottom: 2 * (18px label + 6px gap + 6px bar) + 14px between = 74px
        ui.add_space((ui.available_height() - 74.0).max(8.0));
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Typing at 40 wpm")
                        .size(12.5)
                        .color(ht.bright),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format_duration_smart(stats.typing_secs))
                            .size(12.0)
                            .color(ht.muted),
                    );
                });
            },
        );
        ui.add_space(6.0);
        paint_progress_bar(
            ui,
            inner_w,
            if stats.typing_secs > 0.0 { 1.0 } else { 0.0 },
            ht.track_col,
            ht.typing_bar,
        );
        ui.add_space(14.0);

        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new("Speaking").size(12.5).color(ht.bright));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format_duration_smart(stats.speaking_secs))
                            .size(12.0)
                            .color(ht.muted),
                    );
                });
            },
        );
        ui.add_space(6.0);
        let speak_frac = if stats.typing_secs > 0.01 {
            (stats.speaking_secs / stats.typing_secs).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        paint_progress_bar(ui, inner_w, speak_frac, ht.track_col, ht.accent);
    });
}

fn render_top_apps_card(
    ui: &mut Ui,
    ht: &HomeTheme,
    vs: &mut ViewState,
    stats: &crate::stats::ComputedHomeStats,
    width: f32,
    height: f32,
) {
    card_frame(ui, ht, width, height, |ui, inner_w| {
        ui.allocate_ui_with_layout(
            egui::vec2(inner_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Top apps")
                        .size(13.5)
                        .strong()
                        .color(ht.bright),
                );
            },
        );
        ui.add_space(12.0);

        if stats.top_apps.is_empty() {
            ui.add_space(((ui.available_height() - 18.0) * 0.44).max(16.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Apps appear after your next dictation")
                        .size(12.0)
                        .color(ht.muted),
                );
            });
            return;
        }

        let app_word_total: u64 = stats
            .top_apps
            .iter()
            .map(|a| a.words)
            .sum::<u64>()
            .saturating_add(stats.other_apps_words)
            .max(1);
        let icon_sz = 18.0;
        let icon_gap = 10.0;
        let bar_w = (inner_w - icon_sz - icon_gap).max(80.0);
        let row_count = stats.top_apps.len() + usize::from(stats.other_apps_count > 0);
        let row_gap = if row_count <= 3 {
            13.0
        } else if row_count == 4 {
            9.0
        } else {
            5.0
        };

        for (idx, app) in stats.top_apps.iter().enumerate() {
            let pct = ((app.words as f64 / app_word_total as f64) * 100.0).round() as u64;
            let frac = (app.words as f64 / app_word_total as f64).clamp(0.0, 1.0) as f32;
            let icon_key = if !app.exe_path.is_empty() {
                app.exe_path.to_ascii_lowercase()
            } else {
                app.name.to_ascii_lowercase()
            };
            if !app.exe_path.is_empty() && !vs.home_app_icons.contains_key(&icon_key) {
                let tex = focused_app::extract_icon_rgba(&app.exe_path).map(|(rgba, w, h)| {
                    let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                    ui.ctx().load_texture(
                        format!("home_top_app_{icon_key}"),
                        img,
                        TextureOptions::LINEAR,
                    )
                });
                vs.home_app_icons.insert(icon_key.clone(), tex);
            }

            let right_txt = format!("{} · {pct}%", format_number(app.words));
            render_app_row(
                ui,
                ht,
                inner_w,
                bar_w,
                icon_sz,
                icon_gap,
                &app.name,
                &right_txt,
                frac,
                ht.accent,
                |painter, ir| {
                    if let Some(Some(tex)) = vs.home_app_icons.get(&icon_key) {
                        painter.image(
                            tex.id(),
                            ir,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        painter.rect_filled(ir, CornerRadius::same(5), ht.track_col);
                        let letter = app
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_ascii_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string());
                        painter.text(
                            ir.center(),
                            egui::Align2::CENTER_CENTER,
                            letter,
                            egui::FontId::proportional(10.0),
                            ht.muted,
                        );
                    }
                },
            );
            if idx + 1 < row_count {
                ui.add_space(row_gap);
            }
        }

        if stats.other_apps_count > 0 {
            let pct =
                ((stats.other_apps_words as f64 / app_word_total as f64) * 100.0).round() as u64;
            let frac =
                (stats.other_apps_words as f64 / app_word_total as f64).clamp(0.0, 1.0) as f32;
            let lbl = format!(
                "{} other {}",
                stats.other_apps_count,
                if stats.other_apps_count == 1 {
                    "app"
                } else {
                    "apps"
                }
            );
            let right_txt = format!("{} · {pct}%", format_number(stats.other_apps_words));
            render_app_row(
                ui,
                ht,
                inner_w,
                bar_w,
                icon_sz,
                icon_gap,
                &lbl,
                &right_txt,
                frac,
                ht.typing_bar,
                |painter, ir| {
                    painter.rect_filled(ir, CornerRadius::same(5), ht.track_col);
                    crate::ui::icons::paint(painter, ir.center(), 11.5, Icon::Home, ht.muted, 1.3);
                },
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_app_row(
    ui: &mut Ui,
    ht: &HomeTheme,
    inner_w: f32,
    bar_w: f32,
    icon_sz: f32,
    icon_gap: f32,
    name: &str,
    right_txt: &str,
    frac: f32,
    fill_col: Color32,
    paint_icon: impl FnOnce(&egui::Painter, Rect),
) {
    ui.allocate_ui_with_layout(
        egui::vec2(inner_w, 27.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = icon_gap;
            let (ir, _) = ui.allocate_exact_size(egui::vec2(icon_sz, icon_sz), Sense::hover());
            paint_icon(ui.painter(), ir);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.set_width(bar_w);
                ui.allocate_ui_with_layout(
                    egui::vec2(bar_w, 16.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let right_font = egui::FontId::proportional(11.5);
                        let right_w = ui
                            .painter()
                            .layout_no_wrap(right_txt.to_string(), right_font.clone(), ht.muted)
                            .size()
                            .x;
                        let name_w = (bar_w - right_w - 10.0).max(40.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(name_w, 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(name).size(12.5).color(ht.bright),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(right_txt)
                                    .font(right_font)
                                    .color(ht.muted),
                            );
                        });
                    },
                );
                paint_progress_bar(ui, bar_w, frac, ht.track_col, fill_col);
            });
        },
    );
}

fn paint_progress_bar(ui: &mut Ui, width: f32, frac: f32, track_col: Color32, fill_col: Color32) {
    let h = 6.0;
    let r = CornerRadius::same(3);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), Sense::hover());
    ui.painter().rect_filled(rect, r, track_col);
    let fw = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 6.0 } else { 0.0 });
    if fw > 0.5 {
        let fr = Rect::from_min_size(rect.min, egui::vec2(fw, rect.height()));
        ui.painter().rect_filled(fr, r, fill_col);
    }
}

fn paint_chevron(painter: &egui::Painter, c: Pos2, dir: f32, col: Color32) {
    let st = Stroke::new(1.5, col);
    painter.line_segment(
        [c + egui::vec2(-2.2 * dir, -3.6), c + egui::vec2(2.0 * dir, 0.0)],
        st,
    );
    painter.line_segment(
        [c + egui::vec2(2.0 * dir, 0.0), c + egui::vec2(-2.2 * dir, 3.6)],
        st,
    );
}

fn paint_monitor(painter: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.3, col);
    painter.rect_stroke(
        Rect::from_center_size(c + egui::vec2(0.0, -1.2), egui::vec2(12.5, 8.8)),
        CornerRadius::same(2),
        st,
        egui::StrokeKind::Inside,
    );
    painter.line_segment([c + egui::vec2(-3.2, 5.2), c + egui::vec2(3.2, 5.2)], st);
    painter.line_segment([c + egui::vec2(0.0, 3.1), c + egui::vec2(0.0, 5.2)], st);
}

/// Duolingo-style flat trophy cup with chunky rounded handles, flared goblet
/// body, subtle highlight sheen, stem, and pill pedestal base in neutral tones.
fn paint_duolingo_trophy(painter: &egui::Painter, c: Pos2, size: f32, is_dark: bool) {
    let s = size * 0.5;
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * s, c.y + y * s);

    let (body, shadow, base, gleam) = if is_dark {
        (
            Color32::from_rgb(0xb8, 0xbc, 0xc6),
            Color32::from_rgb(0x88, 0x8d, 0x98),
            Color32::from_rgb(0x6d, 0x72, 0x7c),
            Color32::from_rgb(0xe3, 0xe5, 0xeb),
        )
    } else {
        (
            Color32::from_rgb(0x7c, 0x79, 0x72),
            Color32::from_rgb(0x5c, 0x59, 0x53),
            Color32::from_rgb(0x49, 0x47, 0x42),
            Color32::from_rgb(0xb6, 0xb3, 0xab),
        )
    };

    let handle_stroke = Stroke::new((size * 0.135).max(1.5), shadow);
    // Left & right curved loop handles (sampled cubic Bézier)
    for side in [-1.0_f32, 1.0_f32] {
        let p0 = (side * 0.44, -0.58);
        let p1 = (side * 1.04, -0.60);
        let p2 = (side * 1.00, 0.04);
        let p3 = (side * 0.34, 0.08);
        let pts: Vec<Pos2> = (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0;
                let u = 1.0 - t;
                let x = u * u * u * p0.0
                    + 3.0 * u * u * t * p1.0
                    + 3.0 * u * t * t * p2.0
                    + t * t * t * p3.0;
                let y = u * u * u * p0.1
                    + 3.0 * u * u * t * p1.1
                    + 3.0 * u * t * t * p2.1
                    + t * t * t * p3.1;
                pt(x, y)
            })
            .collect();
        painter.add(egui::Shape::line(pts, handle_stroke));
    }

    // Stem connecting bowl to base
    let stem = Rect::from_min_max(pt(-0.14, 0.24), pt(0.14, 0.66));
    painter.rect_filled(stem, CornerRadius::same(1), shadow);

    // Wide pill pedestal base
    let base_top = Rect::from_min_max(pt(-0.46, 0.58), pt(0.46, 0.84));
    painter.rect_filled(base_top, CornerRadius::same(2), shadow);
    let base_lip = Rect::from_min_max(pt(-0.52, 0.72), pt(0.52, 0.90));
    painter.rect_filled(base_lip, CornerRadius::same(2), base);

    // Rounded goblet cup body
    let cup_pts = vec![
        pt(-0.56, -0.78),
        pt(0.56, -0.78),
        pt(0.52, -0.26),
        pt(0.44, 0.04),
        pt(0.30, 0.24),
        pt(0.12, 0.34),
        pt(-0.12, 0.34),
        pt(-0.30, 0.24),
        pt(-0.44, 0.04),
        pt(-0.52, -0.26),
    ];
    painter.add(egui::Shape::convex_polygon(cup_pts, body, Stroke::NONE));

    // Top flared rim band
    let rim = Rect::from_min_max(pt(-0.60, -0.84), pt(0.60, -0.66));
    painter.rect_filled(rim, CornerRadius::same(2), shadow);
    let rim_hi = Rect::from_min_max(pt(-0.54, -0.82), pt(0.54, -0.72));
    painter.rect_filled(rim_hi, CornerRadius::same(1), body);

    // Curved shine gleam along left side of cup
    let gleam_pts = vec![pt(-0.34, -0.52), pt(-0.30, -0.18), pt(-0.18, 0.08)];
    painter.add(egui::Shape::line(
        gleam_pts,
        Stroke::new((size * 0.10).max(1.1), gleam),
    ));
}
