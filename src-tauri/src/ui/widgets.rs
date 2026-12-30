//! Custom-painted Wispr Flow UI widgets for `eframe`/`egui`:
//! - Buttons (`Primary`, `Secondary`, `Outline`, `Ghost`, `Destructive`, `Upgrade`, `Lumen`, `Dawn`, `Embossed`, `EmbossedDawn`)
//! - Segmented pill control
//! - Custom Wispr dropdown popover (replaces plain stock look)
//! - Toggle switch, badges, cards, sub-cards, shortcut keycaps, progress bar
//! - Dark editorial WPM hero card with rolling spring digits
//! - Fathom-scale Activity Heatmap & Streak capsule (from real SQLite history!)
//! - 8-spoke spinner, parabolic bell-curve waveform, GPU conic-gradient rainbow pill border
//! - Fathom-teal word-level diff renderer

use super::icons::{self, Icon};
use super::theme::{
    self, mix_color, Palette, CHORD_600, DAWN_300, DAWN_400, DAWN_500, FATHOM_300, GLOW_300,
    LUMEN_400, PURE_BLACK, PURE_WHITE, RAINBOW_STOPS, VAST_900, VAST_950,
};
use crate::managers::history::HistoryEntry;
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Mesh, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Outline,
    Ghost,
    Destructive,
    Upgrade,
    Lumen,
    Dawn,
    Embossed,
    EmbossedDawn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Brand,
    BrandDark,
    Chord,
    Success,
    Warning,
    Destructive,
    Neutral,
    Dark,
}

pub fn wispr_button(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    variant: ButtonVariant,
    rounded: bool,
) -> Response {
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), p.foreground);
    let pad = egui::vec2(14.0, 7.0);
    let desired = egui::vec2((galley.size().x + pad.x * 2.0).max(48.0), galley.size().y + pad.y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hovered = resp.hovered() && ui.is_enabled();
    let pressed = resp.is_pointer_button_down_on() && ui.is_enabled();
    let hover_t = ui.ctx().animate_bool_responsive(resp.id.with("btn_hov"), hovered);

    let emboss_offset = match variant {
        ButtonVariant::Embossed => egui::vec2(0.0, 1.5),
        ButtonVariant::EmbossedDawn => egui::vec2(0.0, 1.5),
        _ => Vec2::ZERO,
    };
    let (mut bg, fg, stroke, _) = match variant {
        ButtonVariant::Primary => (
            mix_color(p.primary, mix_color(p.primary, p.background, 0.14), hover_t),
            p.primary_foreground,
            Stroke::NONE,
            Vec2::ZERO,
        ),
        ButtonVariant::Secondary => (
            mix_color(p.background_secondary, mix_color(p.background_secondary, p.foreground, 0.08), hover_t),
            p.foreground,
            Stroke::NONE,
            Vec2::ZERO,
        ),
        ButtonVariant::Outline => (
            mix_color(p.card, p.background_tertiary, hover_t),
            p.primary,
            Stroke::new(1.0, p.border_strong),
            Vec2::ZERO,
        ),
        ButtonVariant::Ghost => (
            Color32::from_rgba_unmultiplied(197, 192, 179, (56.0 * hover_t).round() as u8),
            p.foreground,
            Stroke::NONE,
            Vec2::ZERO,
        ),
        ButtonVariant::Destructive => (
            mix_color(p.destructive, mix_color(p.destructive, p.background, 0.14), hover_t),
            PURE_WHITE,
            Stroke::NONE,
            Vec2::ZERO,
        ),
        ButtonVariant::Upgrade => (
            mix_color(p.upgrade_bg, p.upgrade_hover, hover_t),
            p.upgrade_fg,
            Stroke::NONE,
            Vec2::ZERO,
        ),
        ButtonVariant::Lumen => (LUMEN_400, VAST_950, Stroke::new(1.0, p.border), Vec2::ZERO),
        ButtonVariant::Dawn => (
            mix_color(DAWN_300, DAWN_400, hover_t),
            VAST_950,
            Stroke::new(1.0, DAWN_500),
            Vec2::ZERO,
        ),
        ButtonVariant::Embossed => (
            mix_color(GLOW_300, Color32::from_rgb(0xff, 0xbc, 0x6e), hover_t * 0.5),
            VAST_950,
            Stroke::new(1.0, p.emboss_stroke),
            emboss_offset,
        ),
        ButtonVariant::EmbossedDawn => (
            mix_color(DAWN_500, DAWN_400, hover_t),
            VAST_950,
            Stroke::new(1.0, p.emboss_dawn_stroke),
            emboss_offset,
        ),
    };

    let disabled = !ui.is_enabled();
    if disabled {
        bg = bg.gamma_multiply(0.5);
    }

    let radius = if rounded {
        CornerRadius::same(255)
    } else if matches!(variant, ButtonVariant::Embossed) {
        CornerRadius::same(6)
    } else {
        CornerRadius::same(8)
    };

    let painter = ui.painter();
    let draw_rect = if emboss_offset != Vec2::ZERO && pressed {
        rect.translate(emboss_offset)
    } else {
        rect
    };
    if emboss_offset != Vec2::ZERO && !pressed && !disabled {
        painter.rect_filled(rect.translate(emboss_offset), radius, stroke.color);
    }
    painter.rect(draw_rect, radius, bg, stroke, StrokeKind::Inside);
    painter.text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if disabled { fg.gamma_multiply(0.5) } else { fg },
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Compact pill segmented control (e.g., Light / Dark / System).
/// Uses short-lived optimistic state so async backend writes never snap back for a frame.
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    options: &[(T, &str)],
    current: T,
) -> Option<T> {
    use std::hash::{Hash, Hasher};
    use std::time::{Duration, Instant};

    let mut h = std::collections::hash_map::DefaultHasher::new();
    for &(_, lbl) in options {
        lbl.hash(&mut h);
    }
    let pend_id = Id::new(("seg_pending", h.finish()));
    let pending: Option<(String, Instant)> = ui.data(|d| d.get_temp(pend_id));
    let display_current = if let Some((ref plbl, at)) = pending {
        if let Some(&(pv, _)) = options.iter().find(|(_, l)| *l == plbl.as_str()) {
            if pv == current || at.elapsed() > Duration::from_millis(1500) {
                ui.data_mut(|d| d.remove::<(String, Instant)>(pend_id));
                current
            } else {
                pv
            }
        } else {
            ui.data_mut(|d| d.remove::<(String, Instant)>(pend_id));
            current
        }
    } else {
        current
    };

    let mut picked = None;
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(3, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(val, label) in options {
                    if seg_pill_item(ui, p, label, val == display_current) {
                        ui.data_mut(|d| d.insert_temp(pend_id, (label.to_string(), Instant::now())));
                        picked = Some(val);
                    }
                }
            });
        });
    picked
}

/// Wrapping pill control for larger option groups (e.g., Flow Bar Preview modes).
pub fn segmented_control_wrapped<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    options: &[(T, &str)],
    current: T,
) -> Option<T> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);
        for &(val, label) in options {
            let active = val == current;
            let font = FontId::proportional(12.0);
            let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), p.foreground);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 22.0, 28.0), Sense::click());
            let (bg, st, fg) = if active {
                (p.card, Stroke::new(1.0, if p.is_dark { DAWN_500 } else { p.primary }), p.foreground)
            } else if resp.hovered() {
                (p.muted_hover, Stroke::new(1.0, p.border_strong), p.foreground)
            } else {
                (p.background_tertiary, Stroke::new(1.0, p.border), p.foreground_tertiary)
            };
            ui.painter().rect(rect, CornerRadius::same(255), bg, st, StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !active {
                picked = Some(val);
            }
        }
    });
    picked
}

