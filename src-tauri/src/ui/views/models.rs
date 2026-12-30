//! Exact Wispr Flow **Directory/Catalog** UX (`hub.scss` Modules 201 & 144) adapted for **Models**:
//! - Clean serif header row with right-aligned search field & `RefreshCw` icon button
//! - Animated underline tabs (`All` | `Recommended` | `Downloaded` | `Streaming` | `Cloud API`)
//! - Uppercase tracked stage headings (`ACTIVE`, `LEGACY`, `AVAILABLE`)
//! - Flat `extensionCard` rows (`12px` radius, `16px 20px` padding, quiet `localBadge` pills, hover tint)

use super::{ModelsTab, ViewState};
use crate::managers::model::{ModelInfo, LANGUAGE_DETECTOR_ID};
use crate::settings::SttMode;
use crate::ui::bridge::{self, AppSnapshot, DownloadProgressInfo};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, mix_color, Palette, FATHOM_500};
use crate::ui::widgets::{self, BadgeTone, ButtonVariant};
use eframe::egui::{self, CornerRadius, Id, Rect, Stroke, StrokeKind, Ui};
use std::collections::HashMap;

pub fn render_header(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    downloads: &HashMap<String, DownloadProgressInfo>,
) {
    // Header row: title left, search + rescan icon right (pinned above scroll area)
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Models")
                .family(theme::serif_family())
                .size(30.0)
                .color(p.foreground),
        );
        if vs.models_tab != ModelsTab::CloudApi {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_action_btn(ui, p, "models_rescan", Icon::RefreshCw, "Rescan Local Models", 1.0, None) {
                    bridge::rescan_local_models();
                }
                ui.add_space(4.0);
                if !snap.language_detector_downloaded {
                    if let Some(dp) = downloads.get(LANGUAGE_DETECTOR_ID) {
                        ui.label(egui::RichText::new(format!("Detector {:.0}%", dp.percentage * 100.0)).size(11.5).color(p.foreground_tertiary));
                    } else if widgets::wispr_button(ui, p, "Lang Detector", ButtonVariant::Outline, true).clicked() {
                        bridge::download_language_detector();
                    }
                    ui.add_space(6.0);
                }
                widgets::search_field(ui, p, &mut vs.model_search, "Search models...", 200.0);
            });
        }
    });
    ui.add_space(10.0);

    // Module 144 animated underline tabs
    let tabs = [
        (ModelsTab::All, "All"),
        (ModelsTab::Recommended, "Recommended"),
        (ModelsTab::Downloaded, "Downloaded"),
        (ModelsTab::Streaming, "Streaming"),
        (ModelsTab::CloudApi, "Your API Keys"),
    ];
    if let Some(next) = widgets::underline_tabs(ui, p, "models_tabs", &tabs, vs.models_tab) {
        vs.models_tab = next;
    }
}

pub fn render_body(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    downloads: &HashMap<String, DownloadProgressInfo>,
) {
    if vs.models_tab == ModelsTab::CloudApi {
        render_cloud_api(ui, p, snap, vs);
        return;
    }

    // Active Cloud API indicator strip so switching between Local and Cloud stays obvious everywhere in Models
    if snap.settings.stt_mode == SttMode::Cloud {
        let provider_label = snap
            .settings
            .active_stt_provider()
            .map(|pr| pr.label.as_str())
            .unwrap_or("Cloud API");
        let model_label = snap.settings.active_stt_model();
        let ready = snap.settings.cloud_stt_ready();
        let w = (ui.available_width() - 2.0).max(200.0);
        stage_heading(ui, p, "ACTIVE");
        egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0, theme::DAWN_600))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(20, 14))
            .show(ui, |ui| {
                ui.set_width((w - 40.0).max(160.0));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{provider_label} · {model_label}"))
                                    .size(14.5)
                                    .strong()
                                    .color(p.foreground),
                            );
                            widgets::badge(
                                ui,
                                p,
                                if ready { "Cloud Active" } else { "Setup Needed" },
                                if ready { BadgeTone::Success } else { BadgeTone::Brand },
                            );
                        });
                        ui.label(
                            egui::RichText::new("Audio is sent to your configured Cloud API provider after local VAD.")
                                .size(12.5)
                                .color(p.foreground_tertiary),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::wispr_button(ui, p, "Configure", ButtonVariant::Secondary, true).clicked() {
                            vs.models_tab = ModelsTab::CloudApi;
                        }
                        ui.add_space(6.0);
                        if widgets::wispr_button(ui, p, "Use Local", ButtonVariant::Ghost, true).clicked() {
                            bridge::set_stt_mode(SttMode::Local);
                        }
                    });
                });
            });
        ui.add_space(16.0);
    }

    // Legacy / retired migration section
    if !snap.retired_models.is_empty() {
        stage_heading(ui, p, "LEGACY");
        for rm in &snap.retired_models {
            let w = (ui.available_width() - 2.0).max(200.0);
            egui::Frame::NONE
                .fill(p.background_tertiary)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ui.set_width((w - 40.0).max(160.0));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{} ({} MB)", rm.name, rm.size_mb)).size(14.0).color(p.foreground));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::wispr_button(ui, p, "Remove", ButtonVariant::Ghost, true).clicked() {
                                bridge::delete_retired_model(rm.id.clone());
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
        ui.add_space(8.0);
    }

    let query = vs.model_search.trim().to_lowercase();
    let filtered: Vec<&ModelInfo> = snap
        .models
        .iter()
        .filter(|m| match vs.models_tab {
            ModelsTab::All => true,
            ModelsTab::Recommended => m.is_recommended,
            ModelsTab::Downloaded => m.is_downloaded,
            ModelsTab::Streaming => m.supports_streaming,
            ModelsTab::CloudApi => false,
        })
        .filter(|m| {
            query.is_empty()
                || m.name.to_lowercase().contains(&query)
                || m.description.to_lowercase().contains(&query)
                || m.id.to_lowercase().contains(&query)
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
                    let msg = if snap.models.is_empty() {
                        "Loading model catalog..."
                    } else if vs.models_tab == ModelsTab::Downloaded {
                        "No downloaded models yet"
                    } else {
                        "No models match your filter"
                    };
                    ui.label(egui::RichText::new(msg).size(15.5).strong().color(p.foreground));
                });
            });
        return;
    }

    let active_models: Vec<_> = filtered
        .iter()
        .copied()
        .filter(|m| snap.settings.stt_mode == SttMode::Local && snap.settings.selected_model == m.id)
        .collect();
    let other_models: Vec<_> = filtered
        .iter()
        .copied()
        .filter(|m| !(snap.settings.stt_mode == SttMode::Local && snap.settings.selected_model == m.id))
        .collect();

    if !active_models.is_empty() {
        stage_heading(ui, p, "ACTIVE");
        for m in active_models {
            model_row_card(ui, p, snap, m, downloads.get(&m.id));
            ui.add_space(8.0);
        }
        ui.add_space(10.0);
    }

    if !other_models.is_empty() {
        stage_heading(ui, p, "AVAILABLE");
        for m in other_models {
            model_row_card(ui, p, snap, m, downloads.get(&m.id));
            ui.add_space(8.0);
        }
    }
}

fn stage_heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).size(11.0).strong().color(p.foreground_tertiary));
    ui.add_space(8.0);
}

