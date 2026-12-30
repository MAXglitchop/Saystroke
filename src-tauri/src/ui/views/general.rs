//! General & Flow Bar settings screen using custom Wispr Flow dropdowns & segmented pills.

use super::ViewState;
use crate::settings::{
    KeyboardImplementation, OverlayPosition, OverlayStyle, ShortcutActivation, SoundTheme, Theme,
};
use crate::shortcut;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::theme::Palette;
use crate::ui::widgets::{self, ButtonVariant};
use eframe::egui::{self, Ui};

pub fn render(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;

    widgets::page_header(
        ui,
        p,
        "General & Flow Bar",
        "Configure your hotkey, audio devices, floating pill behavior, theme, and startup.",
    );

    // === Shortcuts & Activation ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Shortcuts & Activation");
        ui.add_space(8.0);

        let transcribe_binding = s
            .bindings
            .get("transcribe")
            .map(|b| b.current_binding.as_str())
            .unwrap_or("ctrl+space");
        let transcribe_default = s
            .bindings
            .get("transcribe")
            .map(|b| b.default_binding.as_str())
            .unwrap_or("ctrl+space");
        shortcut_recorder_row(
            ui,
            p,
            vs,
            s.keyboard_implementation,
            "transcribe",
            "Dictation Shortcut",
            "Click the shortcut, then press any key or combo to rebind.",
            transcribe_binding,
            transcribe_default,
        );
        ui.separator();

        let cancel_binding = s
            .bindings
            .get("cancel")
            .map(|b| b.current_binding.as_str())
            .unwrap_or("escape");
        let cancel_default = s
            .bindings
            .get("cancel")
            .map(|b| b.default_binding.as_str())
            .unwrap_or("escape");
        shortcut_recorder_row(
            ui,
            p,
            vs,
            s.keyboard_implementation,
            "cancel",
            "Cancel Shortcut",
            "Click the shortcut, then press any key to discard a recording.",
            cancel_binding,
            cancel_default,
        );
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Activation Mode",
            "Tap-to-toggle, push-to-talk, or automatic hold-or-toggle.",
            |ui| {
                let options = [
                    (ShortcutActivation::HoldOrToggle, "Hold / Toggle"),
                    (ShortcutActivation::PushToTalk, "Push to Talk"),
                    (ShortcutActivation::Toggle, "Toggle"),
                ];
                if let Some(val) = widgets::segmented_control(ui, p, &options, s.shortcut_activation) {
                    bridge::run_settings_action(move |app| {
                        shortcut::change_shortcut_activation_setting(app, val)
                    });
                }
            },
        );
    });
    ui.add_space(12.0);

    // === Audio ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Audio & Feedback");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "Microphone", "Input device used for dictation.", |ui| {
            let raw_current = s.selected_microphone.as_deref().unwrap_or("default");
            let current = snap
                .microphones
                .iter()
                .find(|d| d.name == raw_current || d.index == raw_current)
                .map(|d| if d.is_default { "default".to_string() } else { d.name.clone() })
                .unwrap_or_else(|| "default".to_string());
            let items: Vec<(String, String)> = snap
                .microphones
                .iter()
                .map(|d| {
                    let key = if d.is_default { "default".to_string() } else { d.name.clone() };
                    (key, d.name.clone())
                })
                .collect();
            let label = snap
                .microphones
                .iter()
                .find(|d| d.name == raw_current || d.index == raw_current)
                .map(|d| d.name.as_str())
                .unwrap_or("Default");
            if let Some(picked) = widgets::wispr_dropdown(ui, p, "mic_dd", label, 210.0, &items, &current) {
                bridge::set_microphone(picked);
            }
        });
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Always-On Microphone",
            "Keep the input stream warm for instant start.",
            |ui| {
                let mut val = s.always_on_microphone;
                if widgets::toggle_switch(ui, p, "gen_always_on_mic", &mut val).changed() {
                    bridge::set_always_on_mic(val);
                }
            },
        );
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Mute System Audio While Recording",
            "Temporarily mute output audio during dictation.",
            |ui| {
                let mut val = s.mute_while_recording;
                if widgets::toggle_switch(ui, p, "gen_mute_while_rec", &mut val).changed() {
                    bridge::run_settings_action(move |app| shortcut::change_mute_while_recording_setting(app, val));
                }
            },
        );
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Audio Feedback Chimes",
            "Play subtle start and stop chimes when dictating.",
            |ui| {
                let mut val = s.audio_feedback;
                if widgets::toggle_switch(ui, p, "gen_audio_feedback", &mut val).changed() {
                    bridge::run_settings_action(move |app| shortcut::change_audio_feedback_setting(app, val));
                }
            },
        );

        if s.audio_feedback {
            ui.add_space(6.0);
            widgets::setting_row(ui, p, "Sound Theme", "Preview or pick your chime style.", |ui| {
                ui.horizontal(|ui| {
                    if widgets::wispr_button(ui, p, "Test Stop", ButtonVariant::Ghost, true).clicked() {
                        bridge::play_test_sound("stop");
                    }
                    if widgets::wispr_button(ui, p, "Test Start", ButtonVariant::Ghost, true).clicked() {
                        bridge::play_test_sound("start");
                    }
                    let items = vec![
                        (SoundTheme::Marimba, "Marimba".into()),
                        (SoundTheme::Pop, "Pop".into()),
                        (SoundTheme::Custom, "Custom".into()),
                    ];
                    let label = match s.sound_theme {
                        SoundTheme::Marimba => "Marimba",
                        SoundTheme::Pop => "Pop",
                        SoundTheme::Custom => "Custom",
                    };
                    if let Some(picked) = widgets::wispr_dropdown(ui, p, "sound_dd", label, 115.0, &items, &s.sound_theme) {
                        let key = match picked {
                            SoundTheme::Marimba => "marimba",
                            SoundTheme::Pop => "pop",
                            SoundTheme::Custom => "custom",
                        };
                        bridge::run_settings_action(move |app| shortcut::change_sound_theme_setting(app, key.into()));
                    }
                });
            });
            if s.sound_theme == SoundTheme::Custom {
                ui.add_space(4.0);
                let (has_start, has_stop) = snap.custom_sounds;
                widgets::setting_row(
                    ui,
                    p,
                    "Custom Sound Files",
                    "Choose WAV/MP3/FLAC files for start and stop chimes.",
                    |ui| {
                        ui.horizontal(|ui| {
                            let stop_lbl = if has_stop { "Replace Stop" } else { "Choose Stop" };
                            if widgets::wispr_button(ui, p, stop_lbl, ButtonVariant::Outline, true).clicked() {
                                std::thread::spawn(|| {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter("Audio", &["wav", "mp3", "flac"])
                                        .pick_file()
                                    {
                                        bridge::set_custom_sound("stop", path);
                                    }
                                });
                            }
                            let start_lbl = if has_start { "Replace Start" } else { "Choose Start" };
                            if widgets::wispr_button(ui, p, start_lbl, ButtonVariant::Outline, true).clicked() {
                                std::thread::spawn(|| {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter("Audio", &["wav", "mp3", "flac"])
                                        .pick_file()
                                    {
                                        bridge::set_custom_sound("start", path);
                                    }
                                });
                            }
                        });
                    },
                );
            }
            ui.add_space(4.0);
            widgets::setting_row(ui, p, "Chime Volume", "Adjust feedback playback volume.", |ui| {
                let mut vol = s.audio_feedback_volume;
                if widgets::wispr_slider(ui, p, "chime_vol", &mut vol, 0.0, 1.0, 150.0) {
                    bridge::run_settings_action(move |app| shortcut::change_audio_feedback_volume_setting(app, vol));
                }
            });
        }
        ui.separator();

        widgets::setting_row(ui, p, "Output Device", "Speaker device for chimes.", |ui| {
            let raw_current = s.selected_output_device.as_deref().unwrap_or("default");
            let current = snap
                .output_devices
                .iter()
                .find(|d| d.name == raw_current || d.index == raw_current)
                .map(|d| if d.is_default { "default".to_string() } else { d.name.clone() })
                .unwrap_or_else(|| "default".to_string());
            let items: Vec<(String, String)> = snap
                .output_devices
                .iter()
                .map(|d| {
                    let key = if d.is_default { "default".to_string() } else { d.name.clone() };
                    (key, d.name.clone())
                })
                .collect();
            let label = snap
                .output_devices
                .iter()
                .find(|d| d.name == raw_current || d.index == raw_current)
                .map(|d| d.name.as_str())
                .unwrap_or("Default");
            if let Some(picked) = widgets::wispr_dropdown(ui, p, "out_dd", label, 210.0, &items, &current) {
                bridge::set_output_device(picked);
            }
        });
    });
    ui.add_space(12.0);

    // === Appearance & Flow Bar ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Appearance & Flow Bar");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "Theme", "Light (Sand), Dark (Vast), or follow OS.", |ui| {
            let opts = [
                (Theme::Light, "Light"),
                (Theme::Dark, "Dark"),
                (Theme::System, "System"),
            ];
            if let Some(val) = widgets::segmented_control(ui, p, &opts, s.theme) {
                bridge::set_theme(val);
            }
        });
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Flow Bar Style",
            "Minimal pill, Live streaming panel, or hidden.",
            |ui| {
                let opts = [
                    (OverlayStyle::Live, "Live"),
                    (OverlayStyle::Minimal, "Minimal"),
                    (OverlayStyle::None, "Hidden"),
                ];
                if let Some(val) = widgets::segmented_control(ui, p, &opts, s.overlay_style) {
                    let key = match val {
                        OverlayStyle::Live => "live",
                        OverlayStyle::Minimal => "minimal",
                        OverlayStyle::None => "none",
                    };
                    bridge::run_settings_action(move |app| shortcut::change_overlay_style_setting(app, key.into()));
                }
            },
        );
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Flow Bar Position",
            "Anchor the floating pill at the top or bottom edge.",
            |ui| {
                let opts = [
                    (OverlayPosition::Bottom, "Bottom"),
                    (OverlayPosition::Top, "Top"),
                ];
                if let Some(val) = widgets::segmented_control(ui, p, &opts, s.overlay_position) {
                    let key = match val {
                        OverlayPosition::Top => "top",
                        OverlayPosition::Bottom => "bottom",
                    };
                    bridge::run_settings_action(move |app| shortcut::change_overlay_position_setting(app, key.into()));
                }
            },
        );
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Smart Transcript Card",
            "Show a draggable copy card instead of pasting when you switch apps or no text field is focused.",
            |ui| {
                let mut val = s.smart_transcript_card;
                if widgets::toggle_switch(ui, p, "gen_smart_transcript_card", &mut val).changed() {
                    bridge::run_settings_action(move |app| {
                        shortcut::change_smart_transcript_card_setting(app, val)
                    });
                }
            },
        );
        ui.separator();

        widgets::setting_row(ui, p, "Translate to English", "Translate spoken input directly into English.", |ui| {
            let mut val = s.translate_to_english;
            if widgets::toggle_switch(ui, p, "gen_translate_en", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_translate_to_english_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Append Trailing Space", "Add a space after pasted dictations.", |ui| {
            let mut val = s.append_trailing_space;
            if widgets::toggle_switch(ui, p, "gen_trailing_space", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_append_trailing_space_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Auto-Submit After Paste", "Press Enter/Ctrl+Enter after pasting.", |ui| {
            let mut val = s.auto_submit;
            if widgets::toggle_switch(ui, p, "gen_auto_submit", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_auto_submit_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Launch on Startup", "Start Saystroke automatically when you sign in.", |ui| {
            let mut val = s.autostart_enabled;
            if widgets::toggle_switch(ui, p, "gen_autostart", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_autostart_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Show System Tray Icon",
            if snap.no_tray_flag {
                "Disabled for this session by --no-tray flag."
            } else {
                "Keep Saystroke accessible from the tray."
            },
            |ui| {
                let mut val = s.show_tray_icon;
                if snap.no_tray_flag {
                    widgets::badge(ui, p, "--no-tray active", widgets::BadgeTone::Neutral);
                } else if widgets::toggle_switch(ui, p, "gen_show_tray", &mut val).changed() {
                    bridge::run_settings_action(move |app| shortcut::change_show_tray_icon_setting(app, val));
                }
            },
        );
        ui.separator();

        widgets::setting_row(ui, p, "Start Hidden", "Open silently in the tray on launch.", |ui| {
            let mut val = s.start_hidden;
            if widgets::toggle_switch(ui, p, "gen_start_hidden", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_start_hidden_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Debug Mode", "Reveal diagnostics & live log viewer (Ctrl+Shift+D).", |ui| {
            let mut val = s.debug_mode;
            if widgets::toggle_switch(ui, p, "gen_debug_mode", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_debug_mode_setting(app, val));
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn shortcut_recorder_row(
    ui: &mut Ui,
    p: &Palette,
    vs: &mut ViewState,
    kb_impl: KeyboardImplementation,
    binding_id: &'static str,
    title: &str,
    desc: &str,
    current_binding: &str,
    default_binding: &str,
) {
    if kb_impl == KeyboardImplementation::None {
        widgets::setting_row(ui, p, title, desc, |ui| {
            widgets::badge(ui, p, "CLI only", widgets::BadgeTone::Neutral);
        });
        return;
    }
    let is_recording = vs.recording_shortcut_id.as_deref() == Some(binding_id);
    widgets::setting_row(ui, p, title, desc, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if is_recording {
                if widgets::wispr_button(ui, p, "Cancel", ButtonVariant::Ghost, true).clicked() {
                    vs.recording_shortcut_id = None;
                    vs.shortcut_live_preview.clear();
                    vs.shortcut_recorded_combo.clear();
                    bridge::stop_shortcut_recording();
                    return;
                }
                let live_lbl = if vs.shortcut_live_preview.trim().is_empty() {
                    "Press any key…".to_string()
                } else {
                    format!(
                        "{} + …",
                        vs.shortcut_live_preview.replace('_', " ").replace('+', " + ").to_uppercase()
                    )
                };
                let font = egui::FontId::monospace(11.5);
                let g = ui.painter().layout_no_wrap(live_lbl.clone(), font.clone(), p.foreground);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2((g.size().x + 26.0).max(132.0), 32.0), egui::Sense::click());
                let accent = if p.is_dark { crate::ui::theme::DAWN_500 } else { crate::ui::theme::CHORD_600 };
                ui.painter().rect(
                    rect,
                    egui::CornerRadius::same(8),
                    accent.gamma_multiply(0.14),
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &live_lbl, font, accent);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    vs.recording_shortcut_id = None;
                    vs.shortcut_live_preview.clear();
                    vs.shortcut_recorded_combo.clear();
                    bridge::stop_shortcut_recording();
                }
            } else {
                if !current_binding.eq_ignore_ascii_case(default_binding)
                    && widgets::wispr_button(ui, p, "Reset", ButtonVariant::Ghost, true).clicked()
                {
                    bridge::reset_shortcut_binding(binding_id.to_string());
                }
                let display = current_binding.replace('_', " ");
                let parts: Vec<String> = display
                    .split('+')
                    .map(|s| s.trim().to_uppercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                let key_font = egui::FontId::monospace(11.0);
                let plus_font = egui::FontId::proportional(11.0);
                let plus_w = ui.painter().layout_no_wrap("+".to_string(), plus_font.clone(), p.foreground_tertiary).size().x;
                let mut inner_w = 0.0_f32;
                let mut widths = Vec::with_capacity(parts.len());
                for (i, part) in parts.iter().enumerate() {
                    let kw = ui.painter().layout_no_wrap(part.clone(), key_font.clone(), p.foreground).size().x + 14.0;
                    widths.push(kw);
                    inner_w += kw;
                    if i + 1 < parts.len() {
                        inner_w += 4.0 + plus_w + 4.0;
                    }
                }
                let pill_w = (inner_w + 20.0).max(88.0);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(pill_w, 34.0), egui::Sense::click());
                let bg = if resp.hovered() { p.sidebar_item_active } else { p.background_tertiary };
                let border = if resp.hovered() { p.foreground_tertiary } else { p.border_strong };
                ui.painter().rect(
                    rect,
                    egui::CornerRadius::same(8),
                    bg,
                    egui::Stroke::new(1.0, border),
                    egui::StrokeKind::Inside,
                );
                let mut x = rect.center().x - inner_w * 0.5;
                let cy = rect.center().y;
                for (i, (part, kw)) in parts.iter().zip(widths.iter()).enumerate() {
                    let kr = egui::Rect::from_min_size(egui::Pos2::new(x, cy - 11.0), egui::vec2(*kw, 22.0));
                    ui.painter().rect(
                        kr,
                        egui::CornerRadius::same(5),
                        p.card,
                        egui::Stroke::new(1.0, p.border),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(kr.center(), egui::Align2::CENTER_CENTER, part, key_font.clone(), p.foreground);
                    x += *kw;
                    if i + 1 < parts.len() {
                        x += 4.0;
                        ui.painter().text(egui::Pos2::new(x + plus_w * 0.5, cy), egui::Align2::CENTER_CENTER, "+", plus_font.clone(), p.foreground_tertiary);
                        x += plus_w + 4.0;
                    }
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let resp = resp.on_hover_text("Click to record a new shortcut");
                if resp.clicked() {
                    // Stop any other active recorder first.
                    if vs.recording_shortcut_id.is_some() {
                        bridge::stop_shortcut_recording();
                    }
                    vs.recording_shortcut_id = Some(binding_id.to_string());
                    vs.shortcut_live_preview.clear();
                    vs.shortcut_recorded_combo.clear();
                    bridge::start_shortcut_recording(binding_id.to_string());
                }
            }
        });
    });
}