fn seg_pill_item(ui: &mut Ui, p: &Palette, label: &str, active: bool) -> bool {
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), p.foreground);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 16.0, 24.0), Sense::click());
    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(255),
            p.card,
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(255), p.muted_hover);
    }
    let fg = if active { p.foreground } else { p.foreground_tertiary };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked() && !active
}

/// Exact Wispr Flow underline tab bar (`hub.scss` Module 144) with animated sliding `2px` indicator.
pub fn underline_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    tabs: &[(T, &str)],
    current: T,
) -> Option<T> {
    let mut picked = None;
    let total_w = ui.available_width();
    let row_h = 38.0;
    let (full_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, row_h), Sense::hover());

    // Base hairline border spanning full width
    ui.painter().line_segment(
        [
            Pos2::new(full_rect.left(), full_rect.bottom() - 0.5),
            Pos2::new(full_rect.right(), full_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, p.border),
    );

    let mut x = full_rect.left();
    let mut target_left = full_rect.left();
    let mut target_w = 0.0;
    let font = FontId::proportional(14.0);

    for &(val, label) in tabs {
        let active = val == current;
        let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), p.foreground);
        let tab_w = galley.size().x + 20.0;
        let rect = Rect::from_min_size(Pos2::new(x, full_rect.top()), egui::vec2(tab_w, row_h));
        let resp = ui.interact(rect, Id::new((id_salt, label)), Sense::click());
        let hover_t = ui.ctx().animate_bool_responsive(resp.id.with("tab_hov"), resp.hovered());
        let col = if active {
            p.foreground
        } else {
            mix_color(p.foreground_tertiary, p.foreground, hover_t * 0.65)
        };
        let tab_dx = if x == full_rect.left() { 2.0 } else { 10.0 };
        ui.painter().text(
            Pos2::new(rect.left() + tab_dx, rect.center().y - 1.0),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            col,
        );
        if active {
            target_left = rect.left() + tab_dx;
            target_w = galley.size().x;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !active {
            picked = Some(val);
        }
        x += tab_w + 4.0;
    }

    // Smooth sliding 2px underline indicator relative to bar origin (stays locked during resize/collapse)
    let id = Id::new((id_salt, "underline"));
    let target_dx = target_left - full_rect.left();
    let anim_dx = ui.ctx().animate_value_with_time(id.with("dx"), target_dx, 0.16);
    let anim_w = ui.ctx().animate_value_with_time(id.with("w"), target_w, 0.16);
    if anim_w > 1.0 {
        let ind = Rect::from_min_max(
            Pos2::new(full_rect.left() + anim_dx, full_rect.bottom() - 2.0),
            Pos2::new(full_rect.left() + anim_dx + anim_w, full_rect.bottom()),
        );
        ui.painter().rect_filled(ind, CornerRadius::same(1), p.foreground);
    }

    picked
}

/// Quiet `28×28` icon-only action button (`hub.scss` Modules 206 / 324 / 619).
pub fn icon_action_btn(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash,
    icon: Icon,
    tooltip: &str,
    opacity: f32,
    tint: Option<Color32>,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::click());
    if opacity > 0.02 {
        let hov = ui.ctx().animate_bool_responsive(Id::new(id_salt), resp.hovered());
        if hov > 0.01 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                p.background_tertiary.gamma_multiply(hov * opacity),
            );
        }
        let base_col = tint.unwrap_or(p.foreground_tertiary);
        let col = mix_color(base_col, tint.unwrap_or(p.foreground), hov).gamma_multiply(opacity);
        icons::paint(ui.painter(), rect.center(), 15.0, icon, col, 1.55);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    if opacity > 0.5 && resp.hovered() {
        resp.clone().on_hover_text(tooltip);
    }
    opacity > 0.1 && resp.clicked()
}

/// Clean Wispr Flow search input with leading Lucide Search icon & trailing clear button.
pub fn search_field(ui: &mut Ui, p: &Palette, text: &mut String, hint: &str, width: f32) -> Response {
    let (outer_rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::hover());
    ui.painter().rect(
        outer_rect,
        CornerRadius::same(8),
        p.card,
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        Pos2::new(outer_rect.left() + 14.0, outer_rect.center().y),
        14.0,
        Icon::Search,
        p.foreground_tertiary,
        1.6,
    );
    let inner = Rect::from_min_max(
        Pos2::new(outer_rect.left() + 28.0, outer_rect.top() + 3.0),
        Pos2::new(outer_rect.right() - if text.is_empty() { 8.0 } else { 26.0 }, outer_rect.bottom() - 3.0),
    );
    let mut edit_resp = None;
    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let r = ui.add(
                egui::TextEdit::singleline(text)
                    .id(Id::new((hint, "input")))
                    .frame(false)
                    .desired_width(inner.width())
                    .hint_text(hint),
            );
            edit_resp = Some(r);
        },
    );
    if !text.is_empty() {
        let cr = Rect::from_center_size(Pos2::new(outer_rect.right() - 14.0, outer_rect.center().y), egui::vec2(20.0, 20.0));
        let cresp = ui.interact(cr, Id::new((hint, "clear_btn")), Sense::click());
        icons::paint(
            ui.painter(),
            cr.center(),
            12.0,
            Icon::Close,
            if cresp.hovered() { p.foreground } else { p.foreground_tertiary },
            1.7,
        );
        if cresp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if cresp.clicked() {
            text.clear();
        }
    }
    edit_resp.unwrap()
}

/// Compact 12-week Fathom heatmap sized for the Home right aside (`250px`).
pub fn compact_heatmap(ui: &mut Ui, p: &Palette, history: &[HistoryEntry]) -> usize {
    let mut by_day: HashMap<NaiveDate, usize> = HashMap::new();
    for e in history {
        if let Some(dt) = Local.timestamp_opt(e.timestamp, 0).single() {
            let text = e
                .post_processed_text
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&e.transcription_text);
            *by_day.entry(dt.date_naive()).or_insert(0) += text.split_whitespace().count();
        }
    }
    let today = Local::now().date_naive();
    let mut streak = 0usize;
    let mut cursor = today;
    if !by_day.contains_key(&cursor) {
        cursor -= ChronoDuration::days(1);
    }
    while by_day.contains_key(&cursor) {
        streak += 1;
        cursor -= ChronoDuration::days(1);
    }

    let weeks = 12i64;
    let avail_w = ui.available_width();
    let gap = if avail_w >= 260.0 { 5.0 } else { 4.0 };
    let csz = ((avail_w - (weeks as f32 - 1.0) * gap) / weeks as f32).clamp(9.0, 24.0);
    let cell_r = CornerRadius::same(if csz >= 17.0 { 4 } else { 3 });
    let total_h = 7.0 * csz + 6.0 * gap;
    let end_sunday = today + ChronoDuration::days((6 - today.weekday().num_days_from_sunday() as i64).max(0));
    let start = end_sunday - ChronoDuration::days(weeks * 7 - 1);

    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, total_h), Sense::hover());
    let painter = ui.painter();
    let hover_pos = if ui.rect_contains_pointer(rect) {
        ui.input(|i| i.pointer.hover_pos())
    } else {
        None
    };
    let mut hover_note: Option<(NaiveDate, usize)> = None;

    for w in 0..weeks {
        let week_start = start + ChronoDuration::days(w * 7);
        let x = rect.left() + w as f32 * (csz + gap);
        for d in 0..7i64 {
            let date = week_start + ChronoDuration::days(d);
            if date > today {
                continue;
            }
            let y = rect.top() + d as f32 * (csz + gap);
            let crect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(csz, csz));
            let words = by_day.get(&date).copied().unwrap_or(0);
            let level = match words {
                0 => 0,
                1..=20 => 1,
                21..=60 => 2,
                61..=150 => 3,
                _ => 4,
            };
            painter.rect_filled(crect, cell_r, p.fathom_scale[level]);
            if date == today {
                painter.rect_stroke(
                    crect,
                    cell_r,
                    Stroke::new(1.1, if p.is_dark { DAWN_500 } else { VAST_950 }),
                    StrokeKind::Inside,
                );
            }
            if let Some(hp) = hover_pos {
                if crect.contains(hp) {
                    hover_note = Some((date, words));
                }
            }
        }
    }
    ui.add_space(6.0);
    if let Some((d, w)) = hover_note {
        ui.label(
            egui::RichText::new(format!("{}: {w} words", d.format("%b %d")))
                .size(11.0)
                .color(p.foreground),
        );
    } else {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("12 weeks").size(10.5).color(p.foreground_tertiary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for col in p.fathom_scale.iter().rev() {
                    let (sw, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(sw, CornerRadius::same(2), *col);
                }
            });
        });
    }
    streak
}