fn model_row_card(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    m: &ModelInfo,
    dl_progress: Option<&DownloadProgressInfo>,
) {
    let is_local_mode = snap.settings.stt_mode == SttMode::Local;
    let is_active = is_local_mode && snap.settings.selected_model == m.id;
    let is_loaded = snap.loaded_model.as_deref() == Some(m.id.as_str());
    let row_id = Id::new(("model_ext_card", &m.id));
    let last_rect = ui.data(|d| d.get_temp::<Rect>(row_id));
    let any_popup = ui.memory(|m| m.any_popup_open());
    let is_hovered = !any_popup && last_rect.is_some_and(|r| ui.rect_contains_pointer(r));
    let hover_t = ui.ctx().animate_bool_responsive(row_id.with("hov"), is_hovered);

    let bg = mix_color(p.card, p.background_tertiary, hover_t * 0.85);
    let border = if is_active { theme::DAWN_600 } else { p.border };
    let w = (ui.available_width() - 2.0).max(200.0);

    let resp = egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(20, 14))
        .show(ui, |ui| {
            ui.set_width((w - 40.0).max(160.0));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((w - 200.0).max(160.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(egui::RichText::new(&m.name).size(15.0).strong().color(p.foreground));
                        local_pill(ui, p, &format!("{} MB", m.size_mb));
                        if is_active {
                            widgets::badge(ui, p, if is_loaded { "Loaded" } else { "Active" }, BadgeTone::Success);
                        }
                        if m.supports_streaming {
                            widgets::badge(ui, p, "Live", BadgeTone::Chord);
                        }
                    });
                    ui.add_space(3.0);
                    ui.add(egui::Label::new(egui::RichText::new(&m.description).size(13.0).color(p.foreground_tertiary)).wrap());
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        score_meter(ui, p, "Accuracy", m.accuracy_score, FATHOM_500);
                        ui.add_space(14.0);
                        score_meter(ui, p, "Speed", m.speed_score, theme::DAWN_600);
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(dp) = dl_progress {
                        ui.vertical(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::wispr_button(ui, p, "Cancel", ButtonVariant::Outline, true).clicked() {
                                    bridge::cancel_download(m.id.clone());
                                }
                            });
                            let mbps = dp.bytes_per_sec / (1024.0 * 1024.0);
                            ui.label(
                                egui::RichText::new(format!("{:.0}% · {:.1} MB/s", dp.percentage * 100.0, mbps))
                                    .size(11.0)
                                    .color(p.foreground_tertiary),
                            );
                        });
                    } else if m.is_downloaded {
                        if widgets::icon_action_btn(ui, p, ("m_del", &m.id), Icon::Trash, "Delete Model", hover_t.max(0.25), Some(p.destructive)) {
                            bridge::delete_model(m.id.clone());
                        }
                        if !is_active
                            && widgets::wispr_button(ui, p, "Use", ButtonVariant::Primary, true).clicked()
                        {
                            bridge::select_model(m.id.clone());
                        }
                    } else if widgets::wispr_button(ui, p, "Download", ButtonVariant::Secondary, true).clicked() {
                        bridge::download_model(m.id.clone());
                    }
                });
            });

            if let Some(dp) = dl_progress {
                ui.add_space(8.0);
                widgets::progress_bar(ui, p, dp.percentage, 4.0, theme::DAWN_600);
            }
        });
    ui.data_mut(|d| d.insert_temp(row_id, resp.response.rect));
    let _ = StrokeKind::Inside;
}

fn local_pill(ui: &mut Ui, p: &Palette, text: &str) {
    let font = egui::FontId::proportional(10.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), p.foreground_secondary);
    let (r, _) = ui.allocate_exact_size(egui::vec2(galley.size().x + 14.0, 18.0), egui::Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(255), p.background_secondary);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, font, p.foreground_secondary);
}

fn score_meter(ui: &mut Ui, p: &Palette, label: &str, value: f32, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(egui::RichText::new(label).size(10.5).color(p.foreground_tertiary));
        ui.allocate_ui(egui::vec2(52.0, 4.0), |ui| {
            widgets::progress_bar(ui, p, value, 4.0, color);
        });
    });
}

fn provider_meta(id: &str) -> (&'static str, &'static str, egui::Color32, Option<&'static str>, &'static [&'static str]) {
    match id {
        "groq" => (
            "G",
            "Fast Whisper transcription.",
            egui::Color32::from_rgb(0xf5, 0x50, 0x36),
            Some("https://console.groq.com/keys"),
            &["whisper-large-v3-turbo", "whisper-large-v3"],
        ),
        "openai" => (
            "O",
            "gpt-transcribe.",
            egui::Color32::from_rgb(0x10, 0xa3, 0x7f),
            Some("https://platform.openai.com/api-keys"),
            &["gpt-transcribe", "gpt-4o-transcribe", "gpt-4o-mini-transcribe", "whisper-1"],
        ),
        "elevenlabs" => (
            "II",
            "Scribe transcription.",
            egui::Color32::from_rgb(0x7c, 0x86, 0x99),
            Some("https://elevenlabs.io/app/settings/api-keys"),
            &["scribe_v3", "scribe_v2", "scribe_v2_medical", "scribe_v1"],
        ),
        "openrouter" => (
            "R",
            "Speech-to-text models from many providers.",
            egui::Color32::from_rgb(0x73, 0x57, 0xff),
            Some("https://openrouter.ai/settings/keys"),
            &["microsoft/mai-transcribe-2", "openai/whisper-large-v3"],
        ),
        "vercel_ai_gateway" => (
            "^",
            "Speech-to-text models from many providers.",
            egui::Color32::from_rgb(0x88, 0x88, 0x8f),
            Some("https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai-gateway%2Fapi-keys"),
            &["openai/gpt-transcribe"],
        ),
        "gemini" => (
            "G*",
            "Gemini Transcribe 1 & Live streaming.",
            egui::Color32::from_rgb(0x42, 0x85, 0xf4),
            Some("https://aistudio.google.com/apikey"),
            &["gemini-transcribe-1", "gemini-transcribe-live-1", "gemini-3.5-transcribe"],
        ),
        "deepgram" => (
            "D",
            "Nova-3 transcription.",
            egui::Color32::from_rgb(0x13, 0xef, 0x93),
            Some("https://console.deepgram.com"),
            &["nova-3", "nova-3-medical", "nova-2"],
        ),
        "mistral" => (
            "M",
            "Voxtral transcription.",
            egui::Color32::from_rgb(0xff, 0x82, 0x05),
            Some("https://console.mistral.ai/api-keys"),
            &["voxtral-mini-latest", "voxtral-small-transcribe-3-0"],
        ),
        "assemblyai" => (
            "A",
            "High-accuracy speech recognition.",
            egui::Color32::from_rgb(0x28, 0x62, 0xf6),
            Some("https://www.assemblyai.com/dashboard/api-keys"),
            &["assemblyai-stt-3-7", "universal-2"],
        ),
        "microsoft_foundry" => (
            "Az",
            "MAI-Transcribe-2.5, MAI-Transcribe-2.",
            egui::Color32::from_rgb(0x00, 0x89, 0xd6),
            Some("https://ai.azure.com"),
            &["MAI-Transcribe-2.5", "MAI-Transcribe-2"],
        ),
        "cartesia" => (
            "C",
            "Ink: live English, files in 99 languages.",
            egui::Color32::from_rgb(0x9a, 0xa2, 0xb1),
            Some("https://play.cartesia.ai/keys"),
            &["ink-whisper", "ink-2"],
        ),
        "cohere" => (
            "Co",
            "Cohere Transcribe in 14 languages.",
            egui::Color32::from_rgb(0x39, 0x59, 0x4d),
            Some("https://dashboard.cohere.com/api-keys"),
            &["cohere-transcribe-03-2026"],
        ),
        "fireworks" => (
            "F",
            "Whisper models.",
            egui::Color32::from_rgb(0x7c, 0x3a, 0xed),
            Some("https://fireworks.ai/settings/users/api-keys"),
            &["whisper-v3", "whisper-v3-turbo"],
        ),
        "sarvam" => (
            "S",
            "Saaras v3 for Indian languages and English.",
            egui::Color32::from_rgb(0x64, 0x74, 0x8b),
            Some("https://dashboard.sarvam.ai"),
            &["saaras:v3"],
        ),
        "straico" => (
            "St",
            "Whisper with your Straico subscription.",
            egui::Color32::from_rgb(0x63, 0x66, 0xf1),
            Some("https://platform.straico.com/settings-api"),
            &["openai/gpt-4o-mini"],
        ),
        "alibaba" => (
            "Al",
            "Qwen ASR, Fun-ASR Flash.",
            egui::Color32::from_rgb(0xff, 0x6a, 0x00),
            Some("https://modelstudio.console.alibabacloud.com/ap-southeast-1/settings/api-key"),
            &["qwen-audio-3.0-asr-flash", "fun-asr-flash-2026-06-15"],
        ),
        "xai" => (
            "X",
            "Grok speech-to-text.",
            egui::Color32::from_rgb(0x94, 0xa3, 0xb8),
            Some("https://console.x.ai"),
            &[],
        ),
        _ => (
            "{}",
            "Your own OpenAI-compatible endpoint.",
            egui::Color32::from_rgb(0x66, 0x66, 0x66),
            None,
            &[],
        ),
    }
}

fn provider_mode_options(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "assemblyai" => &[
            ("batch", "Batch"),
            ("sync", "Sync"),
            ("dictation", "Dictation"),
        ],
        "elevenlabs" => &[("clean", "Clean"), ("verbatim", "Verbatim")],
        "gemini" => &[("clean", "Clean"), ("verbatim", "Verbatim")],
        "sarvam" => &[
            ("transcribe", "Transcribe"),
            ("translate", "Translate"),
            ("verbatim", "Verbatim"),
            ("translit", "Transliterate"),
            ("codemix", "Code-mix"),
        ],
        _ => &[],
    }
}

