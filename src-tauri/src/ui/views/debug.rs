//! Debug Hub screen: live log viewer, log level, shortcut implementation,
//! timing/paste delays, reliable paste, keyboard diagnostic, onboarding preview,
//! manual model unload, and folder shortcuts.

use super::ViewState;
use crate::settings::{KeyboardImplementation, LogLevel};
use crate::shortcut;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::theme::Palette;
use crate::ui::widgets::{self, ButtonVariant};
use eframe::egui::{self, Ui};

pub fn render(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    on_start_onboarding: impl FnOnce(),
) {
    let s = &snap.settings;

    widgets::page_header(
        ui,
        p,
        "Debug",
        "Diagnostics, timing controls, and live native log streaming.",
    );

    // === Quick Tools ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Quick Actions");
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::wispr_button(ui, p, "Preview Onboarding", ButtonVariant::Dawn, true).clicked() {
                on_start_onboarding();
            }
            if widgets::wispr_button(ui, p, "Unload Model", ButtonVariant::Outline, false).clicked() {
                bridge::unload_model_now();
            }
            if widgets::wispr_button(ui, p, "Keyboard Diagnostic", ButtonVariant::Secondary, false).clicked() {
                bridge::run_keyboard_diagnostic();
            }
            if widgets::wispr_button(ui, p, "Open Logs", ButtonVariant::Ghost, false).clicked() {
                bridge::open_folder("logs");
            }
            if widgets::wispr_button(ui, p, "Open Data", ButtonVariant::Ghost, false).clicked() {
                bridge::open_folder("data");
            }
            if widgets::wispr_button(ui, p, "Open Recordings", ButtonVariant::Ghost, false).clicked() {
                bridge::open_folder("recordings");
            }
        });

        if let Some(ref diag) = vs.debug_diag_output {
            ui.add_space(8.0);
            widgets::sub_card(ui, p, |ui| {
                ui.label(egui::RichText::new(diag).monospace().size(11.0).color(p.foreground));
            });
        }
    });
    ui.add_space(12.0);

    // === Timing & Input Tuning ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Timing & Input Backend");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "Log Level", "File and live log viewer verbosity.", |ui| {
            let cur = s.log_level;
            let opts = vec![
                (LogLevel::Trace, "Trace".to_string()),
                (LogLevel::Debug, "Debug".to_string()),
                (LogLevel::Info, "Info".to_string()),
                (LogLevel::Warn, "Warn".to_string()),
                (LogLevel::Error, "Error".to_string()),
            ];
            let cur_label = format!("{cur:?}");
            if let Some(val) = widgets::wispr_dropdown(ui, p, "log_lvl", &cur_label, 130.0, &opts, &cur) {
                bridge::set_log_level(val);
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Keyboard Implementation", "Global shortcut backend.", |ui| {
            let cur = s.keyboard_implementation;
            let opts = vec![
                ("handy_keys", "HandyKeys".to_string()),
                ("tauri", "Tauri Global Shortcut".to_string()),
                ("none", "Disabled (CLI only)".to_string()),
            ];
            let cur_key = match cur {
                KeyboardImplementation::HandyKeys => "handy_keys",
                KeyboardImplementation::Tauri => "tauri",
                KeyboardImplementation::None => "none",
            };
            let cur_label = match cur {
                KeyboardImplementation::HandyKeys => "HandyKeys",
                KeyboardImplementation::Tauri => "Tauri Global Shortcut",
                KeyboardImplementation::None => "Disabled (CLI only)",
            };
            if let Some(key) = widgets::wispr_dropdown(ui, p, "kb_impl", cur_label, 200.0, &opts, &cur_key) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_keyboard_implementation_setting(app, key.into()).map(|_| ())
                });
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Hold Threshold (ms)", "Press duration separating tap from hold.", |ui| {
            if let Some(val) = widgets::wispr_drag_num(ui, "dbg_hold_ms", s.hold_threshold_ms, 100..=1500) {
                bridge::run_settings_action(move |app| shortcut::change_hold_threshold_ms_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Paste Delay Before (ms)", "Delay between clipboard write and paste key.", |ui| {
            if let Some(val) = widgets::wispr_drag_num(ui, "dbg_paste_before", s.paste_delay_ms, 0..=1000) {
                bridge::run_settings_action(move |app| shortcut::change_paste_delay_ms_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Paste Delay After (ms)", "Delay before restoring previous clipboard.", |ui| {
            if let Some(val) = widgets::wispr_drag_num(ui, "dbg_paste_after", s.paste_delay_after_ms, 0..=2000) {
                bridge::run_settings_action(move |app| shortcut::change_paste_delay_after_ms_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Extra Recording Buffer (ms)", "Extra tail audio after key release.", |ui| {
            if let Some(val) = widgets::wispr_drag_num(ui, "dbg_extra_buf", s.extra_recording_buffer_ms, 0..=1000) {
                bridge::run_settings_action(move |app| shortcut::change_extra_recording_buffer_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Reliable Paste (Beta)", "Receipt-sequenced clipboard restore.", |ui| {
            let mut val = s.reliable_paste;
            if widgets::toggle_switch(ui, p, "dbg_reliable_paste", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_reliable_paste_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Language Detection Window (s)", "Seconds of speech fed to detector.", |ui| {
            if let Some(val) = widgets::wispr_drag_num(
                ui,
                "dbg_lang_win",
                s.language_detection_window_secs,
                crate::settings::LANGUAGE_DETECTION_WINDOW_SECS,
            ) {
                bridge::run_settings_action(move |app| shortcut::change_language_detection_window_setting(app, val));
            }
        });
    });
    ui.add_space(12.0);

    // === Live Log Viewer ===
    widgets::card(ui, p, |ui| {
        ui.horizontal(|ui| {
            widgets::section_label(ui, p, "Live Log Viewer");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::wispr_button(ui, p, "Clear", ButtonVariant::Ghost, false).clicked() {
                    bridge::clear_logs();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut vs.debug_log_filter)
                        .desired_width(180.0)
                        .hint_text("Filter logs..."),
                );
            });
        });
        ui.add_space(6.0);

        let logs = bridge::get_logs();
        let filter = vs.debug_log_filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .stick_to_bottom(true)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                if logs.is_empty() {
                    ui.label(
                        egui::RichText::new("No buffered log lines yet. Events and UI actions appear here in real time.")
                            .size(11.5)
                            .color(p.foreground_tertiary),
                    );
                }
                for line in logs.iter().filter(|l| {
                    filter.is_empty()
                        || l.message.to_lowercase().contains(&filter)
                        || l.target.to_lowercase().contains(&filter)
                }) {
                    let col = match line.level {
                        log::Level::Error => p.destructive,
                        log::Level::Warn => p.warning,
                        log::Level::Info => p.foreground,
                        _ => p.foreground_tertiary,
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "[{} {}] {} — {}",
                            line.hh_mm_ss, line.level, line.target, line.message
                        ))
                        .monospace()
                        .size(11.0)
                        .color(col),
                    );
                }
            });
    });
}