/// Exact Wispr Flow Module 206 chronological day-grouped dictation table:
/// - Sticky-style uppercase day headers (`TODAY`, `YESTERDAY`, `DEC 27, 2026`)
/// - Single rounded `16px` bordered container per day with `1px` hairline row dividers
/// - `itemTime` | wrapped transcript / file metadata / Fathom diff | quiet hover-revealed Lucide icon actions
#[allow(clippy::too_many_arguments)]
pub fn dictation_day_groups(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    entries: &[&HistoryEntry],
    show_diffs: bool,
    jobs: Option<&std::collections::HashMap<i64, crate::managers::transcription_jobs::TranscriptionJob>>,
    playing_entry_id: Option<i64>,
    max_rows: Option<usize>,
) {
    let today = Local::now().date_naive();
    let yesterday = today - ChronoDuration::days(1);
    let mut sorted: Vec<&HistoryEntry> = entries.to_vec();
    sorted.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| b.id.cmp(&a.id)));
    let limited: Vec<&HistoryEntry> = match max_rows {
        Some(n) => sorted.into_iter().take(n).collect(),
        None => sorted,
    };

    // Group strictly by calendar day (no duplicate day cards even if ids/timestamps interleave)
    let mut groups: Vec<(NaiveDate, Vec<&HistoryEntry>)> = Vec::new();
    for entry in limited {
        let day = Local
            .timestamp_opt(entry.timestamp, 0)
            .single()
            .map(|dt| dt.date_naive())
            .unwrap_or(today);
        if let Some((_, list)) = groups.iter_mut().find(|(d, _)| *d == day) {
            list.push(entry);
        } else {
            groups.push((day, vec![entry]));
        }
    }

    for (day, rows) in groups {
        let heading = if day == today {
            "TODAY".to_string()
        } else if day == yesterday {
            "YESTERDAY".to_string()
        } else {
            day.format("%b %d, %Y").to_string().to_uppercase()
        };
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(heading)
                .size(11.0)
                .strong()
                .color(p.foreground_tertiary),
        );
        ui.add_space(6.0);

        let table_w = (ui.available_width() - 2.0).max(200.0);
        egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.set_width(table_w);
                ui.set_max_width(table_w);
                ui.spacing_mut().item_spacing.y = 0.0;

                let row_count = rows.len();
                for (idx, entry) in rows.into_iter().enumerate() {
                    let row_id = Id::new((id_salt, "dict_row", entry.id));
                    let last_rect = ui.data(|d| d.get_temp::<Rect>(row_id));
                    let any_popup = ui.memory(|m| m.any_popup_open());
                    let is_hovered = !any_popup && last_rect.is_some_and(|r| ui.rect_contains_pointer(r));
                    let hover_t = ui.ctx().animate_bool_responsive(row_id.with("hov"), is_hovered);

                    let row_bg = mix_color(p.card, p.background_tertiary, hover_t);
                    let rounding = match (idx == 0, idx + 1 == row_count) {
                        (true, true) => CornerRadius::same(15),
                        (true, false) => CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 },
                        (false, true) => CornerRadius { nw: 0, ne: 0, sw: 15, se: 15 },
                        (false, false) => CornerRadius::ZERO,
                    };

                    let display_text = entry
                        .post_processed_text
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&entry.transcription_text);
                    let has_text = !display_text.trim().is_empty();
                    let has_diff = entry
                        .post_processed_text
                        .as_deref()
                        .is_some_and(|pp| {
                            !pp.trim().is_empty()
                                && !pp.split_whitespace().eq(entry.transcription_text.split_whitespace())
                        });
                    let job = jobs.and_then(|jm| jm.get(&entry.id));
                    let job_active = job.is_some_and(|j| {
                        matches!(
                            j.status,
                            crate::managers::transcription_jobs::TranscriptionJobStatus::Queued
                                | crate::managers::transcription_jobs::TranscriptionJobStatus::Running { .. }
                        )
                    });
                    let is_playing = playing_entry_id == Some(entry.id);
                    let time_str = Local
                        .timestamp_opt(entry.timestamp, 0)
                        .earliest()
                        .or_else(|| Local.timestamp_opt(entry.timestamp, 0).latest())
                        .map(|dt| {
                            let (h24, m) = (dt.hour(), dt.minute());
                            let (h12, suffix) = match h24 {
                                0 => (12, "am"),
                                1..=11 => (h24, "am"),
                                12 => (12, "pm"),
                                _ => (h24 - 12, "pm"),
                            };
                            format!("{h12}:{m:02}{suffix}")
                        })
                        .unwrap_or_default();

                    let pad_l: i8 = 20;
                    let pad_r: i8 = 16;
                    let inner_total_w = (table_w - (pad_l as f32 + pad_r as f32)).max(160.0);
                    let time_w = if table_w < 540.0 { 60.0 } else { 76.0 };
                    let action_w = if jobs.is_some() { 156.0 } else { 126.0 };
                    let body_w = (inner_total_w - time_w - action_w - 16.0).max(120.0);
                    let has_meta = entry.source_name.is_some() || entry.language.is_some() || has_diff;
                    let first_line_h = ui.fonts(|f| f.row_height(&FontId::proportional(13.5)));
                    let min_row_h = 28.0;
                    let single_line_pad = if has_meta || job.is_some() {
                        0.0
                    } else {
                        ((min_row_h - first_line_h) * 0.5).max(0.0)
                    };

                    let row_resp = egui::Frame::NONE
                        .fill(row_bg)
                        .corner_radius(rounding)
                        .inner_margin(egui::Margin { left: pad_l, right: pad_r, top: 14, bottom: 14 })
                        .show(ui, |ui| {
                            ui.set_width(inner_total_w);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                // Reserve left time slot; painted after body renders so it sits in the exact vertical middle
                                let (trect, _) = ui.allocate_exact_size(egui::vec2(time_w, min_row_h), Sense::hover());

                                // Transcript body
                                let body_resp = ui.vertical(|ui| {
                                    ui.set_width(body_w);
                                    ui.set_max_width(body_w);
                                    // Pre-center single-line text inside the 28px minimum row height
                                    let is_single = !has_meta
                                        && job.is_none()
                                        && !(has_diff && show_diffs)
                                        && has_text
                                        && ui
                                            .painter()
                                            .layout(
                                                display_text.to_string(),
                                                FontId::proportional(13.5),
                                                p.foreground,
                                                body_w,
                                            )
                                            .rows
                                            .len()
                                            <= 1;
                                    if is_single && single_line_pad > 0.0 {
                                        ui.add_space(single_line_pad);
                                    }

                                    // File source / language / polished pills (when present)
                                    if has_meta {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                                            if let Some(ref src) = entry.source_name {
                                                badge(ui, p, src, BadgeTone::Neutral);
                                            }
                                            if let Some(ref lang) = entry.language {
                                                if !lang.trim().is_empty() {
                                                    badge(ui, p, &lang.to_uppercase(), BadgeTone::Neutral);
                                                }
                                            }
                                            if has_diff {
                                                badge(ui, p, "Polished", BadgeTone::Success);
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }

                                    if has_diff && show_diffs {
                                        render_word_diff(
                                            ui,
                                            p,
                                            &entry.transcription_text,
                                            entry.post_processed_text.as_deref().unwrap_or(""),
                                        );
                                    } else if has_text {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(display_text)
                                                    .size(13.5)
                                                    .color(p.foreground),
                                            )
                                            .wrap(),
                                        );
                                    } else if let Some(src) = entry.source_name.as_deref() {
                                        ui.label(
                                            egui::RichText::new(if job_active {
                                                format!("Transcribing {src}...")
                                            } else {
                                                format!("No transcript yet for {src}")
                                            })
                                            .size(13.0)
                                            .italics()
                                            .color(p.foreground_tertiary),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new("(Empty transcript)")
                                                .size(13.0)
                                                .italics()
                                                .color(p.foreground_tertiary),
                                        );
                                    }

                                    if let Some(j) = job {
                                        use crate::managers::transcription_jobs::TranscriptionJobStatus;
                                        match &j.status {
                                            TranscriptionJobStatus::Queued => {
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new("Queued...").size(11.0).color(p.info));
                                                    if icon_action_btn(ui, p, (id_salt, "cancel_q", entry.id), Icon::Close, "Cancel", 1.0, Some(p.destructive)) {
                                                        super::bridge::cancel_history_entry(entry.id);
                                                    }
                                                });
                                            }
                                            TranscriptionJobStatus::Running { percent } => {
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new(format!("Transcribing {percent}%")).size(11.0).color(p.info));
                                                    if icon_action_btn(ui, p, (id_salt, "cancel_r", entry.id), Icon::Close, "Cancel", 1.0, Some(p.destructive)) {
                                                        super::bridge::cancel_history_entry(entry.id);
                                                    }
                                                });
                                                progress_bar(ui, p, (*percent as f32) / 100.0, 3.0, p.info);
                                            }
                                            TranscriptionJobStatus::Failed { error } => {
                                                ui.add_space(4.0);
                                                ui.label(egui::RichText::new(format!("Failed: {error}")).size(11.0).color(p.destructive));
                                            }
                                            TranscriptionJobStatus::Finished => {}
                                        }
                                    }
                                    if is_single && single_line_pad > 0.0 {
                                        ui.add_space(single_line_pad);
                                    }
                                });

                                let actual_row_h = body_resp.response.rect.height().max(min_row_h);
                                let row_mid_y = trect.top() + actual_row_h * 0.5;

                                // Paint Wispr Flow lowercase timestamp (`2:08am`) dead-center vertically
                                ui.painter().text(
                                    Pos2::new(trect.left(), row_mid_y),
                                    Align2::LEFT_CENTER,
                                    &time_str,
                                    FontId::proportional(11.5),
                                    p.foreground_tertiary,
                                );

                                // Vertically centered hover-revealed action icons (exact Wispr Flow mid alignment)
                                ui.allocate_ui_with_layout(
                                    egui::vec2(action_w, actual_row_h),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let op = hover_t;
                                    if icon_action_btn(ui, p, (id_salt, "del", entry.id), Icon::Trash, "Delete", op, Some(p.destructive)) {
                                        super::bridge::delete_history_entry(entry.id);
                                    }
                                    let star_op = if entry.saved { 1.0 } else { op };
                                    let star_icon = if entry.saved { Icon::StarFilled } else { Icon::Star };
                                    let star_tint = if entry.saved { Some(theme::GLOW_300) } else { None };
                                    if icon_action_btn(
                                        ui,
                                        p,
                                        (id_salt, "star", entry.id),
                                        star_icon,
                                        if entry.saved { "Unsave" } else { "Save" },
                                        star_op,
                                        star_tint,
                                    ) {
                                        super::bridge::toggle_history_saved(entry.id);
                                    }
                                    if !entry.file_name.is_empty() {
                                        let play_op = if is_playing { 1.0 } else { op };
                                        let play_icon = if is_playing { Icon::Stop } else { Icon::Play };
                                        let play_tip = if is_playing { "Stop Audio" } else { "Play Audio" };
                                        let play_tint = if is_playing { Some(p.primary) } else { None };
                                        if icon_action_btn(
                                            ui,
                                            p,
                                            (id_salt, "play", entry.id),
                                            play_icon,
                                            play_tip,
                                            play_op,
                                            play_tint,
                                        ) {
                                            super::bridge::toggle_history_audio(entry.id, entry.file_name.clone());
                                        }
                                    }
                                    if jobs.is_some()
                                        && !job_active
                                        && !entry.file_name.is_empty()
                                        && icon_action_btn(ui, p, (id_salt, "retry", entry.id), Icon::RotateCw, "Retry Transcription", op, None)
                                    {
                                        super::bridge::retry_history_entry(entry.id);
                                    }
                                    if has_text
                                        && icon_action_btn(ui, p, (id_salt, "copy", entry.id), Icon::Copy, "Copy", op, None)
                                    {
                                        ui.ctx().copy_text(display_text.to_string());
                                        super::bridge::push_event(super::bridge::BackendEvent::ActionFeedback {
                                            ok: true,
                                            message: "Copied transcript".into(),
                                        });
                                    }
                                });
                            });
                        });

                    ui.data_mut(|d| d.insert_temp(row_id, row_resp.response.rect));

                    if idx + 1 < row_count {
                        let (dr, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), Sense::hover());
                        ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                    }
                }
            });

        ui.add_space(12.0);
    }
}