/// Curated per-provider language options `(api_code, display_label)`.
/// Always starts with `("auto", "Auto-detect")`, followed by the languages
/// each Cloud STT model natively supports.
fn provider_language_options(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "assemblyai" => &[
            ("auto", "Auto-detect"),
            ("af", "Afrikaans"),
            ("ar", "Arabic"),
            ("yue", "Cantonese"),
            ("ca", "Catalan"),
            ("zh", "Chinese (Mandarin)"),
            ("da", "Danish"),
            ("nl", "Dutch"),
            ("en", "English"),
            ("et", "Estonian"),
            ("fi", "Finnish"),
            ("fr", "French"),
            ("gl", "Galician"),
            ("de", "German"),
            ("he", "Hebrew"),
            ("hi", "Hindi"),
            ("it", "Italian"),
            ("ja", "Japanese"),
            ("ko", "Korean"),
            ("mr", "Marathi"),
            ("no", "Norwegian"),
            ("nn", "Norwegian Nynorsk"),
            ("fa", "Persian"),
            ("pt", "Portuguese"),
            ("ro", "Romanian"),
            ("ru", "Russian"),
            ("es", "Spanish"),
            ("sv", "Swedish"),
            ("tr", "Turkish"),
            ("ur", "Urdu"),
            ("vi", "Vietnamese"),
            ("xh", "Xhosa"),
            ("zu", "Zulu"),
        ],
        "sarvam" => &[
            ("auto", "Auto-detect"),
            ("as-IN", "Assamese"),
            ("bn-IN", "Bengali"),
            ("brx-IN", "Bodo"),
            ("doi-IN", "Dogri"),
            ("en-IN", "English (India)"),
            ("gu-IN", "Gujarati"),
            ("hi-IN", "Hindi"),
            ("kn-IN", "Kannada"),
            ("ks-IN", "Kashmiri"),
            ("kok-IN", "Konkani"),
            ("mai-IN", "Maithili"),
            ("ml-IN", "Malayalam"),
            ("mni-IN", "Manipuri"),
            ("mr-IN", "Marathi"),
            ("ne-IN", "Nepali"),
            ("od-IN", "Odia"),
            ("pa-IN", "Punjabi"),
            ("sa-IN", "Sanskrit"),
            ("sat-IN", "Santali"),
            ("sd-IN", "Sindhi"),
            ("ta-IN", "Tamil"),
            ("te-IN", "Telugu"),
            ("ur-IN", "Urdu"),
        ],
        "cohere" => &[
            ("auto", "Auto-detect"),
            ("ar", "Arabic"),
            ("zh", "Chinese (Mandarin)"),
            ("nl", "Dutch"),
            ("en", "English"),
            ("fr", "French"),
            ("de", "German"),
            ("el", "Greek"),
            ("it", "Italian"),
            ("ja", "Japanese"),
            ("ko", "Korean"),
            ("pl", "Polish"),
            ("pt", "Portuguese"),
            ("es", "Spanish"),
            ("vi", "Vietnamese"),
        ],
        "deepgram" => &[
            ("auto", "Auto-detect"),
            ("multi", "Multilingual (auto)"),
            ("ar", "Arabic"),
            ("bg", "Bulgarian"),
            ("ca", "Catalan"),
            ("zh", "Chinese (Mandarin)"),
            ("cs", "Czech"),
            ("da", "Danish"),
            ("nl", "Dutch"),
            ("en", "English"),
            ("en-GB", "English (UK)"),
            ("en-US", "English (US)"),
            ("et", "Estonian"),
            ("fi", "Finnish"),
            ("fr", "French"),
            ("de", "German"),
            ("el", "Greek"),
            ("hi", "Hindi"),
            ("hu", "Hungarian"),
            ("it", "Italian"),
            ("ja", "Japanese"),
            ("ko", "Korean"),
            ("lv", "Latvian"),
            ("lt", "Lithuanian"),
            ("ms", "Malay"),
            ("no", "Norwegian"),
            ("pl", "Polish"),
            ("pt", "Portuguese"),
            ("pt-BR", "Portuguese (Brazil)"),
            ("ro", "Romanian"),
            ("ru", "Russian"),
            ("sk", "Slovak"),
            ("es", "Spanish"),
            ("sv", "Swedish"),
            ("tr", "Turkish"),
            ("uk", "Ukrainian"),
            ("vi", "Vietnamese"),
        ],
        "gemini" => &[
            ("auto", "Auto-detect"),
            ("ar-EG", "Arabic (Egypt)"),
            ("ar-SA", "Arabic (Saudi)"),
            ("bn-IN", "Bengali (India)"),
            ("zh", "Chinese (Simplified)"),
            ("zh-Hant", "Chinese (Traditional)"),
            ("cs-CZ", "Czech"),
            ("da-DK", "Danish"),
            ("nl-NL", "Dutch"),
            ("en-IN", "English (India)"),
            ("en-GB", "English (UK)"),
            ("en-US", "English (US)"),
            ("fi-FI", "Finnish"),
            ("fr-FR", "French"),
            ("de-DE", "German"),
            ("el-GR", "Greek"),
            ("gu-IN", "Gujarati (India)"),
            ("he-IL", "Hebrew"),
            ("hi-IN", "Hindi (India)"),
            ("hu-HU", "Hungarian"),
            ("id-ID", "Indonesian"),
            ("it-IT", "Italian"),
            ("ja-JP", "Japanese"),
            ("kn-IN", "Kannada (India)"),
            ("ko-KR", "Korean"),
            ("ms-MY", "Malay"),
            ("ml-IN", "Malayalam (India)"),
            ("mr-IN", "Marathi (India)"),
            ("no-NO", "Norwegian"),
            ("fa-IR", "Persian"),
            ("pl-PL", "Polish"),
            ("pt-BR", "Portuguese (Brazil)"),
            ("pt-PT", "Portuguese (Portugal)"),
            ("pa-IN", "Punjabi (India)"),
            ("ro-RO", "Romanian"),
            ("ru-RU", "Russian"),
            ("es-419", "Spanish (LatAm)"),
            ("es-ES", "Spanish (Spain)"),
            ("es-US", "Spanish (US)"),
            ("sv-SE", "Swedish"),
            ("ta-IN", "Tamil (India)"),
            ("te-IN", "Telugu (India)"),
            ("th-TH", "Thai"),
            ("tr-TR", "Turkish"),
            ("uk-UA", "Ukrainian"),
            ("ur-IN", "Urdu (India)"),
            ("vi-VN", "Vietnamese"),
        ],
        _ => &[
            ("auto", "Auto-detect"),
            ("af", "Afrikaans"),
            ("ar", "Arabic"),
            ("hy", "Armenian"),
            ("az", "Azerbaijani"),
            ("bn", "Bengali"),
            ("bs", "Bosnian"),
            ("bg", "Bulgarian"),
            ("yue", "Cantonese"),
            ("ca", "Catalan"),
            ("zh", "Chinese"),
            ("hr", "Croatian"),
            ("cs", "Czech"),
            ("da", "Danish"),
            ("nl", "Dutch"),
            ("en", "English"),
            ("et", "Estonian"),
            ("fi", "Finnish"),
            ("fr", "French"),
            ("gl", "Galician"),
            ("de", "German"),
            ("el", "Greek"),
            ("gu", "Gujarati"),
            ("he", "Hebrew"),
            ("hi", "Hindi"),
            ("hu", "Hungarian"),
            ("id", "Indonesian"),
            ("it", "Italian"),
            ("ja", "Japanese"),
            ("kn", "Kannada"),
            ("ko", "Korean"),
            ("lv", "Latvian"),
            ("lt", "Lithuanian"),
            ("ms", "Malay"),
            ("ml", "Malayalam"),
            ("mr", "Marathi"),
            ("ne", "Nepali"),
            ("no", "Norwegian"),
            ("fa", "Persian"),
            ("pl", "Polish"),
            ("pt", "Portuguese"),
            ("pa", "Punjabi"),
            ("ro", "Romanian"),
            ("ru", "Russian"),
            ("sr", "Serbian"),
            ("sk", "Slovak"),
            ("sl", "Slovenian"),
            ("es", "Spanish"),
            ("sw", "Swahili"),
            ("sv", "Swedish"),
            ("ta", "Tamil"),
            ("te", "Telugu"),
            ("th", "Thai"),
            ("tr", "Turkish"),
            ("uk", "Ukrainian"),
            ("ur", "Urdu"),
            ("vi", "Vietnamese"),
        ],
    }
}

