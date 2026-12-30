//! Advanced Hub screen: compute accelerator & GPU, paste method/clipboard/auto-submit,
//! VAD & long-form chunking, Chinese script, filler word removal,
//! model unload timeout, history limit & retention, lazy stream close, and language detection.

use super::ViewState;
use crate::settings::{
    AutoSubmitKey, ChineseScript, ClipboardHandling, LanguageDetectionMode, ModelUnloadTimeout,
    PasteMethod, RecordingRetentionPeriod, TranscribeAcceleratorSetting, VadBackend,
};
use crate::shortcut;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::theme::Palette;
use crate::ui::widgets::{self, BadgeTone, ButtonVariant};
use eframe::egui::{self, Ui};

pub fn render(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;

    widgets::page_header(
        ui,
        p,
        "Advanced",
        "Fine-tune GPU acceleration, paste delivery, voice activity detection, and history storage.",
    );

    // === Compute & Memory ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Compute & Model Memory");
        ui.add_space(8.0);

        widgets::setting_row(
            ui,
            p,
            "Accelerator",
            "Choose CPU, GPU (Vulkan/Metal), or automatic selection.",
            |ui| {
                let cur = s.transcribe_accelerator;
                let opts = vec![
                    (TranscribeAcceleratorSetting::Auto, "Auto".to_string()),
                    (TranscribeAcceleratorSetting::Gpu, "GPU".to_string()),
                    (TranscribeAcceleratorSetting::Cpu, "CPU".to_string()),
                ];
                let cur_label = match cur {
                    TranscribeAcceleratorSetting::Auto => "Auto",
                    TranscribeAcceleratorSetting::Cpu => "CPU",
                    TranscribeAcceleratorSetting::Gpu => "GPU",
                };
                if let Some(val) = widgets::wispr_dropdown(ui, p, "accel_sel", cur_label, 140.0, &opts, &cur) {
                    bridge::run_settings_action(move |app| {
                        shortcut::change_transcribe_accelerator_setting(app, val)
                    });
                }
            },
        );

        if !snap.accelerators.gpu_devices.is_empty() {
            ui.separator();
            widgets::setting_row(ui, p, "GPU Device", "Pick a specific Vulkan/Metal device.", |ui| {
                let cur = s.transcribe_gpu_device.clone().unwrap_or_default();
                let mut opts = vec![(String::new(), "Auto".to_string())];
                for dev in &snap.accelerators.gpu_devices {
                    opts.push((dev.id.clone(), format!("{} ({} MB)", dev.name, dev.total_vram_mb)));
                }
                let cur_label = snap
                    .accelerators
                    .gpu_devices
                    .iter()
                    .find(|d| d.id == cur)
                    .map(|d| d.name.as_str())
                    .unwrap_or("Auto");
                if let Some(val) = widgets::wispr_dropdown(ui, p, "gpu_dev", cur_label, 220.0, &opts, &cur) {
                    bridge::run_settings_action(move |app| {
                        shortcut::change_transcribe_gpu_device(app, if val.is_empty() { None } else { Some(val) })
                    });
                }
            });
        }
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Model Unload Timeout",
            "Free RAM/VRAM automatically after inactivity.",
            |ui| {
                let cur = s.model_unload_timeout;
                let opts = vec![
                    (ModelUnloadTimeout::Never, "Never".to_string()),
                    (ModelUnloadTimeout::Immediately, "Immediately".to_string()),
                    (ModelUnloadTimeout::Min2, "2 minutes".to_string()),
                    (ModelUnloadTimeout::Min5, "5 minutes".to_string()),
                    (ModelUnloadTimeout::Min10, "10 minutes".to_string()),
                    (ModelUnloadTimeout::Min15, "15 minutes".to_string()),
                    (ModelUnloadTimeout::Hour1, "1 hour".to_string()),
                ];
                let cur_label = match cur {
                    ModelUnloadTimeout::Never => "Never",
                    ModelUnloadTimeout::Immediately => "Immediately",
                    ModelUnloadTimeout::Min2 => "2 minutes",
                    ModelUnloadTimeout::Min5 => "5 minutes",
                    ModelUnloadTimeout::Min10 => "10 minutes",
                    ModelUnloadTimeout::Min15 => "15 minutes",
                    ModelUnloadTimeout::Hour1 => "1 hour",
                    ModelUnloadTimeout::Sec15 => "15 seconds (debug)",
                };
                if let Some(val) = widgets::wispr_dropdown(ui, p, "unload_to", cur_label, 175.0, &opts, &cur) {
                    bridge::set_unload_timeout(val);
                }
            },
        );
    });
    ui.add_space(12.0);

    // === Paste & Output ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Paste & Output Delivery");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "Paste Method", "How transcripts are inserted into focused apps.", |ui| {
            let cur = s.paste_method;
            let opts = vec![
                ("ctrl_v", "Ctrl+V".to_string()),
                ("direct", "Direct Typing".to_string()),
                ("ctrl_shift_v", "Ctrl+Shift+V".to_string()),
                ("shift_insert", "Shift+Insert".to_string()),
                ("none", "Clipboard Only".to_string()),
                ("external_script", "External Script".to_string()),
            ];
            let cur_key = match cur {
                PasteMethod::CtrlV => "ctrl_v",
                PasteMethod::Direct => "direct",
                PasteMethod::None => "none",
                PasteMethod::ShiftInsert => "shift_insert",
                PasteMethod::CtrlShiftV => "ctrl_shift_v",
                PasteMethod::ExternalScript => "external_script",
            };
            let cur_label = match cur {
                PasteMethod::CtrlV => "Ctrl+V",
                PasteMethod::Direct => "Direct Typing",
                PasteMethod::None => "Clipboard Only",
                PasteMethod::ShiftInsert => "Shift+Insert",
                PasteMethod::CtrlShiftV => "Ctrl+Shift+V",
                PasteMethod::ExternalScript => "External Script",
            };
            if let Some(key) = widgets::wispr_dropdown(ui, p, "paste_method", cur_label, 175.0, &opts, &cur_key) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_paste_method_setting(app, key.into())
                });
            }
        });

        if s.paste_method == PasteMethod::ExternalScript {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut vs.external_script_draft)
                        .desired_width(340.0)
                        .hint_text("Path to script..."),
                );
                if widgets::wispr_button(ui, p, "Browse", ButtonVariant::Outline, false).clicked() {
                    std::thread::spawn(|| {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            bridge::push_event(bridge::BackendEvent::PickedExternalScript(
                                path.to_string_lossy().to_string(),
                            ));
                        }
                    });
                }
                if widgets::wispr_button(ui, p, "Save", ButtonVariant::Secondary, false).clicked() {
                    let path = vs.external_script_draft.clone();
                    bridge::run_action_with_toast("External script saved", move |app| {
                        let opt = if path.trim().is_empty() {
                            None
                        } else {
                            Some(path)
                        };
                        shortcut::change_external_script_path_setting(app, opt)
                    });
                }
            });
        }
        ui.separator();

        widgets::setting_row(ui, p, "Clipboard Handling", "Preserve or overwrite clipboard after pasting.", |ui| {
            let cur = s.clipboard_handling;
            let opts = vec![
                ("dont_modify", "Restore Previous".to_string()),
                ("copy_to_clipboard", "Keep in Clipboard".to_string()),
            ];
            let cur_key = match cur {
                ClipboardHandling::DontModify => "dont_modify",
                ClipboardHandling::CopyToClipboard => "copy_to_clipboard",
            };
            let cur_label = match cur {
                ClipboardHandling::DontModify => "Restore Previous",
                ClipboardHandling::CopyToClipboard => "Keep in Clipboard",
            };
            if let Some(key) = widgets::wispr_dropdown(ui, p, "clip_handling", cur_label, 185.0, &opts, &cur_key) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_clipboard_handling_setting(app, key.into())
                });
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Auto-Submit Key", "Key chord sent when auto-submit is enabled.", |ui| {
            let cur = s.auto_submit_key;
            let opts = vec![
                ("enter", "Enter".to_string()),
                ("ctrl_enter", "Ctrl+Enter".to_string()),
                ("cmd_enter", "Cmd+Enter".to_string()),
            ];
            let cur_key = match cur {
                AutoSubmitKey::Enter => "enter",
                AutoSubmitKey::CtrlEnter => "ctrl_enter",
                AutoSubmitKey::CmdEnter => "cmd_enter",
            };
            let cur_label = match cur {
                AutoSubmitKey::Enter => "Enter",
                AutoSubmitKey::CtrlEnter => "Ctrl+Enter",
                AutoSubmitKey::CmdEnter => "Cmd+Enter",
            };
            if let Some(key) = widgets::wispr_dropdown(ui, p, "autosubmit_key", cur_label, 155.0, &opts, &cur_key) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_auto_submit_key_setting(app, key.into())
                });
            }
        });
    });
    ui.add_space(12.0);

    // === Speech Pipeline & Language ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "Speech Pipeline & Language");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "Voice Activity Detection (VAD)", "Trim leading/trailing silence before transcription.", |ui| {
            let mut val = s.vad_enabled;
            if widgets::toggle_switch(ui, p, "adv_vad_enabled", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_vad_enabled_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "VAD Backend", "Silero v6 (default) or experimental Earshot.", |ui| {
            let cur = s.vad_backend;
            let opts = vec![
                (VadBackend::Silero, "Silero v6".to_string()),
                (VadBackend::Earshot, "Earshot".to_string()),
            ];
            let cur_label = match cur {
                VadBackend::Silero => "Silero v6",
                VadBackend::Earshot => "Earshot",
            };
            if let Some(val) = widgets::wispr_dropdown(ui, p, "vad_backend", cur_label, 155.0, &opts, &cur) {
                bridge::run_action(move |app| {
                    tauri::async_runtime::block_on(shortcut::change_vad_backend_setting(app, val))
                });
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Long-Form Chunking", "Split long audio at natural pauses.", |ui| {
            let mut val = s.long_form_chunking;
            if widgets::toggle_switch(ui, p, "adv_long_form_chunking", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_long_form_chunking_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Filler Word Removal", "Strip 'um', 'uh', and verbal fillers automatically.", |ui| {
            let mut val = s.filler_word_removal_enabled;
            if widgets::toggle_switch(ui, p, "adv_filler_removal", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_filler_word_removal_enabled_setting(app, val));
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Chinese Script", "Script conversion for Mandarin & Cantonese.", |ui| {
            let cur = s.chinese_script;
            let opts = vec![
                (ChineseScript::AsTranscribed, "As Transcribed".to_string()),
                (ChineseScript::Simplified, "Simplified".to_string()),
                (ChineseScript::TraditionalTw, "Traditional (TW)".to_string()),
                (ChineseScript::TraditionalHk, "Traditional (HK)".to_string()),
            ];
            let cur_label = match cur {
                ChineseScript::AsTranscribed => "As Transcribed",
                ChineseScript::Simplified => "Simplified",
                ChineseScript::TraditionalTw => "Traditional (TW)",
                ChineseScript::TraditionalHk => "Traditional (HK)",
            };
            if let Some(val) = widgets::wispr_dropdown(ui, p, "zh_script", cur_label, 175.0, &opts, &cur) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_chinese_script_setting(app, val)
                });
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Language Detection", "When to run the spoken-language detector.", |ui| {
            let cur = s.language_detection;
            let opts = vec![
                (LanguageDetectionMode::WhenNeeded, "When Needed".to_string()),
                (LanguageDetectionMode::Always, "Always".to_string()),
            ];
            let cur_label = match cur {
                LanguageDetectionMode::WhenNeeded => "When Needed",
                LanguageDetectionMode::Always => "Always",
            };
            if let Some(val) = widgets::wispr_dropdown(ui, p, "lang_det_mode", cur_label, 165.0, &opts, &cur) {
                bridge::run_settings_action(move |app| {
                    shortcut::change_language_detection_setting(app, val)
                });
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Lazy Stream Close", "Keep audio stream open briefly between bursts.", |ui| {
            let mut val = s.lazy_stream_close;
            if widgets::toggle_switch(ui, p, "adv_lazy_stream_close", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_lazy_stream_close_setting(app, val));
            }
        });
    });
    ui.add_space(12.0);

    // === History Retention ===
    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "History Storage");
        ui.add_space(8.0);
        widgets::setting_row(ui, p, "History Limit", "Maximum unsaved dictations retained (0 keeps none).", |ui| {
            if let Some(limit) = widgets::wispr_drag_num(ui, "adv_history_limit", s.history_limit, 0..=5000) {
                bridge::update_history_limit(limit);
            }
        });
        ui.separator();
        widgets::setting_row(ui, p, "Recording Retention", "Choose how long voice files and text history are kept.", |ui| {
            let cur = s.recording_retention_period;
            let opts = vec![
                (RecordingRetentionPeriod::DontSave, "Don't save history".to_string()),
                (RecordingRetentionPeriod::PreserveLimit, "Match history limit".to_string()),
                (RecordingRetentionPeriod::Days3, "3 days".to_string()),
                (RecordingRetentionPeriod::Weeks2, "2 weeks".to_string()),
                (RecordingRetentionPeriod::Months3, "3 months".to_string()),
                (RecordingRetentionPeriod::Never, "Never delete".to_string()),
            ];
            let cur_label = match cur {
                RecordingRetentionPeriod::DontSave => "Don't save history",
                RecordingRetentionPeriod::Never => "Never delete",
                RecordingRetentionPeriod::PreserveLimit => "Match history limit",
                RecordingRetentionPeriod::Days3 => "3 days",
                RecordingRetentionPeriod::Weeks2 => "2 weeks",
                RecordingRetentionPeriod::Months3 => "3 months",
            };
            if let Some(val) = widgets::wispr_dropdown(ui, p, "ret_period", cur_label, 185.0, &opts, &cur) {
                bridge::update_retention_period(val);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if widgets::wispr_button(ui, p, "Open Recordings", ButtonVariant::Outline, false).clicked() {
                bridge::open_folder("recordings");
            }
            if widgets::wispr_button(ui, p, "Open Data Folder", ButtonVariant::Outline, false).clicked() {
                bridge::open_folder("data");
            }
            if snap.is_portable {
                widgets::badge(ui, p, "Portable Mode", BadgeTone::Brand);
            }
        });
    });
}