/// Custom Wispr Flow dropdown menu (replaces plain stock egui ComboBox visuals).
/// Holds short-lived optimistic selection state so async backend writes never flicker.
pub fn wispr_dropdown<T: Clone + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    selected_label: &str,
    width: f32,
    items: &[(T, String)],
    current: &T,
) -> Option<T> {
    use std::time::{Duration, Instant};

    let mut selected = None;
    let id = Id::new(id_salt);
    let popup_id = id.with("popup");
    let pend_id = id.with("pending");
    let pending: Option<(String, Instant)> = ui.data(|d| d.get_temp(pend_id));
    let (display_current, display_label): (&T, &str) = if let Some((ref plbl, at)) = pending {
        if let Some((pv, _)) = items.iter().find(|(_, l)| l == plbl) {
            if pv == current || at.elapsed() > Duration::from_millis(1500) {
                ui.data_mut(|d| d.remove::<(String, Instant)>(pend_id));
                (current, selected_label)
            } else {
                (pv, plbl.as_str())
            }
        } else {
            ui.data_mut(|d| d.remove::<(String, Instant)>(pend_id));
            (current, selected_label)
        }
    } else {
        (current, selected_label)
    };

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), Sense::click());
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    let stroke = if is_open {
        Stroke::new(1.5, p.primary)
    } else if resp.hovered() {
        Stroke::new(1.2, p.foreground_tertiary)
    } else {
        Stroke::new(1.0, p.border_strong)
    };
    let bg = if resp.hovered() || is_open { p.background_tertiary } else { p.card };
    ui.painter().rect(rect, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

    // Truncated label on left
    let clipped = ui.painter().with_clip_rect(Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.top()),
        Pos2::new(rect.right() - 26.0, rect.bottom()),
    ));
    clipped.text(
        Pos2::new(rect.left() + 11.0, rect.center().y),
        Align2::LEFT_CENTER,
        display_label,
        FontId::proportional(13.0),
        p.foreground,
    );

    // Crisp vector chevron (rotates when open)
    let cx = rect.right() - 14.0;
    let cy = rect.center().y;
    let dir = if is_open { -1.0 } else { 1.0 };
    let cs = Stroke::new(1.4, p.foreground_tertiary);
    ui.painter().line_segment([Pos2::new(cx - 4.0, cy - 1.8 * dir), Pos2::new(cx, cy + 2.2 * dir)], cs);
    ui.painter().line_segment([Pos2::new(cx, cy + 2.2 * dir), Pos2::new(cx + 4.0, cy - 1.8 * dir)], cs);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if is_open {
        let est_h = (items.len().min(7) as f32 * 32.0 + 14.0).clamp(44.0, 248.0);
        let screen = ui.ctx().screen_rect();
        let open_up = rect.bottom() + est_h + 6.0 > screen.bottom() && rect.top() - est_h - 6.0 >= screen.top();
        let pos = if open_up {
            Pos2::new(rect.left(), rect.top() - est_h - 4.0)
        } else {
            Pos2::new(rect.left(), rect.bottom() + 4.0)
        };
        let mut close_popup = false;
        let area_resp = egui::Area::new(popup_id)
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(p.popover)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(4, 4))
                    .shadow(p.popover_shadow())
                    .show(ui, |ui| {
                        ui.set_min_width((width - 10.0).max(120.0));
                        ui.set_max_width((width - 10.0).max(120.0));
                        egui::ScrollArea::vertical()
                            .id_salt(popup_id.with("scroll"))
                            .max_height(236.0)
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if items.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No options")
                                            .size(12.0)
                                            .color(p.foreground_tertiary),
                                    );
                                }
                                for (_idx, (val, label)) in items.iter().enumerate() {
                                    let is_cur = val == display_current;
                                    let (r, item_resp) = ui.allocate_exact_size(
                                        egui::vec2((width - 16.0).max(112.0), 30.0),
                                        Sense::click(),
                                    );
                                    let item_bg = if item_resp.hovered() {
                                        p.muted_hover
                                    } else if is_cur {
                                        p.row_selected_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    ui.painter().rect_filled(r, CornerRadius::same(6), item_bg);
                                    let item_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                        r.min,
                                        Pos2::new(r.right() - 24.0, r.bottom()),
                                    ));
                                    item_clip.text(
                                        Pos2::new(r.left() + 10.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(12.5),
                                        p.foreground,
                                    );
                                    if is_cur {
                                        let ck = Stroke::new(1.6, if p.is_dark { DAWN_500 } else { CHORD_600 });
                                        let px = r.right() - 14.0;
                                        let py = r.center().y;
                                        ui.painter().line_segment([Pos2::new(px - 3.5, py), Pos2::new(px - 1.0, py + 2.8)], ck);
                                        ui.painter().line_segment([Pos2::new(px - 1.0, py + 2.8), Pos2::new(px + 4.0, py - 3.0)], ck);
                                    }
                                    if item_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if item_resp.clicked() {
                                        ui.data_mut(|d| {
                                            d.insert_temp(pend_id, (label.clone(), Instant::now()));
                                        });
                                        selected = Some(val.clone());
                                        close_popup = true;
                                    }
                                }
                            });
                    });
            });
        let clicked_outside = !resp.clicked() && area_resp.response.clicked_elsewhere();
        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if close_popup || clicked_outside || esc_pressed {
            ui.memory_mut(|m| m.close_popup());
        }
    }

    selected
}