fn provider_badge(ui: &mut Ui, id: &str, is_dark: bool, sz: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(sz, sz), egui::Sense::hover());
    crate::ui::provider_icons::paint_logo(ui, rect.center(), sz, id, is_dark, (sz * 0.25).round() as u8);
}

fn paint_chevron_right(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    let st = Stroke::new(1.4, col);
    painter.line_segment([c + egui::vec2(-2.0, -3.8), c + egui::vec2(2.2, 0.0)], st);
    painter.line_segment([c + egui::vec2(2.2, 0.0), c + egui::vec2(-2.0, 3.8)], st);
}

fn paint_chevron_left(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    let st = Stroke::new(1.4, col);
    painter.line_segment([c + egui::vec2(2.0, -3.8), c + egui::vec2(-2.2, 0.0)], st);
    painter.line_segment([c + egui::vec2(-2.2, 0.0), c + egui::vec2(2.0, 3.8)], st);
}

fn render_cloud_api(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;
    let table_w = (ui.available_width() - 2.0).max(320.0);
    let accent = if p.is_dark { egui::Color32::from_rgb(0x28, 0x8f, 0xff) } else { theme::CHORD_600 };

    // Subtle 1-line subtitle matching Spokenly ("Pick the model that turns your voice into text.")
    ui.label(
        egui::RichText::new("Pick the API model that turns your voice into text.")
            .size(13.0)
            .color(p.foreground_tertiary),
    );
    ui.add_space(16.0);

    let configured: Vec<&crate::settings::SttProvider> = s
        .stt_providers
        .iter()
        .filter(|pr| {
            let has_key = s
                .stt_api_keys
                .get(&pr.id)
                .is_some_and(|k| !k.trim().is_empty());
            let saved_custom = pr.id == "custom"
                && (s.stt_provider_states.contains_key("custom")
                    || (s.stt_mode == SttMode::Cloud && s.stt_provider_id == "custom"));
            has_key || saved_custom
        })
        .collect();

    // === Single Spokenly-style bordered table (Header + Rows + Footer inside ONE box) ===
    let status_x_off = (table_w * 0.64).max(240.0);
    let green_ok = if p.is_dark { egui::Color32::from_rgb(0x2e, 0xc9, 0x73) } else { p.success };
    let col_name = if p.is_dark { egui::Color32::from_rgb(0xf4, 0xf5, 0xf7) } else { p.foreground };
    let col_mono = if p.is_dark { egui::Color32::from_rgb(0xa8, 0xad, 0xb7) } else { p.foreground_secondary };
    let col_muted = if p.is_dark { egui::Color32::from_rgb(0x8e, 0x93, 0x9d) } else { p.foreground_tertiary };
    let col_text_x = 100.0;
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(table_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            // Table header strip
            let (hdr_r, _) = ui.allocate_exact_size(egui::vec2(table_w, 36.0), egui::Sense::hover());
            ui.painter().rect_filled(
                hdr_r,
                CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 },
                p.background_tertiary,
            );
            let hdr_font = egui::FontId::proportional(10.5);
            ui.painter().text(
                egui::Pos2::new(hdr_r.left() + col_text_x, hdr_r.center().y),
                egui::Align2::LEFT_CENTER,
                "MODEL",
                hdr_font.clone(),
                col_muted,
            );
            ui.painter().text(
                egui::Pos2::new(hdr_r.left() + status_x_off, hdr_r.center().y),
                egui::Align2::LEFT_CENTER,
                "STATUS",
                hdr_font,
                col_muted,
            );

            // Hairline below header
            let (d0, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(d0, CornerRadius::ZERO, p.border);

            if configured.is_empty() {
                // Minimal empty state: title + single centered "+ Add Provider" action
                let empty_pad = if table_w >= 1100.0 { 64.0 } else { 44.0 };
                ui.add_space(empty_pad);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("No API keys for dictation")
                            .size(14.5)
                            .strong()
                            .color(p.foreground),
                    );
                    ui.add_space(16.0);
                    if widgets::wispr_button(ui, p, "+  Add Provider", ButtonVariant::Primary, true).clicked() {
                        vs.stt_loaded_provider.clear();
                        vs.stt_show_api_key = false;
                        vs.stt_editing_provider = None;
                        vs.stt_test_status = None;
                        vs.stt_testing = false;
                        vs.stt_pending_close_on_ok = false;
                        vs.stt_modal_open = true;
                    }
                });
                ui.add_space(empty_pad);
            } else {
                for (idx, pr) in configured.iter().enumerate() {
                    if idx > 0 {
                        let (dr, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
                        ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                    }
                    let is_active = s.stt_mode == SttMode::Cloud && s.stt_provider_id == pr.id;
                    let (_glyph, _desc, _tint, _url, _models) = provider_meta(&pr.id);
                    let model = s
                        .stt_models
                        .get(&pr.id)
                        .cloned()
                        .filter(|m| !m.trim().is_empty())
                        .unwrap_or_else(|| pr.default_model.clone());
                    let is_row_testing = vs.stt_testing_provider.as_deref() == Some(pr.id.as_str());
                    let state_str = s
                        .stt_provider_states
                        .get(&pr.id)
                        .map(|s| s.as_str())
                        .unwrap_or("not_tested");
                    let (status_dot_col, status_txt_col, status_txt) = if is_row_testing {
                        (col_muted, col_muted, "Testing...")
                    } else {
                        match state_str {
                            "tested" => (green_ok, green_ok, "Connection tested"),
                            "failed" => (p.destructive, p.destructive, "Connection failed"),
                            _ => (col_muted, col_muted, "Not tested"),
                        }
                    };

                    let row_h = if is_active { 88.0 } else { 68.0 };
                    let (row_r, row_resp) = ui.allocate_exact_size(egui::vec2(table_w, row_h), egui::Sense::click());
                    let any_popup = ui.memory(|m| m.any_popup_open());
                    let is_hov = !any_popup && ui.rect_contains_pointer(row_r);
                    let row_bg = if is_active {
                        if p.is_dark {
                            egui::Color32::from_rgb(0x1c, 0x26, 0x35)
                        } else {
                            theme::DAWN_400.gamma_multiply(0.28)
                        }
                    } else if is_hov {
                        p.background_tertiary
                    } else {
                        p.card
                    };
                    ui.painter().rect_filled(row_r, CornerRadius::ZERO, row_bg);

                    // Left radio button (vertically centered with logo + text stack)
                    let mid_y = row_r.center().y;
                    let radio_c = egui::Pos2::new(row_r.left() + 26.0, mid_y);
                    if is_active {
                        ui.painter().circle_stroke(radio_c, 6.5, Stroke::new(1.5, accent));
                        ui.painter().circle_filled(radio_c, 3.0, accent);
                    } else {
                        ui.painter().circle_stroke(radio_c, 6.5, Stroke::new(1.4, p.border_strong));
                    }

                    // Square rounded provider logo (40x40, true vertical center)
                    crate::ui::provider_icons::paint_logo(
                        ui,
                        egui::Pos2::new(row_r.left() + 64.0, mid_y),
                        40.0,
                        &pr.id,
                        p.is_dark,
                        9,
                    );

                    // Name + monospace model ID (clipped before STATUS column)
                    let text_x = row_r.left() + col_text_x;
                    let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                        egui::Pos2::new(text_x, row_r.top()),
                        egui::Pos2::new((row_r.left() + status_x_off - 16.0).max(text_x + 40.0), row_r.bottom()),
                    ));
                    let (name_y, model_y) = if is_active {
                        (mid_y - 20.0, mid_y + 1.0)
                    } else {
                        (mid_y - 9.0, mid_y + 10.0)
                    };
                    let name_g = text_clip.text(
                        egui::Pos2::new(text_x, name_y),
                        egui::Align2::LEFT_CENTER,
                        &pr.label,
                        egui::FontId::proportional(14.5),
                        col_name,
                    );
                    if crate::stt_live::supports_live_cloud_streaming(&pr.id) {
                        let live_r = Rect::from_min_size(
                            egui::Pos2::new(name_g.right() + 8.0, name_y - 8.5),
                            egui::vec2(34.0, 17.0),
                        );
                        text_clip.rect_filled(live_r, CornerRadius::same(255), p.upgrade_bg);
                        text_clip.text(
                            live_r.center(),
                            egui::Align2::CENTER_CENTER,
                            "Live",
                            egui::FontId::proportional(9.5),
                            p.upgrade_fg,
                        );
                    }
                    let model_display = if model.trim().is_empty() && pr.id == "xai" {
                        "Default (Grok STT)".to_string()
                    } else {
                        model.clone()
                    };
                    text_clip.text(
                        egui::Pos2::new(text_x, model_y),
                        egui::Align2::LEFT_CENTER,
                        &model_display,
                        egui::FontId::monospace(12.0),
                        col_mono,
                    );

                    // Inline quiet actions right under model ID on active row (exact Spokenly polish)
                    let mut action_clicked = false;
                    let mut child_hovered = false;
                    if is_active {
                        let act_y = mid_y + 22.0;
                        let mut act_x = text_x;
                        if state_str != "tested" || is_row_testing {
                            let test_lbl = if is_row_testing { "Testing…" } else { "Test it" };
                            let test_w = if is_row_testing { 58.0 } else { 44.0 };
                            let test_r = Rect::from_min_size(egui::Pos2::new(act_x, act_y - 9.0), egui::vec2(test_w, 18.0));
                            let test_resp = ui.interact(test_r, Id::new(("stt_inline_test", &pr.id)), egui::Sense::click());
                            ui.painter().text(
                                egui::Pos2::new(test_r.left(), act_y),
                                egui::Align2::LEFT_CENTER,
                                test_lbl,
                                egui::FontId::proportional(12.0),
                                if is_row_testing {
                                    col_muted
                                } else if test_resp.hovered() {
                                    col_name
                                } else {
                                    accent
                                },
                            );
                            if test_resp.hovered() {
                                child_hovered = true;
                                if !is_row_testing {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                            }
                            if test_resp.clicked() && !is_row_testing {
                                action_clicked = true;
                                vs.stt_testing_provider = Some(pr.id.clone());
                                bridge::test_existing_stt_provider(pr.id.clone());
                            }
                            act_x += test_w + 14.0;
                        }

                        let set_r = Rect::from_min_size(egui::Pos2::new(act_x, act_y - 9.0), egui::vec2(68.0, 18.0));
                        let set_resp = ui.interact(set_r, Id::new(("stt_inline_set", &pr.id)), egui::Sense::click());
                        let set_col = if set_resp.hovered() { col_name } else { col_muted };
                        crate::ui::icons::paint(
                            ui.painter(),
                            egui::Pos2::new(set_r.left() + 6.0, act_y),
                            12.0,
                            Icon::Settings,
                            set_col,
                            1.45,
                        );
                        ui.painter().text(
                            egui::Pos2::new(set_r.left() + 17.0, act_y),
                            egui::Align2::LEFT_CENTER,
                            "Settings",
                            egui::FontId::proportional(12.0),
                            set_col,
                        );
                        if set_resp.hovered() {
                            child_hovered = true;
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if set_resp.clicked() {
                            action_clicked = true;
                            vs.stt_settings_loaded_for.clear();
                            vs.stt_settings_provider = Some(pr.id.clone());
                        }
                    }

                    // STATUS column: colored dot + matching tinted label
                    let st_x = row_r.left() + status_x_off;
                    let st_y = mid_y;
                    ui.painter().circle_filled(egui::Pos2::new(st_x + 3.0, st_y), 3.0, status_dot_col);
                    ui.painter().text(
                        egui::Pos2::new(st_x + 12.0, st_y),
                        egui::Align2::LEFT_CENTER,
                        status_txt,
                        egui::FontId::proportional(12.5),
                        status_txt_col,
                    );

                    // Quiet "Use" link on inactive rows (always visible in Local mode, or on hover)
                    // so switching back from Local -> Gemini (or between providers) is unmistakable.
                    let mut use_btn_hovered = false;
                    let mut use_btn_clicked = false;
                    if !is_active && (s.stt_mode == SttMode::Local || is_hov) {
                        let use_r = Rect::from_center_size(
                            egui::Pos2::new(row_r.right() - 62.0, st_y),
                            egui::vec2(40.0, 24.0),
                        );
                        let use_resp = ui.interact(use_r, Id::new(("stt_row_use", &pr.id)), egui::Sense::click());
                        use_btn_hovered = use_resp.hovered();
                        if use_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        ui.painter().text(
                            use_r.center(),
                            egui::Align2::CENTER_CENTER,
                            "Use",
                            egui::FontId::proportional(12.0),
                            if use_resp.hovered() { col_name } else { accent },
                        );
                        if use_resp.clicked() && !any_popup {
                            use_btn_clicked = true;
                        }
                    }

                    // Right overflow `...` menu button
                    let menu_r = Rect::from_center_size(
                        egui::Pos2::new(row_r.right() - 28.0, st_y),
                        egui::vec2(28.0, 28.0),
                    );
                    let menu_id = Id::new(("stt_row_menu", &pr.id));
                    let popup_id = menu_id.with("popup");
                    let menu_resp = ui.interact(menu_r, menu_id, egui::Sense::click());
                    if menu_resp.hovered() {
                        child_hovered = true;
                        ui.painter().rect_filled(menu_r, CornerRadius::same(6), p.sidebar_item_active);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    for dx in [-5.0_f32, 0.0, 5.0] {
                        ui.painter().circle_filled(
                            egui::Pos2::new(menu_r.center().x + dx, st_y),
                            1.35,
                            col_muted,
                        );
                    }
                    if menu_resp.clicked() {
                        action_clicked = true;
                        ui.memory_mut(|m| m.toggle_popup(popup_id));
                    }
                    egui::popup::popup_below_widget(
                        ui,
                        popup_id,
                        &menu_resp,
                        egui::PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            ui.set_min_width(148.0);
                            if !is_active && ui.button("Use This Provider").clicked() {
                                bridge::activate_stt_provider(pr.id.clone(), pr.label.clone());
                            }
                            if ui.button("Settings").clicked() {
                                vs.stt_settings_loaded_for.clear();
                                vs.stt_settings_provider = Some(pr.id.clone());
                            }
                            if ui.button("Edit Key / Model").clicked() {
                                vs.stt_loaded_provider.clear();
                                vs.stt_show_api_key = false;
                                vs.stt_test_status = None;
                                vs.stt_editing_provider = Some(pr.id.clone());
                                vs.stt_modal_open = true;
                            }
                            if ui.button("Test Connection").clicked() {
                                vs.stt_testing_provider = Some(pr.id.clone());
                                bridge::test_existing_stt_provider(pr.id.clone());
                            }
                            if is_active && ui.button("Switch to Local").clicked() {
                                bridge::set_stt_mode(SttMode::Local);
                            }
                            ui.separator();
                            if ui
                                .button(egui::RichText::new("Delete").color(p.destructive))
                                .clicked()
                            {
                                bridge::remove_stt_provider(pr.id.clone());
                            }
                        },
                    );

                    // Clicking row (or quiet "Use" link) atomically selects & activates Cloud mode
                    let pointer_on_child = child_hovered || use_btn_hovered || ui.rect_contains_pointer(menu_r);
                    if !any_popup && row_resp.hovered() && !action_clicked && !pointer_on_child && !is_active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if use_btn_clicked
                        || (!any_popup && row_resp.clicked() && !action_clicked && !pointer_on_child && !is_active)
                    {
                        bridge::activate_stt_provider(pr.id.clone(), pr.label.clone());
                    }
                }
            }

            // Integrated table footer bar when rows exist (or Cloud mode needs "Use Local")
            if !configured.is_empty() || s.stt_mode == SttMode::Cloud {
                let (df, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(df, CornerRadius::ZERO, p.border);
                let (ftr_r, _) = ui.allocate_exact_size(egui::vec2(table_w, 46.0), egui::Sense::hover());
                if !configured.is_empty() {
                    let add_r = Rect::from_min_size(
                        egui::Pos2::new(ftr_r.left() + 20.0, ftr_r.center().y - 12.0),
                        egui::vec2(124.0, 24.0),
                    );
                    let add_resp = ui.interact(add_r, Id::new("stt_add_provider_btn"), egui::Sense::click());
                    if add_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let add_col = if add_resp.hovered() { col_name } else { accent };
                    crate::ui::icons::paint(
                        ui.painter(),
                        egui::Pos2::new(add_r.left() + 7.0, ftr_r.center().y),
                        13.5,
                        Icon::Plus,
                        add_col,
                        1.65,
                    );
                    ui.painter().text(
                        egui::Pos2::new(add_r.left() + 20.0, ftr_r.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Add Provider",
                        egui::FontId::proportional(13.0),
                        add_col,
                    );
                    if add_resp.clicked() {
                        vs.stt_loaded_provider.clear();
                        vs.stt_show_api_key = false;
                        vs.stt_editing_provider = None;
                        vs.stt_test_status = None;
                        vs.stt_testing = false;
                        vs.stt_pending_close_on_ok = false;
                        vs.stt_modal_open = true;
                    }
                }

                if s.stt_mode == SttMode::Cloud {
                    let loc_r = Rect::from_min_size(
                        egui::Pos2::new(ftr_r.right() - 104.0, ftr_r.center().y - 12.0),
                        egui::vec2(90.0, 24.0),
                    );
                    let loc_resp = ui.interact(loc_r, Id::new("stt_use_local_link"), egui::Sense::click());
                    if loc_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter().text(
                        egui::Pos2::new(loc_r.right(), ftr_r.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "Use Local",
                        egui::FontId::proportional(12.0),
                        if loc_resp.hovered() { col_name } else { col_muted },
                    );
                    if loc_resp.clicked() {
                        bridge::set_stt_mode(SttMode::Local);
                    }
                } else if !configured.is_empty() {
                    ui.painter().text(
                        egui::Pos2::new(ftr_r.right() - 16.0, ftr_r.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "Local mode active",
                        egui::FontId::proportional(11.5),
                        col_muted,
                    );
                }
            }
        });

    // === Centered Spokenly Modal ("Add Dictation Provider" / Edit Key & Model) ===
    if vs.stt_modal_open {
        render_provider_modal(ui.ctx(), p, snap, vs);
    }
    // === Centered Spokenly Provider Settings Modal (Mode, Language) ===
    if vs.stt_settings_provider.is_some() {
        render_provider_settings_modal(ui.ctx(), p, snap, vs);
    }
}

const ACCENT_DARK: egui::Color32 = egui::Color32::from_rgb(0x4a, 0x9e, 0xff);

fn render_provider_modal(ctx: &egui::Context, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let screen = ctx.screen_rect();
    let any_popup_open = ctx.memory(|m| m.any_popup_open());
    if !any_popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        vs.stt_modal_open = false;
        vs.stt_editing_provider = None;
        vs.stt_loaded_provider.clear();
        vs.stt_show_api_key = false;
        vs.stt_test_status = None;
        vs.stt_pending_close_on_ok = false;
        return;
    }

    // Interactive dimmed backdrop blocking click-throughs & closing on outside click
    let modal_rect_id = Id::new("stt_provider_modal_rect");
    let prev_modal_rect = ctx.data(|d| d.get_temp::<Rect>(modal_rect_id));
    let mut close_from_backdrop = false;
    egui::Area::new(Id::new("stt_modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, egui::Color32::from_black_alpha(145));
            let in_modal = ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| prev_modal_rect.is_some_and(|mr| mr.contains(pos)));
            if resp.clicked() && !any_popup_open && !in_modal {
                close_from_backdrop = true;
            }
        });

    let modal_w = 480.0_f32.min(screen.width() - 48.0).max(320.0);
    egui::Area::new(Id::new("stt_provider_modal"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let frame_resp = egui::Frame::NONE
                .fill(if p.is_dark { egui::Color32::from_rgb(0x1f, 0x1f, 0x20) } else { p.card })
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(CornerRadius::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(110),
                })
                .inner_margin(egui::Margin::symmetric(20, 18))
                .show(ui, |ui| {
                    ui.set_width(modal_w - 40.0);
                    let inner_w = modal_w - 40.0;

                    // Top row: Title left + circular close button right
                    let title = if let Some(ref eid) = vs.stt_editing_provider {
                        snap.settings
                            .stt_providers
                            .iter()
                            .find(|pr| &pr.id == eid)
                            .map(|pr| pr.label.as_str())
                            .unwrap_or("Configure Provider")
                    } else {
                        "Add Dictation Provider"
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(15.5).strong().color(p.foreground));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (cr, cresp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                            let close_bg = if p.is_dark {
                                if cresp.hovered() {
                                    egui::Color32::from_rgb(0x3a, 0x3a, 0x3d)
                                } else {
                                    egui::Color32::from_rgb(0x2d, 0x2d, 0x30)
                                }
                            } else if cresp.hovered() {
                                p.sidebar_item_active
                            } else {
                                p.background_tertiary
                            };
                            ui.painter().circle_filled(cr.center(), 13.0, close_bg);
                            crate::ui::icons::paint(ui.painter(), cr.center(), 13.0, Icon::Close, p.foreground_secondary, 1.6);
                            if cresp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if cresp.clicked() {
                                vs.stt_modal_open = false;
                                vs.stt_editing_provider = None;
                                vs.stt_loaded_provider.clear();
                                vs.stt_show_api_key = false;
                                vs.stt_test_status = None;
                                vs.stt_pending_close_on_ok = false;
                            }
                        });
                    });
                    ui.add_space(14.0);

                    if let Some(editing_id) = vs.stt_editing_provider.clone() {
                        let Some(pr) = snap.settings.stt_providers.iter().find(|pr| pr.id == editing_id).cloned() else {
                            vs.stt_editing_provider = None;
                            return;
                        };
                        if vs.stt_loaded_provider != editing_id {
                            vs.stt_loaded_provider = editing_id.clone();
                            vs.stt_test_status = None;
                            vs.stt_testing = false;
                            vs.stt_show_api_key = false;
                            vs.stt_pending_close_on_ok = false;
                            vs.stt_base_url_draft = pr.base_url.clone();
                            vs.stt_api_key_draft = snap.settings.stt_api_keys.get(&editing_id).cloned().unwrap_or_default();
                            vs.stt_model_draft = snap
                                .settings
                                .stt_models
                                .get(&editing_id)
                                .cloned()
                                .filter(|m| !m.trim().is_empty())
                                .unwrap_or_else(|| pr.default_model.clone());
                        }
                        render_provider_form(ui, p, snap, vs, &pr, inner_w);
                    } else {
                        // Fixed-height scrollable catalog inside centered Area (prevents egui height collapse on scroll)
                        let presets = &snap.settings.stt_providers;
                        let list_h = ((presets.len() as f32 * 45.0) - 1.0)
                            .min(430.0)
                            .min((screen.height() - 160.0).max(220.0));
                        egui::Frame::NONE
                            .fill(p.background_tertiary)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.set_min_height(list_h);
                                ui.set_max_height(list_h);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(inner_w, list_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        ui.set_min_size(egui::vec2(inner_w, list_h));
                                        ui.set_max_size(egui::vec2(inner_w, list_h));
                                        egui::ScrollArea::vertical()
                                            .id_salt("stt_provider_catalog_scroll")
                                            .min_scrolled_height(list_h)
                                            .max_height(list_h)
                                            .auto_shrink([false, false])
                                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                                            .show(ui, |ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                for (idx, pr) in presets.iter().enumerate() {
                                                    if idx > 0 {
                                                        let (dr, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                                                        ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                                                    }
                                                    let (_glyph, desc, _tint, _url, _models) = provider_meta(&pr.id);
                                                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(inner_w, 44.0), egui::Sense::click());
                                                    if resp.hovered() {
                                                        ui.painter().rect_filled(rect, CornerRadius::ZERO, p.sidebar_item_active);
                                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                    }
                                                    let cy = rect.center().y;
                                                    crate::ui::provider_icons::paint_logo(
                                                        ui,
                                                        egui::Pos2::new(rect.left() + 24.0, cy),
                                                        26.0,
                                                        &pr.id,
                                                        p.is_dark,
                                                        7,
                                                    );
                                                    let name_g = ui.painter().text(
                                                        egui::Pos2::new(rect.left() + 46.0, cy),
                                                        egui::Align2::LEFT_CENTER,
                                                        &pr.label,
                                                        egui::FontId::proportional(13.0),
                                                        p.foreground,
                                                    );
                                                    let desc_left = name_g.right() + 12.0;
                                                    let desc_right = rect.right() - 26.0;
                                                    if desc_right > desc_left + 20.0 {
                                                        let desc_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                                            egui::Pos2::new(desc_left, rect.top()),
                                                            egui::Pos2::new(desc_right, rect.bottom()),
                                                        ));
                                                        desc_clip.text(
                                                            egui::Pos2::new(desc_right, cy),
                                                            egui::Align2::RIGHT_CENTER,
                                                            desc,
                                                            egui::FontId::proportional(11.5),
                                                            p.foreground_tertiary,
                                                        );
                                                    }
                                                    paint_chevron_right(ui.painter(), egui::Pos2::new(rect.right() - 14.0, cy), p.foreground_tertiary);
                                                    if resp.clicked() {
                                                        vs.stt_loaded_provider.clear();
                                                        vs.stt_show_api_key = false;
                                                        vs.stt_test_status = None;
                                                        vs.stt_testing = false;
                                                        vs.stt_pending_close_on_ok = false;
                                                        vs.stt_editing_provider = Some(pr.id.clone());
                                                    }
                                                }
                                            });
                                    },
                                );
                            });
                    }
                });
            ctx.data_mut(|d| d.insert_temp(modal_rect_id, frame_resp.response.rect));
        });

    if close_from_backdrop && vs.stt_modal_open {
        vs.stt_modal_open = false;
        vs.stt_editing_provider = None;
        vs.stt_loaded_provider.clear();
        vs.stt_show_api_key = false;
        vs.stt_test_status = None;
        vs.stt_pending_close_on_ok = false;
    }
}