pub fn badge(ui: &mut Ui, p: &Palette, text: &str, tone: BadgeTone) {
    let (bg, fg) = match tone {
        BadgeTone::Brand => (DAWN_400, CHORD_600),
        BadgeTone::BrandDark => (theme::DAWN_950, theme::DAWN_600),
        BadgeTone::Chord => (p.upgrade_bg, p.upgrade_fg),
        BadgeTone::Success => (p.success_bg, p.success),
        BadgeTone::Warning => (p.warning_bg, p.warning),
        BadgeTone::Destructive => (p.destructive_bg, p.destructive),
        BadgeTone::Neutral => (p.background_secondary, p.foreground_tertiary),
        BadgeTone::Dark => (VAST_950, PURE_WHITE),
    };
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), fg);
    let size = egui::vec2(galley.size().x + 14.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
}

/// Smooth, optimistic Wispr Flow pill toggle switch keyed on a stable `id_salt`.
///
/// Prevents two classic egui bugs:
/// 1. Conditional UI above the toggle cannot shift auto-generated IDs and swap animations.
/// 2. Async backend settings writes never cause a 1-frame snap-back/bounce while saving.
pub fn toggle_switch(ui: &mut Ui, p: &Palette, id_salt: &str, on: &mut bool) -> Response {
    use std::time::{Duration, Instant};

    let id = Id::new(("wispr_toggle", id_salt));
    let pend_id = id.with("pending");
    let committed = *on;

    let display_on = if let Some((pending_val, at)) = ui.data(|d| d.get_temp::<(bool, Instant)>(pend_id)) {
        if pending_val == committed || at.elapsed() > Duration::from_millis(1500) {
            ui.data_mut(|d| d.remove::<(bool, Instant)>(pend_id));
            committed
        } else {
            pending_val
        }
    } else {
        committed
    };

    let desired = egui::vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    let mut target = display_on;
    if resp.clicked() {
        target = !display_on;
        *on = target;
        ui.data_mut(|d| d.insert_temp(pend_id, (target, Instant::now())));
        resp.mark_changed();
    } else {
        *on = display_on;
    }

    let t = ui.ctx().animate_bool_with_time_and_easing(
        id.with("pos"),
        target,
        0.20,
        egui::emath::easing::cubic_out,
    );
    let hov_t = ui.ctx().animate_bool_with_time_and_easing(
        id.with("hov"),
        resp.hovered(),
        0.12,
        egui::emath::easing::cubic_out,
    );
    let press_t = ui.ctx().animate_bool_with_time_and_easing(
        id.with("press"),
        resp.is_pointer_button_down_on(),
        0.09,
        egui::emath::easing::cubic_out,
    );

    let off_col = if p.is_dark { theme::VAST_800 } else { theme::SAND_700 };
    let on_col = if p.is_dark { theme::DAWN_700 } else { VAST_950 };
    let track_color = mix_color(off_col, on_col, t);
    let track_hover = mix_color(
        track_color,
        if p.is_dark { PURE_WHITE } else { VAST_950 },
        hov_t * 0.08,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(255), track_hover);
    if p.is_dark {
        painter.rect_stroke(
            rect,
            CornerRadius::same(255),
            Stroke::new(1.0, mix_color(theme::VAST_700, theme::DAWN_600.gamma_multiply(0.5), t)),
            StrokeKind::Inside,
        );
    }

    // Subtle tactile thumb stretch on press + soft shadow beneath the knob
    let knob_h = 16.0;
    let knob_w = 16.0 + 3.5 * press_t;
    let travel_min = rect.left() + 3.0 + knob_w * 0.5;
    let travel_max = rect.right() - 3.0 - knob_w * 0.5;
    let knob_cx = egui::lerp(travel_min..=travel_max, t);
    let knob_cy = rect.center().y;
    let knob_rect = Rect::from_center_size(Pos2::new(knob_cx, knob_cy), egui::vec2(knob_w, knob_h));
    painter.rect_filled(
        knob_rect.translate(egui::vec2(0.0, 1.0)),
        CornerRadius::same(255),
        Color32::from_black_alpha(if p.is_dark { 90 } else { 42 }),
    );
    painter.rect_filled(knob_rect, CornerRadius::same(255), PURE_WHITE);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn card<R>(ui: &mut Ui, p: &Palette, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let inner_w = (ui.available_width() - 38.0).max(180.0);
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(18, 12))
        .shadow(p.card_shadow())
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            add_contents(ui)
        })
        .inner
}