fn render_provider_settings_modal(
    ctx: &egui::Context,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
) {
    let Some(pid) = vs.stt_settings_provider.clone() else {
        return;
    };
    let Some(pr) = snap.settings.stt_providers.iter().find(|pr| pr.id == pid).cloned() else {
        vs.stt_settings_provider = None;
        return;
    };
    let mode_opts = provider_mode_options(&pid);
    let default_mode = if pid == "assemblyai" {
        "sync".to_string()
    } else {
        mode_opts
            .first()
            .map(|(k, _)| (*k).to_string())
            .unwrap_or_default()
    };
    let saved_mode = snap
        .settings
        .stt_provider_modes
        .get(&pid)
        .cloned()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| default_mode.clone());
    let saved_lang = snap.settings.active_stt_language(&pid);

    let any_popup_open = ctx.memory(|m| m.any_popup_open());
    let mut save_now = false;
    let mut toast_on_save = false;
    let mut close_now = false;
    if !any_popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        save_now = true;
        close_now = true;
    }

    let last_sent_id = Id::new(("stt_settings_last_sent", &pid));
    if vs.stt_settings_loaded_for != pid {
        vs.stt_settings_loaded_for = pid.clone();
        vs.stt_language_draft = saved_lang.clone();
        vs.stt_mode_draft = saved_mode.clone();
        ctx.data_mut(|d| d.insert_temp(last_sent_id, (saved_mode.clone(), saved_lang.clone())));
    }

    let screen = ctx.screen_rect();
    let settings_rect_id = Id::new("stt_provider_settings_modal_rect");
    let prev_settings_rect = ctx.data(|d| d.get_temp::<Rect>(settings_rect_id));
    egui::Area::new(Id::new("stt_settings_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, egui::Color32::from_black_alpha(145));
            let in_modal = ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| prev_settings_rect.is_some_and(|mr| mr.contains(pos)));
            if resp.clicked() && !any_popup_open && !in_modal {
                save_now = true;
                close_now = true;
            }
        });

    let modal_w = 440.0_f32.min(screen.width() - 48.0).max(320.0);
    let inner_w = modal_w - 40.0;

    egui::Area::new(Id::new("stt_provider_settings_modal"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let frame_resp = egui::Frame::NONE
                .fill(if p.is_dark { egui::Color32::from_rgb(0x1f, 0x1f, 0x20) } else { p.card })
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(CornerRadius::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(110),
                })
                .inner_margin(egui::Margin::symmetric(20, 18))
                .show(ui, |ui| {
                    ui.set_width(inner_w);

                    // Minimal Spokenly header: "{Provider} Settings" + circular close X (auto-saves on close)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} Settings", pr.label))
                                .size(15.5)
                                .strong()
                                .color(p.foreground),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (cr, cresp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                            let close_bg = if p.is_dark {
                                if cresp.hovered() {
                                    egui::Color32::from_rgb(0x3a, 0x3a, 0x3d)
                                } else {
                                    egui::Color32::from_rgb(0x2d, 0x2d, 0x30)
                                }
                            } else if cresp.hovered() {
                                p.sidebar_item_active
                            } else {
                                p.background_tertiary
                            };
                            ui.painter().circle_filled(cr.center(), 13.0, close_bg);
                            crate::ui::icons::paint(ui.painter(), cr.center(), 13.0, Icon::Close, p.foreground_secondary, 1.6);
                            if cresp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if cresp.clicked() {
                                save_now = true;
                                close_now = true;
                            }
                        });
                    });
                    ui.add_space(14.0);

                    // Exact minimal Spokenly grouped box: Mode + Language ONLY (no Fallback toggle, no footer buttons)
                    let box_inner_w = (inner_w - 28.0).max(200.0);
                    egui::Frame::NONE
                        .fill(p.background_tertiary)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(14, 4))
                        .show(ui, |ui| {
                            ui.set_width(box_inner_w);
                            if !mode_opts.is_empty() {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Mode").size(13.0).color(p.foreground));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let opts: Vec<(String, String)> = mode_opts
                                            .iter()
                                            .map(|(k, l)| ((*k).to_string(), (*l).to_string()))
                                            .collect();
                                        let cur_lbl = mode_opts
                                            .iter()
                                            .find(|(k, _)| *k == vs.stt_mode_draft)
                                            .map(|(_, l)| *l)
                                            .unwrap_or_else(|| mode_opts[0].1);
                                        let dd_id = format!("stt_mode_dd_{pid}");
                                        if let Some(v) = widgets::wispr_dropdown(
                                            ui,
                                            p,
                                            &dd_id,
                                            cur_lbl,
                                            195.0,
                                            &opts,
                                            &vs.stt_mode_draft,
                                        ) {
                                            vs.stt_mode_draft = v;
                                            save_now = true;
                                            toast_on_save = true;
                                        }
                                    });
                                });
                                ui.add_space(8.0);
                                let (dr, _) = ui.allocate_exact_size(egui::vec2(box_inner_w, 1.0), egui::Sense::hover());
                                ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                            }

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Language").size(13.0).color(p.foreground));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let preset_langs = provider_language_options(&pid);
                                    let mut lang_opts: Vec<(String, String)> = preset_langs
                                        .iter()
                                        .map(|(code, name)| ((*code).to_string(), (*name).to_string()))
                                        .collect();
                                    let cur_code = {
                                        let t = vs.stt_language_draft.trim();
                                        if t.is_empty() { "auto".to_string() } else { t.to_string() }
                                    };
                                    if !lang_opts.iter().any(|(c, _)| c.eq_ignore_ascii_case(&cur_code)) {
                                        let label = crate::languages::language_name(&cur_code);
                                        let display = if label.eq_ignore_ascii_case(&cur_code) {
                                            cur_code.clone()
                                        } else {
                                            format!("{label} ({cur_code})")
                                        };
                                        lang_opts.insert(1.min(lang_opts.len()), (cur_code.clone(), display));
                                    }
                                    let cur_lang_lbl = lang_opts
                                        .iter()
                                        .find(|(c, _)| c.eq_ignore_ascii_case(&cur_code))
                                        .map(|(_, l)| l.clone())
                                        .unwrap_or_else(|| "Auto-detect".to_string());
                                    let dd_id = format!("stt_lang_dd_{pid}");
                                    if let Some(v) = widgets::wispr_dropdown(
                                        ui,
                                        p,
                                        &dd_id,
                                        &cur_lang_lbl,
                                        195.0,
                                        &lang_opts,
                                        &cur_code,
                                    ) {
                                        vs.stt_language_draft = v;
                                        save_now = true;
                                        toast_on_save = true;
                                    }
                                });
                            });
                            ui.add_space(8.0);
                        });
                });
            ctx.data_mut(|d| d.insert_temp(settings_rect_id, frame_resp.response.rect));
        });

    if save_now {
        let draft_lang_norm = {
            let t = vs.stt_language_draft.trim();
            if t.is_empty() { "auto".to_string() } else { t.to_string() }
        };
        let (last_mode, last_lang) = ctx
            .data(|d| d.get_temp::<(String, String)>(last_sent_id))
            .unwrap_or_else(|| (saved_mode.clone(), saved_lang.clone()));
        let is_dirty = vs.stt_mode_draft.trim() != last_mode.trim()
            || draft_lang_norm != last_lang.trim();
        if is_dirty {
            ctx.data_mut(|d| {
                d.insert_temp(last_sent_id, (vs.stt_mode_draft.clone(), draft_lang_norm.clone()))
            });
            bridge::save_stt_provider_settings(
                pid,
                vs.stt_mode_draft.clone(),
                draft_lang_norm,
                snap.settings.stt_fallback_to_local,
                toast_on_save,
            );
        }
    }
    if close_now {
        vs.stt_settings_loaded_for.clear();
        vs.stt_settings_provider = None;
    }
}