pub fn sub_card<R>(ui: &mut Ui, p: &Palette, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let inner_w = (ui.available_width() - 26.0).max(140.0);
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            add_contents(ui)
        })
        .inner
}

pub fn section_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(10.5)
            .strong()
            .color(p.sidebar_section_title),
    );
}

pub fn page_header(ui: &mut Ui, p: &Palette, title: &str, subtitle: &str) {
    ui.label(
        egui::RichText::new(title)
            .family(theme::serif_family())
            .size(30.0)
            .color(p.foreground),
    );
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(subtitle)
                .size(13.0)
                .color(p.foreground_tertiary),
        );
    }
    ui.add_space(14.0);
}

pub fn setting_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    description: &str,
    control: impl FnOnce(&mut Ui),
) {
    let total_w = ui.available_width();
    let label_max = (total_w * 0.48).max(140.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(label_max);
            ui.label(egui::RichText::new(title).size(13.5).strong().color(p.foreground));
            if !description.is_empty() {
                ui.label(
                    egui::RichText::new(description)
                        .size(12.0)
                        .color(p.foreground_tertiary),
                );
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

pub fn keycap_shortcut(ui: &mut Ui, p: &Palette, binding: &str) {
    let parts: Vec<&str> = binding
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        ui.label(egui::RichText::new("Unbound").size(12.0).color(p.foreground_tertiary));
        return;
    }
    let plus_w = ui
        .painter()
        .layout_no_wrap("+".to_string(), FontId::proportional(11.0), p.foreground_tertiary)
        .size()
        .x;
    let mut total_w = 0.0;
    for (idx, part) in parts.iter().enumerate() {
        let g = ui.painter().layout_no_wrap(
            part.to_uppercase(),
            FontId::monospace(11.0),
            p.foreground,
        );
        total_w += g.size().x + 18.0;
        if idx + 1 < parts.len() {
            total_w += 4.0 + plus_w + 4.0;
        }
    }
    ui.allocate_ui_with_layout(
        egui::vec2(total_w + 4.0, 26.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (idx, part) in parts.iter().enumerate() {
                egui::Frame::NONE
                    .fill(p.background_tertiary)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(part.to_uppercase())
                                .monospace()
                                .size(11.0)
                                .strong()
                                .color(p.foreground),
                        );
                    });
                if idx + 1 < parts.len() {
                    ui.label(egui::RichText::new("+").size(11.0).color(p.foreground_tertiary));
                }
            }
        },
    );
}

pub fn progress_bar(ui: &mut Ui, p: &Palette, fraction: f32, height: f32, color: Color32) {
    let fraction = fraction.clamp(0.0, 1.0);
    let desired = egui::vec2(ui.available_width().max(40.0), height);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let radius = CornerRadius::same(255);
    ui.painter().rect_filled(rect, radius, p.background_secondary);
    if fraction > 0.0 {
        let fill = Rect::from_min_size(rect.min, egui::vec2(rect.width() * fraction, rect.height()));
        ui.painter().rect_filled(fill, radius, color);
    }
}

/// Debounced `DragValue` that preserves the dragged draft across frames until release/blur
/// and retains a short optimistic value so async backend writes never snap back visually.
pub fn wispr_drag_num<T>(
    ui: &mut Ui,
    id_salt: &str,
    committed_value: T,
    range: std::ops::RangeInclusive<T>,
) -> Option<T>
where
    T: egui::emath::Numeric + PartialEq + Send + Sync + 'static,
{
    use std::time::{Duration, Instant};

    let id = Id::new(id_salt);
    let pend_id = id.with("pending");
    let display_committed = if let Some((pending_val, at)) = ui.data(|d| d.get_temp::<(T, Instant)>(pend_id)) {
        if pending_val == committed_value || at.elapsed() > Duration::from_millis(1500) {
            ui.data_mut(|d| d.remove::<(T, Instant)>(pend_id));
            committed_value
        } else {
            pending_val
        }
    } else {
        committed_value
    };

    let mut draft = ui
        .data(|d| d.get_temp::<T>(id))
        .unwrap_or(display_committed);
    let prev = draft;
    let resp = ui.add(egui::DragValue::new(&mut draft).range(range));
    let active = resp.dragged() || resp.has_focus();
    if active {
        ui.data_mut(|d| d.insert_temp(id, draft));
        None
    } else if resp.drag_stopped() || resp.lost_focus() || draft != prev {
        ui.data_mut(|d| d.remove::<T>(id));
        if draft != display_committed {
            ui.data_mut(|d| d.insert_temp(pend_id, (draft, Instant::now())));
            Some(draft)
        } else {
            None
        }
    } else {
        ui.data_mut(|d| d.remove::<T>(id));
        None
    }
}

/// Custom Wispr Flow horizontal slider with Dawn/primary filled track, crisp thumb, and value badge.
/// Returns `true` when the user releases the drag or clicks a new value.
pub fn wispr_slider(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    track_w: f32,
) -> bool {
    use std::time::{Duration, Instant};

    let mut committed = false;
    let id = Id::new(id_salt);
    let pend_id = id.with("pending");
    let display_base = if let Some((pv, at)) = ui.data(|d| d.get_temp::<(f32, Instant)>(pend_id)) {
        if (*value - pv).abs() < 0.005 || at.elapsed() > Duration::from_millis(1500) {
            ui.data_mut(|d| d.remove::<(f32, Instant)>(pend_id));
            *value
        } else {
            pv
        }
    } else {
        *value
    };

    let total_w = track_w + 56.0;
    ui.allocate_ui(egui::vec2(total_w, 26.0), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(track_w, 24.0), Sense::click_and_drag());
            let range = (max - min).max(f32::EPSILON);

            let mut cur = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(display_base);
            if !resp.dragged() && !resp.drag_stopped() {
                cur = display_base;
            }
            if resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let t = ((pos.x - (rect.left() + 8.0)) / (rect.width() - 16.0)).clamp(0.0, 1.0);
                    cur = min + t * range;
                    ui.data_mut(|d| d.insert_temp(id, cur));
                }
            }
            *value = cur;
            if resp.clicked() || resp.drag_stopped() {
                committed = true;
                ui.data_mut(|d| {
                    d.remove::<f32>(id);
                    d.insert_temp(pend_id, (cur, Instant::now()));
                });
            }

            let frac = ((cur - min) / range).clamp(0.0, 1.0);
            let track_h = 5.0;
            let track_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 8.0, rect.center().y - track_h * 0.5),
                Pos2::new(rect.right() - 8.0, rect.center().y + track_h * 0.5),
            );
            ui.painter().rect_filled(track_rect, CornerRadius::same(255), p.background_secondary);
            let thumb_x = egui::lerp(track_rect.left()..=track_rect.right(), frac);
            let fill_rect = Rect::from_min_max(track_rect.min, Pos2::new(thumb_x, track_rect.max.y));
            let fill_col = if p.is_dark { DAWN_500 } else { VAST_950 };
            ui.painter().rect_filled(fill_rect, CornerRadius::same(255), fill_col);

            let thumb_c = Pos2::new(thumb_x, rect.center().y);
            let thumb_r = if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 };
            ui.painter().circle(
                thumb_c,
                thumb_r,
                if p.is_dark { theme::VAST_50 } else { PURE_WHITE },
                Stroke::new(1.5, fill_col),
            );

            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            egui::Frame::NONE
                .fill(p.background_tertiary)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{cur:.2}"))
                            .monospace()
                            .size(11.5)
                            .color(p.foreground),
                    );
                });
        });
    });
    committed
}

/// Dark editorial WPM hero card with spring-interpolated rolling numeral (`@number-flow` feel).
pub fn wpm_hero_card(
    ui: &mut Ui,
    p: &Palette,
    display_wpm: f32,
    total_words: usize,
    total_sessions: usize,
    model_name: &str,
    shortcut: &str,
    is_recording: bool,
    on_toggle_record: impl FnOnce(),
) {
    let inner_w = (ui.available_width() - 46.0).max(180.0);
    egui::Frame::NONE
        .fill(p.hero_card_bg)
        .stroke(Stroke::new(1.0, if p.is_dark { theme::VAST_700 } else { VAST_900 }))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(22, 14))
        .shadow(p.card_shadow())
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("EST. DICTATION PACE")
                                .size(10.0)
                                .strong()
                                .color(p.hero_card_muted),
                        );
                        ui.add_space(6.0);
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(0x9f, 0xd9, 0xcf, 34))
                            .corner_radius(CornerRadius::same(255))
                            .inner_margin(egui::Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                let label = if display_wpm > 120.0 {
                                    "Faster than typing"
                                } else if total_sessions > 0 {
                                    "Warming up"
                                } else {
                                    "Ready"
                                };
                                ui.label(egui::RichText::new(label).size(10.5).color(FATHOM_300));
                            });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let wpm_str = if total_sessions > 0 && display_wpm > 0.5 {
                            format!("{:.0}", display_wpm)
                        } else {
                            "—".into()
                        };
                        ui.label(
                            egui::RichText::new(wpm_str)
                                .size(38.0)
                                .strong()
                                .color(p.hero_card_fg),
                        );
                        ui.vertical(|ui| {
                            ui.add_space(16.0);
                            ui.label(egui::RichText::new("WPM").size(12.0).color(p.hero_card_muted));
                        });
                        ui.add_space(28.0);
                        stat_pair(ui, &total_words.to_string(), "words captured", p);
                        ui.add_space(24.0);
                        stat_pair(ui, &total_sessions.to_string(), "dictations", p);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Model: {model_name}"))
                                .size(11.5)
                                .color(p.hero_card_muted),
                        );
                        ui.label(egui::RichText::new("  •  ").size(11.5).color(p.hero_card_subtle));
                        ui.label(
                            egui::RichText::new(format!("Hotkey: {shortcut}"))
                                .size(11.5)
                                .color(p.hero_card_muted),
                        );
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if is_recording {
                        "Stop Dictation"
                    } else {
                        "Start Dictation"
                    };
                    let variant = if is_recording {
                        ButtonVariant::Destructive
                    } else {
                        ButtonVariant::EmbossedDawn
                    };
                    if wispr_button(ui, p, btn_label, variant, true).clicked() {
                        on_toggle_record();
                    }
                });
            });
        });
}

fn stat_pair(ui: &mut Ui, value: &str, label: &str, p: &Palette) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(value).size(19.0).strong().color(p.hero_card_fg));
        ui.label(egui::RichText::new(label).size(11.0).color(p.hero_card_muted));
    });
}

/// Wispr Flow Fathom-scale Activity Heatmap & Streak Capsule (`hub.scss` Module 233 & 234).
pub fn activity_heatmap_card(ui: &mut Ui, p: &Palette, history: &[HistoryEntry]) {
    let mut by_day: HashMap<NaiveDate, (usize, usize)> = HashMap::new();
    for e in history {
        if let Some(dt) = Local.timestamp_opt(e.timestamp, 0).single() {
            let text = e
                .post_processed_text
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&e.transcription_text);
            let wc = text.split_whitespace().count();
            let slot = by_day.entry(dt.date_naive()).or_insert((0, 0));
            slot.0 += wc;
            slot.1 += 1;
        }
    }

    let today = Local::now().date_naive();
    let mut streak = 0usize;
    let mut cursor = today;
    if !by_day.contains_key(&cursor) {
        cursor -= ChronoDuration::days(1);
    }
    while by_day.contains_key(&cursor) {
        streak += 1;
        cursor -= ChronoDuration::days(1);
    }

    let card_avail = (ui.available_width() - 38.0).max(180.0);
    let day_col_w = 24.0;
    let cell = 12.0;
    let gap = 4.0;
    let weeks = (((card_avail - day_col_w - 4.0) + gap) / (cell + gap))
        .floor()
        .clamp(16.0, 52.0) as i64;

    card(ui, p, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                section_label(ui, p, "Dictation Activity");
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("Last {weeks} weeks of local speech captured"))
                        .size(12.0)
                        .color(p.foreground_tertiary),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tone = if streak > 0 { BadgeTone::Success } else { BadgeTone::Neutral };
                badge(
                    ui,
                    p,
                    &format!("{} day streak", streak),
                    tone,
                );
            });
        });
        ui.add_space(8.0);

        let end_sunday = today + ChronoDuration::days((6 - today.weekday().num_days_from_sunday() as i64).max(0));
        let start = end_sunday - ChronoDuration::days(weeks * 7 - 1);

        let avail_w = ui.available_width();
        let grid_w = weeks as f32 * (cell + gap) - gap;
        let scale = ((avail_w - day_col_w - 2.0) / grid_w).clamp(0.85, 1.15);
        let csz = cell * scale;
        let cgap = gap * scale;

        let total_h = 16.0 + 7.0 * csz + 6.0 * cgap;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, total_h), Sense::hover());
        let painter = ui.painter();

        // Day labels (M, W, F)
        for (row, lbl) in [(1, "Mon"), (3, "Wed"), (5, "Fri")] {
            let y = rect.top() + 16.0 + row as f32 * (csz + cgap) + csz * 0.5;
            painter.text(
                Pos2::new(rect.left(), y),
                Align2::LEFT_CENTER,
                lbl,
                FontId::proportional(9.5),
                p.foreground_tertiary,
            );
        }

        let hover_pos = if ui.rect_contains_pointer(rect) {
            ui.input(|i| i.pointer.hover_pos())
        } else {
            None
        };
        let mut hovered_info: Option<(NaiveDate, usize, usize)> = None;
        let mut last_month = 0u32;

        for w in 0..weeks {
            let week_start = start + ChronoDuration::days(w * 7);
            let x = rect.left() + day_col_w + w as f32 * (csz + cgap);
            if week_start.month() != last_month && w > 0 {
                last_month = week_start.month();
                painter.text(
                    Pos2::new(x, rect.top() + 5.0),
                    Align2::LEFT_CENTER,
                    week_start.format("%b").to_string(),
                    FontId::proportional(9.5),
                    p.foreground_tertiary,
                );
            } else if w == 0 {
                last_month = week_start.month();
            }

            for d in 0..7i64 {
                let date = week_start + ChronoDuration::days(d);
                if date > today {
                    continue;
                }
                let y = rect.top() + 16.0 + d as f32 * (csz + cgap);
                let crect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(csz, csz));
                let (words, count) = by_day.get(&date).copied().unwrap_or((0, 0));
                let level = match words {
                    0 => 0,
                    1..=20 => 1,
                    21..=60 => 2,
                    61..=150 => 3,
                    _ => 4,
                };
                painter.rect_filled(crect, CornerRadius::same(4), p.fathom_scale[level]);
                if date == today {
                    painter.rect_stroke(
                        crect,
                        CornerRadius::same(4),
                        Stroke::new(1.2, if p.is_dark { DAWN_500 } else { VAST_950 }),
                        StrokeKind::Inside,
                    );
                }
                if let Some(hp) = hover_pos {
                    if crect.contains(hp) {
                        hovered_info = Some((date, words, count));
                    }
                }
            }
        }

        // Legend row
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some((date, words, count)) = hovered_info {
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {} words across {} dictation{}",
                        date.format("%b %d"),
                        words,
                        count,
                        if count == 1 { "" } else { "s" }
                    ))
                    .size(11.0)
                    .color(p.foreground),
                );
            } else {
                ui.label(egui::RichText::new("Hover any day for details").size(11.0).color(p.foreground_tertiary));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new("More").size(10.0).color(p.foreground_tertiary));
                for col in p.fathom_scale.iter().rev() {
                    let (sw, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(sw, CornerRadius::same(3), *col);
                }
                ui.label(egui::RichText::new("Less").size(10.0).color(p.foreground_tertiary));
            });
        });
    });
}