fn render_provider_form(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    pr: &crate::settings::SttProvider,
    card_w: f32,
) {
    let s = &snap.settings;
    let (_glyph, desc, _tint, key_url, preset_models) = provider_meta(&pr.id);
    let is_custom = pr.allow_base_url_edit;
    let reusable_key = s.reusable_llm_key_for_stt(&pr.id);
    let link_col = if p.is_dark { ACCENT_DARK } else { theme::CHORD_600 };

    // < Back button
    let (back_r, back_resp) = ui.allocate_exact_size(egui::vec2(60.0, 26.0), egui::Sense::click());
    if back_resp.hovered() {
        ui.painter().rect_filled(back_r, CornerRadius::same(6), p.sidebar_item_active);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    paint_chevron_left(ui.painter(), egui::Pos2::new(back_r.left() + 10.0, back_r.center().y), p.foreground);
    ui.painter().text(
        egui::Pos2::new(back_r.left() + 20.0, back_r.center().y),
        egui::Align2::LEFT_CENTER,
        "Back",
        egui::FontId::proportional(12.5),
        p.foreground,
    );
    if back_resp.clicked() {
        vs.stt_editing_provider = None;
        vs.stt_loaded_provider.clear();
        vs.stt_show_api_key = false;
        vs.stt_test_status = None;
        vs.stt_testing = false;
        vs.stt_pending_close_on_ok = false;
        return;
    }
    ui.add_space(12.0);

    // Header: 34x34 real logo + subtitle
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        provider_badge(ui, &pr.id, p.is_dark, 34.0);
        ui.label(egui::RichText::new(desc).size(12.5).color(p.foreground_tertiary));
    });
    ui.add_space(14.0);

    // Grouped horizontal-row box (exact Spokenly .key-form)
    let inner_w = (card_w - 28.0).max(220.0);
    let field_w = (inner_w * 0.56).clamp(160.0, 260.0);
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| {
            ui.set_width(inner_w);

            // Row 1: API Key
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(egui::RichText::new("API Key").size(13.0).color(p.foreground));
                        let eye = if vs.stt_show_api_key { "Hide" } else { "Show" };
                        if ui
                            .add(egui::Label::new(egui::RichText::new(eye).size(11.0).color(p.foreground_tertiary)).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            vs.stt_show_api_key = !vs.stt_show_api_key;
                        }
                    });
                    if let Some(url) = key_url {
                        if ui
                            .add(egui::Label::new(egui::RichText::new("Get API key").size(11.0).color(link_col)).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                    if let Some(ref llm_key) = reusable_key {
                        if llm_key != &vs.stt_api_key_draft
                            && ui
                                .add(egui::Label::new(egui::RichText::new("Reuse from Style").size(11.0).color(link_col)).sense(egui::Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        {
                            vs.stt_api_key_draft = llm_key.clone();
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let hint = match pr.id.as_str() {
                        "groq" => "gsk_******",
                        "openrouter" => "sk-or-v1-******",
                        "custom" => "Optional for localhost",
                        _ => "sk-******",
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut vs.stt_api_key_draft)
                            .id(Id::new(("stt_api_key_input", &pr.id)))
                            .password(!vs.stt_show_api_key)
                            .desired_width((field_w - 20.0).max(120.0))
                            .margin(egui::vec2(10.0, 7.0))
                            .hint_text(hint),
                    );
                });
            });
            ui.add_space(10.0);

            if is_custom {
                let (dr, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Base URL").size(13.0).color(p.foreground));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut vs.stt_base_url_draft)
                                .id(Id::new(("stt_base_url_input", &pr.id)))
                                .desired_width((field_w - 20.0).max(120.0))
                                .margin(egui::vec2(10.0, 7.0))
                                .hint_text("http://localhost:8080/v1"),
                        );
                    });
                });
                ui.add_space(10.0);
            }

            // Row 2: Model
            let (dr, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Model").size(13.0).color(p.foreground));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !preset_models.is_empty() {
                        let mut opts: Vec<(String, String)> = preset_models
                            .iter()
                            .map(|m| ((*m).to_string(), (*m).to_string()))
                            .collect();
                        let cur_trimmed = vs.stt_model_draft.trim();
                        if !cur_trimmed.is_empty()
                            && !preset_models.contains(&cur_trimmed)
                        {
                            opts.insert(0, (cur_trimmed.to_string(), cur_trimmed.to_string()));
                        }
                        let cur_lbl = if !cur_trimmed.is_empty() {
                            cur_trimmed
                        } else {
                            "Presets"
                        };
                        let dd_id = format!("stt_model_presets_{}", pr.id);
                        if let Some(picked) = widgets::wispr_dropdown(
                            ui,
                            p,
                            &dd_id,
                            cur_lbl,
                            field_w,
                            &opts,
                            &vs.stt_model_draft,
                        ) {
                            vs.stt_model_draft = picked;
                        }
                    } else if pr.id == "xai" {
                        ui.label(
                            egui::RichText::new("Default (Grok STT)")
                                .size(12.5)
                                .color(p.foreground_tertiary),
                        );
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut vs.stt_model_draft)
                                .desired_width((field_w - 20.0).max(120.0))
                                .margin(egui::vec2(10.0, 7.0))
                                .hint_text("whisper-1"),
                        );
                    }
                });
            });
            ui.add_space(10.0);
        });

    // Modal footer: dedicated status line (never crushes buttons) + Save / Test & Save right
    if vs.stt_testing {
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Testing connection...").size(11.5).color(p.foreground_tertiary));
    } else if let Some((ok, ref msg)) = vs.stt_test_status {
        ui.add_space(10.0);
        let col = if ok { p.success } else { p.destructive };
        ui.add(egui::Label::new(egui::RichText::new(msg).size(11.5).color(col)).wrap());
    }
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.set_width(card_w);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let btn_lbl = if vs.stt_testing { "Testing..." } else { "Test & Save" };
            ui.add_enabled_ui(!vs.stt_testing, |ui| {
                if widgets::wispr_button(ui, p, btn_lbl, ButtonVariant::Primary, true).clicked() {
                    vs.stt_testing = true;
                    vs.stt_testing_provider = Some(pr.id.clone());
                    vs.stt_test_status = None;
                    vs.stt_pending_close_on_ok = true;
                    bridge::save_stt_config(
                        pr.id.clone(),
                        is_custom.then(|| vs.stt_base_url_draft.clone()),
                        vs.stt_api_key_draft.clone(),
                        vs.stt_model_draft.clone(),
                        None,
                        true,
                    );
                }
                if widgets::wispr_button(ui, p, "Save", ButtonVariant::Ghost, true).clicked() {
                    let eff_url = if is_custom {
                        vs.stt_base_url_draft.trim()
                    } else {
                        pr.base_url.trim()
                    };
                    let url_lower = eff_url.to_ascii_lowercase();
                    let is_local = url_lower.contains("://localhost")
                        || url_lower.contains("://127.0.0.1")
                        || url_lower.contains("://[::1]");
                    if is_custom {
                        if pr.id == "microsoft_foundry"
                            && (eff_url.is_empty() || url_lower.contains("your-resource"))
                        {
                            vs.stt_test_status = Some((false, "Enter your Azure Speech resource Base URL.".into()));
                            return;
                        }
                        if let Err(e) = crate::stt_client::normalize_transcriptions_url(eff_url) {
                            vs.stt_test_status = Some((false, e.to_string()));
                            return;
                        }
                    }
                    if !is_local && vs.stt_api_key_draft.trim().is_empty() {
                        vs.stt_test_status = Some((false, "API key is empty.".into()));
                        return;
                    }
                    bridge::save_stt_config(
                        pr.id.clone(),
                        is_custom.then(|| vs.stt_base_url_draft.clone()),
                        vs.stt_api_key_draft.clone(),
                        vs.stt_model_draft.clone(),
                        Some(SttMode::Cloud),
                        false,
                    );
                    vs.stt_modal_open = false;
                    vs.stt_editing_provider = None;
                    vs.stt_loaded_provider.clear();
                    vs.stt_show_api_key = false;
                    vs.stt_test_status = None;
                    vs.stt_pending_close_on_ok = false;
                }
            });
        });
    });
}