pub fn paint_spinner(painter: &egui::Painter, center: Pos2, radius: f32, time_s: f64, color: Color32) {
    let spokes = 8;
    let phase = (time_s * 6.5) as f32;
    for i in 0..spokes {
        let angle = (i as f32 / spokes as f32) * TAU + phase;
        let alpha = ((i as f32 + 1.0) / spokes as f32).powf(1.4);
        let dir = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * (radius * 0.48), center + dir * radius],
            Stroke::new(2.0, color.gamma_multiply(alpha)),
        );
    }
}

pub fn paint_waveform(
    painter: &egui::Painter,
    rect: Rect,
    levels: &[f32],
    time_s: f64,
    active: bool,
    color: Color32,
) {
    let n = levels.len().max(5);
    let mid = (n - 1) as f32 / 2.0;
    let bar_w = 2.6;
    let gap = ((rect.width() - bar_w * n as f32) / (n - 1).max(1) as f32).clamp(2.0, 6.0);
    let total_w = bar_w * n as f32 + gap * (n - 1) as f32;
    let start_x = rect.center().x - total_w / 2.0;
    let max_h = rect.height().max(6.0);

    for i in 0..n {
        let dist = (mid - i as f32).abs();
        let bell = (1.0 - dist.powi(2) * (1.0 / 32.0)).max(0.32);
        let raw = levels.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let idle_wave = if active {
            0.22 + 0.24 * ((time_s * 5.2 + i as f64 * 0.85).sin() as f32).abs()
        } else {
            0.14
        };
        let energy = (raw * 1.45).max(idle_wave).min(1.0);
        let h = (max_h * bell * energy).clamp(3.0, max_h);
        let x = start_x + i as f32 * (bar_w + gap);
        let bar_rect = Rect::from_center_size(
            Pos2::new(x + bar_w / 2.0, rect.center().y),
            egui::vec2(bar_w, h),
        );
        let bar_color = if active { color } else { color.gamma_multiply(0.42) };
        painter.rect_filled(bar_rect, CornerRadius::same(255), bar_color);
    }
}

pub fn paint_rainbow_pill(painter: &egui::Painter, rect: Rect, time_s: f64, border_w: f32) {
    let radius = (rect.height() / 2.0).min(22.5);
    let inner = rect.shrink(border_w);
    let inner_r = (radius - border_w).max(0.0);

    let outer_pts = rounded_rect_ring(rect, radius, 12);
    let inner_pts = rounded_rect_ring(inner, inner_r, 12);
    let count = outer_pts.len();

    let center = rect.center();
    let spin_offset = (time_s as f32 * (TAU / 6.0)) % TAU;

    let mut mesh = Mesh::default();
    for i in 0..count {
        let p_out = outer_pts[i];
        let p_in = inner_pts[i];
        let angle = (p_out.y - center.y).atan2(p_out.x - center.x) + PI + spin_offset;
        let col = sample_rainbow(angle.rem_euclid(TAU) / TAU);
        mesh.colored_vertex(p_out, col);
        mesh.colored_vertex(p_in, col);
    }
    for i in 0..count {
        let next = (i + 1) % count;
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = (next * 2) as u32;
        let d = c + 1;
        mesh.add_triangle(a, c, b);
        mesh.add_triangle(b, c, d);
    }
    painter.add(mesh);
    painter.rect_filled(inner, CornerRadius::same(inner_r.round() as u8), PURE_BLACK);
}

fn sample_rainbow(t: f32) -> Color32 {
    let segs = RAINBOW_STOPS.len() - 1;
    let scaled = t.clamp(0.0, 1.0) * segs as f32;
    let idx = (scaled.floor() as usize).min(segs - 1);
    mix_color(RAINBOW_STOPS[idx], RAINBOW_STOPS[idx + 1], scaled - idx as f32)
}

fn rounded_rect_ring(rect: Rect, radius: f32, segs: usize) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -PI / 2.0, 0.0),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0, PI / 2.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), PI / 2.0, PI),
        (Pos2::new(rect.left() + r, rect.top() + r), PI, 1.5 * PI),
    ];
    let mut pts = Vec::with_capacity(corners.len() * (segs + 1));
    for (c, a0, a1) in corners {
        for s in 0..=segs {
            let a = a0 + (a1 - a0) * (s as f32 / segs as f32);
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

pub fn paint_flow_pill_bg(painter: &egui::Painter, rect: Rect, border_color: Color32, bg: Color32) {
    let radius = CornerRadius::same((rect.height() / 2.0).min(22.5).round() as u8);
    painter.rect(rect, radius, bg, Stroke::new(1.0, border_color), StrokeKind::Inside);
}

pub fn render_word_diff(ui: &mut Ui, p: &Palette, before: &str, after: &str) {
    let a: Vec<&str> = before.split_whitespace().collect();
    let b: Vec<&str> = after.split_whitespace().collect();
    let ops = lcs_diff(&a, &b);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 4.0);
        for op in ops {
            match op {
                DiffOp::Equal(w) => {
                    ui.label(egui::RichText::new(w).size(12.5).color(p.foreground));
                }
                DiffOp::Remove(w) => {
                    egui::Frame::NONE
                        .fill(p.diff_remove_bg)
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(egui::Margin::symmetric(4, 1))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(w)
                                    .size(12.5)
                                    .strikethrough()
                                    .color(p.diff_remove_fg),
                            );
                        });
                }
                DiffOp::Add(w) => {
                    egui::Frame::NONE
                        .fill(p.diff_add_bg)
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(egui::Margin::symmetric(4, 1))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(w)
                                    .size(12.5)
                                    .strong()
                                    .color(p.diff_add_fg),
                            );
                        });
                }
            }
        }
    });
}

enum DiffOp<'a> {
    Equal(&'a str),
    Remove(&'a str),
    Add(&'a str),
}

fn lcs_diff<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<DiffOp<'a>> {
    if a.len() * b.len() > 40_000 {
        let mut out = Vec::with_capacity(a.len() + b.len());
        out.extend(a.iter().copied().map(DiffOp::Remove));
        out.extend(b.iter().copied().map(DiffOp::Add));
        return out;
    }
    let m = a.len();
    let n = b.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if a[i] == b[j] {
                1 + dp[i + 1][j + 1]
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m && j < n {
        if a[i] == b[j] {
            out.push(DiffOp::Equal(a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffOp::Remove(a[i]));
            i += 1;
        } else {
            out.push(DiffOp::Add(b[j]));
            j += 1;
        }
    }
    while i < m {
        out.push(DiffOp::Remove(a[i]));
        i += 1;
    }
    while j < n {
        out.push(DiffOp::Add(b[j]));
        j += 1;
    }
    out
}
