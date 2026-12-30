//! Exact Wispr Flow **Style** UX (`hub.scss` Modules 326, 619 & 144):
//! - Clean serif header row with right-aligned `Enable` toggle switch
//! - Animated underline tabs (`Prompts` | `Provider`)
//! - `Prompts`: calm `--background-tertiary` container (`20px` padding) with `.sampleCard` rows
//!   and smooth hover-revealed Lucide icon actions (`Check`/`Use`, `Pencil`/`Edit`, `Trash`/`Delete`)
//! - `Provider`: clean hairline-separated rows (no nested box soup)

use super::{StyleTab, ViewState};
use crate::settings::{PostProcessApiFormat, ReasoningEffort};
use crate::shortcut;
use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Palette};
use crate::ui::widgets::{self, BadgeTone, ButtonVariant};
use eframe::egui::{self, CornerRadius, Id, Rect, Stroke, Ui};

pub fn render(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;

    // Header row: title left, Enable toggle right
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Style")
                .family(theme::serif_family())
                .size(30.0)
                .color(p.foreground),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut val = s.post_process_enabled;
            if widgets::toggle_switch(ui, p, "style_pp_enabled", &mut val).changed() {
                bridge::run_settings_action(move |app| shortcut::change_post_process_enabled_setting(app, val));
            }
            ui.label(
                egui::RichText::new(if s.post_process_enabled { "Enabled" } else { "Off" })
                    .size(12.5)
                    .color(p.foreground_tertiary),
            );
        });
    });
    ui.add_space(10.0);

    // Module 144 animated underline tabs
    let tabs = [
        (StyleTab::Prompts, "Prompts"),
        (StyleTab::Provider, "Provider"),
    ];
    if let Some(next) = widgets::underline_tabs(ui, p, "style_tabs", &tabs, vs.style_tab) {
        vs.style_tab = next;
    }
    ui.add_space(18.0);

    match vs.style_tab {
        StyleTab::Prompts => render_prompts(ui, p, snap, vs),
        StyleTab::Provider => render_provider(ui, p, snap, vs),
    }
}

fn render_prompts(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;
    let selected_id = s.post_process_selected_prompt_id.as_deref();
    let container_w = (ui.available_width() - 2.0).max(200.0);

    // Module 619 .card container (soft tertiary surface, 12px radius, 20px padding)
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(20, 20))
        .show(ui, |ui| {
            ui.set_width((container_w - 40.0).max(160.0));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Writing Styles").size(14.0).strong().color(p.foreground));
                    ui.label(
                        egui::RichText::new("Choose how Saystroke polishes grammar, tone, and formatting after dictation.")
                            .size(12.5)
                            .color(p.foreground_tertiary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::wispr_button(ui, p, "New Prompt", ButtonVariant::Primary, true).clicked() {
                        vs.pp_editing_prompt_id = None;
                        vs.pp_creating_prompt = true;
                        vs.pp_prompt_name.clear();
                        vs.pp_prompt_body.clear();
                    }
                });
            });
            ui.add_space(16.0);

            // Inline New Prompt composer opens right at the top so it is always visible immediately
            if vs.pp_creating_prompt && vs.pp_editing_prompt_id.is_none() {
                render_prompt_editor(ui, p, vs, container_w, false);
                ui.add_space(12.0);
            }

            // Module 619 .samplesList -> .sampleCard
            for prompt in &s.post_process_prompts {
                let is_sel = selected_id == Some(prompt.id.as_str());
                let is_editing_this = vs.pp_editing_prompt_id.as_deref() == Some(prompt.id.as_str());
                if is_editing_this {
                    render_prompt_editor(ui, p, vs, container_w, true);
                    ui.add_space(10.0);
                    continue;
                }
                let card_id = Id::new(("style_sample", &prompt.id));
                let last_rect = ui.data(|d| d.get_temp::<Rect>(card_id));
                let any_popup = ui.memory(|m| m.any_popup_open());
                let is_hovered = !any_popup && last_rect.is_some_and(|r| ui.rect_contains_pointer(r));
                let hover_t = ui.ctx().animate_bool_responsive(card_id.with("hov"), is_hovered);

                let resp = egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, if is_sel { theme::DAWN_600 } else { p.border }))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width((container_w - 74.0).max(140.0));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&prompt.name).size(13.5).strong().color(p.foreground_tertiary));
                            if is_sel {
                                widgets::badge(ui, p, "Active", BadgeTone::Brand);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if s.post_process_prompts.len() > 1
                                    && widgets::icon_action_btn(ui, p, ("sp_del", &prompt.id), Icon::Trash, "Delete", hover_t, Some(p.destructive))
                                {
                                    if vs.pp_editing_prompt_id.as_deref() == Some(prompt.id.as_str()) {
                                        vs.pp_editing_prompt_id = None;
                                        vs.pp_creating_prompt = false;
                                        vs.pp_prompt_name.clear();
                                        vs.pp_prompt_body.clear();
                                    }
                                    let id = prompt.id.clone();
                                    bridge::run_action_with_toast("Prompt deleted", move |app| {
                                        shortcut::delete_post_process_prompt(app, id)
                                    });
                                }
                                if widgets::icon_action_btn(ui, p, ("sp_edit", &prompt.id), Icon::Pencil, "Edit", hover_t, None) {
                                    vs.pp_editing_prompt_id = Some(prompt.id.clone());
                                    vs.pp_creating_prompt = false;
                                    vs.pp_prompt_name = prompt.name.clone();
                                    vs.pp_prompt_body = prompt.prompt.clone();
                                }
                                if !is_sel
                                    && widgets::icon_action_btn(
                                        ui,
                                        p,
                                        ("sp_use", &prompt.id),
                                        Icon::Check,
                                        "Set Active",
                                        if selected_id.is_none() { hover_t.max(0.45) } else { hover_t },
                                        Some(p.success),
                                    )
                                {
                                    let id = prompt.id.clone();
                                    bridge::run_settings_action(move |app| shortcut::set_post_process_selected_prompt(app, id));
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&prompt.prompt)
                                    .size(12.5)
                                    .color(p.foreground),
                            )
                            .wrap(),
                        );
                    });
                ui.data_mut(|d| d.insert_temp(card_id, resp.response.rect));
                ui.add_space(10.0);
            }
        });
}

fn render_prompt_editor(
    ui: &mut Ui,
    p: &Palette,
    vs: &mut ViewState,
    container_w: f32,
    editing: bool,
) {
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width((container_w - 74.0).max(140.0));
            ui.label(
                egui::RichText::new(if editing { "Edit Prompt" } else { "New Prompt" })
                    .size(13.5)
                    .strong()
                    .color(p.foreground),
            );
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut vs.pp_prompt_name)
                    .desired_width(280.0)
                    .hint_text("Style name"),
            );
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::multiline(&mut vs.pp_prompt_body)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Clean up the transcription below: ${output}"),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = if editing { "Save Changes" } else { "Create Prompt" };
                if widgets::wispr_button(ui, p, label, ButtonVariant::Primary, true).clicked() {
                    let name = vs.pp_prompt_name.trim().to_string();
                    let body = vs.pp_prompt_body.trim().to_string();
                    if name.is_empty() || body.is_empty() {
                        bridge::push_event(bridge::BackendEvent::ActionFeedback {
                            ok: false,
                            message: "Please enter both a style name and prompt text".into(),
                        });
                        return;
                    }
                    if let Some(id) = vs.pp_editing_prompt_id.take() {
                        bridge::run_action_with_toast("Prompt updated", move |app| {
                            shortcut::update_post_process_prompt(app, id, name, body)
                        });
                    } else {
                        bridge::run_action_with_toast("Prompt created", move |app| {
                            shortcut::add_post_process_prompt(app, name, body).map(|_| ())
                        });
                    }
                    vs.pp_creating_prompt = false;
                    vs.pp_prompt_name.clear();
                    vs.pp_prompt_body.clear();
                }
                if widgets::wispr_button(ui, p, "Cancel", ButtonVariant::Ghost, true).clicked() {
                    vs.pp_editing_prompt_id = None;
                    vs.pp_creating_prompt = false;
                    vs.pp_prompt_name.clear();
                    vs.pp_prompt_body.clear();
                }
            });
        });
}

const ACCENT_DARK: egui::Color32 = egui::Color32::from_rgb(0x4a, 0x9e, 0xff);

fn pp_provider_meta(id: &str) -> (&'static str, Option<&'static str>, &'static [&'static str]) {
    match id {
        "openai" => (
            "GPT models for fast cleanup & formatting.",
            Some("https://platform.openai.com/api-keys"),
            &["gpt-4o-mini", "gpt-4.1-mini", "gpt-4o"],
        ),
        "gemini" => (
            "Gemini Flash & Pro via OpenAI endpoint.",
            Some("https://aistudio.google.com/apikey"),
            &[
                "gemini-2.5-flash",
                "gemini-2.5-flash-lite",
                "gemini-2.5-pro",
                "gemini-2.0-flash",
                "gemini-2.0-flash-lite",
                "gemini-flash-latest",
                "gemini-flash-lite-latest",
                "gemini-pro-latest",
            ],
        ),
        "anthropic" => (
            "Claude models via Messages API.",
            Some("https://console.anthropic.com/settings/keys"),
            &["claude-3-5-haiku-latest", "claude-sonnet-4-0"],
        ),
        "mistral" => (
            "Mistral Small & Medium models.",
            Some("https://console.mistral.ai/api-keys"),
            &["mistral-small-latest", "mistral-medium-latest"],
        ),
        "groq" => (
            "Ultra-fast Llama & Qwen inference.",
            Some("https://console.groq.com/keys"),
            &["llama-3.3-70b-versatile", "llama-3.1-8b-instant"],
        ),
        "openrouter" => (
            "Hundreds of LLMs with one key.",
            Some("https://openrouter.ai/settings/keys"),
            &["openai/gpt-4o-mini", "google/gemini-2.5-flash"],
        ),
        "deepseek" => (
            "DeepSeek Chat & V3 models.",
            Some("https://platform.deepseek.com/api_keys"),
            &["deepseek-chat"],
        ),
        "xai" => (
            "Grok models via xAI API.",
            Some("https://console.x.ai"),
            &["grok-3-mini", "grok-3"],
        ),
        "fireworks" => (
            "Fast open-weight LLM inference.",
            Some("https://fireworks.ai/settings/users/api-keys"),
            &["accounts/fireworks/models/llama-v3p3-70b-instruct"],
        ),
        "cerebras" => (
            "Low-latency wafer-scale inference.",
            Some("https://cloud.cerebras.ai"),
            &["llama-3.3-70b", "llama3.1-8b"],
        ),
        "zai" => (
            "GLM models from Z.AI.",
            Some("https://z.ai"),
            &["glm-4.5-air", "glm-4.5"],
        ),
        "bedrock_mantle" => (
            "AWS Bedrock Mantle OpenAI endpoint.",
            Some("https://console.aws.amazon.com/bedrock"),
            &[],
        ),
        "apple_intelligence" => (
            "On-device Apple Intelligence.",
            None,
            &["Apple Intelligence"],
        ),
        _ => (
            "Your own OpenAI- or Anthropic-compatible server.",
            None,
            &[],
        ),
    }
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

fn render_provider(ui: &mut Ui, p: &Palette, snap: &AppSnapshot, vs: &mut ViewState) {
    let s = &snap.settings;
    let table_w = (ui.available_width() - 2.0).max(320.0);

    ui.label(
        egui::RichText::new("Pick the AI model that polishes your dictations.")
            .size(13.0)
            .color(p.foreground_tertiary),
    );
    ui.add_space(16.0);

    let configured: Vec<&crate::settings::PostProcessProvider> = s
        .post_process_providers
        .iter()
        .filter(|pr| {
            let has_key = s
                .post_process_api_keys
                .get(&pr.id)
                .is_some_and(|k| !k.trim().is_empty());
            let saved_custom = pr.id == "custom"
                && (s.post_process_provider_states.contains_key("custom")
                    || (s.post_process_enabled && s.post_process_provider_id == "custom"));
            let is_apple = pr.id == crate::settings::APPLE_INTELLIGENCE_PROVIDER_ID;
            has_key || saved_custom || is_apple
        })
        .collect();

    // Single Spokenly-style bordered table (Header + Rows + Footer inside ONE box)
    let status_x_off = (table_w * 0.64).max(240.0);
    let accent = if p.is_dark { egui::Color32::from_rgb(0x28, 0x8f, 0xff) } else { theme::CHORD_600 };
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

            let (d0, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(d0, CornerRadius::ZERO, p.border);

            if configured.is_empty() {
                let empty_pad = if table_w >= 1100.0 { 64.0 } else { 44.0 };
                ui.add_space(empty_pad);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("No API keys for style")
                            .size(14.5)
                            .strong()
                            .color(p.foreground),
                    );
                    ui.add_space(16.0);
                    if widgets::wispr_button(ui, p, "+  Add Provider", ButtonVariant::Primary, true).clicked() {
                        vs.pp_loaded_provider.clear();
                        vs.pp_show_api_key = false;
                        vs.pp_editing_provider = None;
                        vs.pp_test_status = None;
                        vs.pp_testing = false;
                        vs.pp_pending_close_on_ok = false;
                        vs.pp_fetched_models.clear();
                        vs.pp_models_error = None;
                        vs.pp_modal_open = true;
                    }
                });
                ui.add_space(empty_pad);
            } else {
                for (idx, pr) in configured.iter().enumerate() {
                    if idx > 0 {
                        let (dr, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
                        ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                    }
                    let is_active = s.post_process_provider_id == pr.id;
                    let model = s
                        .post_process_models
                        .get(&pr.id)
                        .cloned()
                        .filter(|m| !m.trim().is_empty())
                        .unwrap_or_else(|| "Model not set".to_string());
                    let is_row_testing = vs.pp_testing_provider.as_deref() == Some(pr.id.as_str());
                    let state_str = s
                        .post_process_provider_states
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

                    let mid_y = row_r.center().y;
                    let radio_c = egui::Pos2::new(row_r.left() + 26.0, mid_y);
                    if is_active {
                        ui.painter().circle_stroke(radio_c, 6.5, Stroke::new(1.5, accent));
                        ui.painter().circle_filled(radio_c, 3.0, accent);
                    } else {
                        ui.painter().circle_stroke(radio_c, 6.5, Stroke::new(1.4, p.border_strong));
                    }

                    crate::ui::provider_icons::paint_logo(
                        ui,
                        egui::Pos2::new(row_r.left() + 64.0, mid_y),
                        40.0,
                        &pr.id,
                        p.is_dark,
                        9,
                    );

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
                    text_clip.text(
                        egui::Pos2::new(text_x, name_y),
                        egui::Align2::LEFT_CENTER,
                        &pr.label,
                        egui::FontId::proportional(14.5),
                        col_name,
                    );
                    text_clip.text(
                        egui::Pos2::new(text_x, model_y),
                        egui::Align2::LEFT_CENTER,
                        &model,
                        egui::FontId::monospace(12.0),
                        col_mono,
                    );

                    let mut action_clicked = false;
                    let mut child_hovered = false;
                    if is_active {
                        let act_y = mid_y + 22.0;
                        let mut act_x = text_x;
                        if state_str != "tested" || is_row_testing {
                            let test_lbl = if is_row_testing { "Testing…" } else { "Test it" };
                            let test_w = if is_row_testing { 58.0 } else { 44.0 };
                            let test_r = Rect::from_min_size(egui::Pos2::new(act_x, act_y - 9.0), egui::vec2(test_w, 18.0));
                            let test_resp = ui.interact(test_r, Id::new(("pp_inline_test", &pr.id)), egui::Sense::click());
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
                                vs.pp_testing_provider = Some(pr.id.clone());
                                bridge::test_existing_post_process_provider(pr.id.clone());
                            }
                            act_x += test_w + 14.0;
                        }

                        let set_r = Rect::from_min_size(egui::Pos2::new(act_x, act_y - 9.0), egui::vec2(68.0, 18.0));
                        let set_resp = ui.interact(set_r, Id::new(("pp_inline_edit", &pr.id)), egui::Sense::click());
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
                            vs.pp_loaded_provider.clear();
                            vs.pp_show_api_key = false;
                            vs.pp_test_status = None;
                            vs.pp_fetched_models.clear();
                            vs.pp_models_error = None;
                            vs.pp_editing_provider = Some(pr.id.clone());
                            vs.pp_modal_open = true;
                        }
                    }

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

                    let mut use_btn_hovered = false;
                    let mut use_btn_clicked = false;
                    if !is_active && is_hov {
                        let use_r = Rect::from_center_size(
                            egui::Pos2::new(row_r.right() - 62.0, st_y),
                            egui::vec2(40.0, 24.0),
                        );
                        let use_resp = ui.interact(use_r, Id::new(("pp_row_use", &pr.id)), egui::Sense::click());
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

                    let menu_r = Rect::from_center_size(
                        egui::Pos2::new(row_r.right() - 28.0, st_y),
                        egui::vec2(28.0, 28.0),
                    );
                    let menu_id = Id::new(("pp_row_menu", &pr.id));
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
                                bridge::activate_post_process_provider(pr.id.clone(), pr.label.clone());
                            }
                            if ui.button("Edit Key / Model").clicked() {
                                vs.pp_loaded_provider.clear();
                                vs.pp_show_api_key = false;
                                vs.pp_test_status = None;
                                vs.pp_fetched_models.clear();
                                vs.pp_models_error = None;
                                vs.pp_editing_provider = Some(pr.id.clone());
                                vs.pp_modal_open = true;
                            }
                            if ui.button("Test Connection").clicked() {
                                vs.pp_testing_provider = Some(pr.id.clone());
                                bridge::test_existing_post_process_provider(pr.id.clone());
                            }
                            ui.separator();
                            if ui
                                .button(egui::RichText::new("Delete").color(p.destructive))
                                .clicked()
                            {
                                bridge::remove_post_process_provider(pr.id.clone());
                            }
                        },
                    );

                    let pointer_on_child = child_hovered || use_btn_hovered || ui.rect_contains_pointer(menu_r);
                    if !any_popup && row_resp.hovered() && !action_clicked && !pointer_on_child && !is_active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if use_btn_clicked
                        || (!any_popup && row_resp.clicked() && !action_clicked && !pointer_on_child && !is_active)
                    {
                        bridge::activate_post_process_provider(pr.id.clone(), pr.label.clone());
                    }
                }
            }

            if !configured.is_empty() {
                let (df, _) = ui.allocate_exact_size(egui::vec2(table_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(df, CornerRadius::ZERO, p.border);
                let (ftr_r, _) = ui.allocate_exact_size(egui::vec2(table_w, 46.0), egui::Sense::hover());
                let add_r = Rect::from_min_size(
                    egui::Pos2::new(ftr_r.left() + 20.0, ftr_r.center().y - 12.0),
                    egui::vec2(124.0, 24.0),
                );
                let add_resp = ui.interact(add_r, Id::new("pp_add_provider_btn"), egui::Sense::click());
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
                    vs.pp_loaded_provider.clear();
                    vs.pp_show_api_key = false;
                    vs.pp_editing_provider = None;
                    vs.pp_test_status = None;
                    vs.pp_testing = false;
                    vs.pp_pending_close_on_ok = false;
                    vs.pp_fetched_models.clear();
                    vs.pp_models_error = None;
                    vs.pp_modal_open = true;
                }

                if !s.post_process_enabled {
                    ui.painter().text(
                        egui::Pos2::new(ftr_r.right() - 16.0, ftr_r.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "Style toggle is off",
                        egui::FontId::proportional(11.5),
                        col_muted,
                    );
                }
            }
        });

    if vs.pp_modal_open {
        render_pp_provider_modal(ui.ctx(), p, snap, vs);
    }
}

fn close_pp_modal(vs: &mut ViewState) {
    vs.pp_modal_open = false;
    vs.pp_editing_provider = None;
    vs.pp_loaded_provider.clear();
    vs.pp_show_api_key = false;
    vs.pp_test_status = None;
    vs.pp_pending_close_on_ok = false;
    vs.pp_model_picker_open = false;
    vs.pp_model_search.clear();
    vs.pp_fetching_models = false;
}

fn is_local_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.contains("://localhost")
        || lower.contains("://127.0.0.1")
        || lower.contains("://[::1]")
}

fn trigger_pp_model_fetch(
    vs: &mut ViewState,
    pr: &crate::settings::PostProcessProvider,
    silent: bool,
) {
    let is_custom = pr.allow_base_url_edit;
    let is_apple = pr.id == crate::settings::APPLE_INTELLIGENCE_PROVIDER_ID;
    if is_apple {
        return;
    }
    let eff_url = if is_custom {
        vs.pp_base_url_draft.as_str()
    } else {
        pr.base_url.as_str()
    };
    let can_fetch = is_local_url(eff_url) || !vs.pp_api_key_draft.trim().is_empty();
    if !can_fetch && silent {
        return;
    }
    vs.pp_fetching_models = true;
    vs.pp_models_loaded_for = pr.id.clone();
    if !silent {
        vs.pp_models_error = None;
    }
    bridge::fetch_post_process_models_draft(
        pr.id.clone(),
        is_custom.then(|| vs.pp_base_url_draft.clone()),
        is_custom.then_some(vs.pp_api_format_draft),
        vs.pp_api_key_draft.clone(),
        silent,
    );
}

fn render_pp_provider_modal(
    ctx: &egui::Context,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
) {
    let screen = ctx.screen_rect();
    let any_popup_open = ctx.memory(|m| m.any_popup_open());
    if !any_popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if vs.pp_model_picker_open {
            vs.pp_model_picker_open = false;
            vs.pp_model_search.clear();
            ctx.data_mut(|d| d.remove::<bool>(Id::new("pp_model_search_autofocused")));
        } else {
            close_pp_modal(vs);
        }
        return;
    }

    let modal_rect_id = Id::new("pp_provider_modal_rect");
    let picker_rect_id = Id::new("pp_model_picker_rect");
    let prev_modal_rect = ctx.data(|d| d.get_temp::<Rect>(modal_rect_id));
    let prev_picker_rect = ctx.data(|d| d.get_temp::<Rect>(picker_rect_id));
    let mut close_from_backdrop = false;
    egui::Area::new(Id::new("pp_modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, egui::Color32::from_black_alpha(145));
            let pos = ctx.input(|i| i.pointer.interact_pos());
            let in_modal = pos.is_some_and(|pt| prev_modal_rect.is_some_and(|mr| mr.contains(pt)));
            let in_picker = vs.pp_model_picker_open
                && pos.is_some_and(|pt| prev_picker_rect.is_some_and(|pr| pr.contains(pt)));
            if resp.clicked() && !any_popup_open && !in_modal && !in_picker {
                if vs.pp_model_picker_open {
                    vs.pp_model_picker_open = false;
                    vs.pp_model_search.clear();
                    ctx.data_mut(|d| d.remove::<bool>(Id::new("pp_model_search_autofocused")));
                } else {
                    close_from_backdrop = true;
                }
            }
        });

    let modal_w = 480.0_f32.min(screen.width() - 48.0).max(320.0);
    egui::Area::new(Id::new("pp_provider_modal"))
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
                    let inner_w = modal_w - 40.0;
                    ui.set_width(inner_w);

                    let title = if let Some(ref eid) = vs.pp_editing_provider {
                        snap.settings
                            .post_process_providers
                            .iter()
                            .find(|pr| &pr.id == eid)
                            .map(|pr| pr.label.as_str())
                            .unwrap_or("Configure Provider")
                    } else {
                        "Add AI Provider"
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
                                close_pp_modal(vs);
                            }
                        });
                    });
                    ui.add_space(14.0);

                    if let Some(editing_id) = vs.pp_editing_provider.clone() {
                        let Some(pr) = snap.settings.post_process_providers.iter().find(|pr| pr.id == editing_id).cloned() else {
                            vs.pp_editing_provider = None;
                            return;
                        };
                        if vs.pp_loaded_provider != editing_id {
                            let (_, _, presets) = pp_provider_meta(&editing_id);
                            vs.pp_loaded_provider = editing_id.clone();
                            vs.pp_test_status = None;
                            vs.pp_testing = false;
                            vs.pp_show_api_key = false;
                            vs.pp_pending_close_on_ok = false;
                            vs.pp_fetched_models.clear();
                            vs.pp_fetching_models = false;
                            vs.pp_models_loaded_for = editing_id.clone();
                            vs.pp_model_search.clear();
                            vs.pp_models_error = None;
                            vs.pp_base_url_draft = pr.base_url.clone();
                            vs.pp_api_format_draft = pr.api_format;
                            vs.pp_reasoning_effort_draft =
                                snap.settings.post_process_reasoning_effort(&editing_id);
                            vs.pp_api_key_draft = snap
                                .settings
                                .post_process_api_keys
                                .get(&editing_id)
                                .cloned()
                                .unwrap_or_default();
                            vs.pp_model_draft = snap
                                .settings
                                .post_process_models
                                .get(&editing_id)
                                .cloned()
                                .filter(|m| !m.trim().is_empty())
                                .or_else(|| presets.first().map(|m| (*m).to_string()))
                                .unwrap_or_default();
                            trigger_pp_model_fetch(vs, &pr, true);
                        }
                        render_pp_provider_form(ui, p, snap, vs, &pr, inner_w);
                    } else {
                        let presets = &snap.settings.post_process_providers;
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
                                            .id_salt("pp_provider_catalog_scroll")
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
                                                    let (desc, _, _) = pp_provider_meta(&pr.id);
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
                                                        vs.pp_loaded_provider.clear();
                                                        vs.pp_show_api_key = false;
                                                        vs.pp_test_status = None;
                                                        vs.pp_testing = false;
                                                        vs.pp_pending_close_on_ok = false;
                                                        vs.pp_fetched_models.clear();
                                                        vs.pp_fetching_models = false;
                                                        vs.pp_models_loaded_for.clear();
                                                        vs.pp_model_search.clear();
                                                        vs.pp_model_picker_open = false;
                                                        vs.pp_models_error = None;
                                                        vs.pp_editing_provider = Some(pr.id.clone());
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

    if close_from_backdrop && vs.pp_modal_open {
        close_pp_modal(vs);
    }
}

fn render_pp_provider_form(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    pr: &crate::settings::PostProcessProvider,
    card_w: f32,
) {
    let s = &snap.settings;
    let (desc, key_url, preset_models) = pp_provider_meta(&pr.id);
    let is_custom = pr.allow_base_url_edit;
    let is_apple = pr.id == crate::settings::APPLE_INTELLIGENCE_PROVIDER_ID;
    let reusable_key = s.reusable_stt_key_for_llm(&pr.id);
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
        vs.pp_editing_provider = None;
        vs.pp_loaded_provider.clear();
        vs.pp_show_api_key = false;
        vs.pp_test_status = None;
        vs.pp_testing = false;
        vs.pp_pending_close_on_ok = false;
        vs.pp_fetched_models.clear();
        vs.pp_fetching_models = false;
        vs.pp_models_loaded_for.clear();
        vs.pp_model_search.clear();
        vs.pp_model_picker_open = false;
        vs.pp_models_error = None;
        return;
    }
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
        crate::ui::provider_icons::paint_logo(ui, rect.center(), 34.0, &pr.id, p.is_dark, 8);
        ui.label(egui::RichText::new(desc).size(12.5).color(p.foreground_tertiary));
    });
    ui.add_space(14.0);

    let inner_w = (card_w - 28.0).max(220.0);
    let field_w = (inner_w * 0.56).clamp(160.0, 260.0);
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| {
            ui.set_width(inner_w);

            if !is_apple {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(egui::RichText::new("API Key").size(13.0).color(p.foreground));
                            let eye = if vs.pp_show_api_key { "Hide" } else { "Show" };
                            if ui
                                .add(egui::Label::new(egui::RichText::new(eye).size(11.0).color(p.foreground_tertiary)).sense(egui::Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                vs.pp_show_api_key = !vs.pp_show_api_key;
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
                        if let Some(ref stt_key) = reusable_key {
                            if stt_key != &vs.pp_api_key_draft
                                && ui
                                    .add(egui::Label::new(egui::RichText::new("Reuse from Models").size(11.0).color(link_col)).sense(egui::Sense::click()))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                vs.pp_api_key_draft = stt_key.clone();
                                vs.pp_fetched_models.clear();
                                vs.pp_models_loaded_for.clear();
                                trigger_pp_model_fetch(vs, pr, true);
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let hint = match pr.id.as_str() {
                            "groq" => "gsk_******",
                            "openrouter" => "sk-or-v1-******",
                            "anthropic" => "sk-ant-******",
                            "custom" => "Optional for localhost",
                            _ => "sk-******",
                        };
                        if ui.add(
                            egui::TextEdit::singleline(&mut vs.pp_api_key_draft)
                                .id(Id::new(("pp_api_key_input", &pr.id)))
                                .password(!vs.pp_show_api_key)
                                .desired_width((field_w - 20.0).max(120.0))
                                .margin(egui::vec2(10.0, 7.0))
                                .hint_text(hint),
                        )
                        .changed()
                        {
                            vs.pp_fetched_models.clear();
                            vs.pp_models_error = None;
                        }
                    });
                });
                ui.add_space(10.0);
            }

            if is_custom {
                let (dr, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Base URL").size(13.0).color(p.foreground));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(
                            egui::TextEdit::singleline(&mut vs.pp_base_url_draft)
                                .id(Id::new(("pp_base_url_input", &pr.id)))
                                .desired_width((field_w - 20.0).max(120.0))
                                .margin(egui::vec2(10.0, 7.0))
                                .hint_text("http://localhost:11434/v1"),
                        )
                        .changed()
                        {
                            vs.pp_fetched_models.clear();
                            vs.pp_models_error = None;
                        }
                    });
                });
                ui.add_space(10.0);

                let (dr2, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(dr2, CornerRadius::ZERO, p.border);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("API Format").size(13.0).color(p.foreground));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let opts = vec![
                            (PostProcessApiFormat::OpenAi, "OpenAI".to_string()),
                            (PostProcessApiFormat::Anthropic, "Anthropic".to_string()),
                        ];
                        let cur_lbl = match vs.pp_api_format_draft {
                            PostProcessApiFormat::OpenAi => "OpenAI",
                            PostProcessApiFormat::Anthropic => "Anthropic",
                        };
                        if let Some(val) = widgets::wispr_dropdown(
                            ui,
                            p,
                            "pp_modal_fmt",
                            cur_lbl,
                            field_w,
                            &opts,
                            &vs.pp_api_format_draft,
                        ) {
                            if vs.pp_api_format_draft != val {
                                vs.pp_api_format_draft = val;
                                vs.pp_fetched_models.clear();
                                vs.pp_models_error = None;
                            }
                        }
                    });
                });
                ui.add_space(10.0);
            }

            if !is_apple {
                let (dr, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(dr, CornerRadius::ZERO, p.border);
            }
            let mut model_anchor_rect: Option<Rect> = None;
            let mut browse_btn_rect: Option<Rect> = None;
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Model").size(13.0).color(p.foreground));
                    if !is_apple {
                        let browse_lbl = if vs.pp_fetching_models {
                            "Loading..."
                        } else if !vs.pp_fetched_models.is_empty() {
                            "Browse models"
                        } else {
                            "Browse"
                        };
                        let resp = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(browse_lbl)
                                        .size(11.0)
                                        .color(if vs.pp_fetching_models {
                                            p.foreground_tertiary
                                        } else {
                                            link_col
                                        }),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        browse_btn_rect = Some(resp.rect);
                        if resp.clicked() {
                            let opening = !vs.pp_model_picker_open;
                            vs.pp_model_picker_open = opening;
                            if opening {
                                vs.pp_model_search.clear();
                                if vs.pp_fetched_models.is_empty() && !vs.pp_fetching_models {
                                    trigger_pp_model_fetch(vs, pr, false);
                                }
                            }
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let hint = preset_models.first().copied().unwrap_or("model id");
                    let edit_resp = ui.add(
                        egui::TextEdit::singleline(&mut vs.pp_model_draft)
                            .id(Id::new(("pp_model_input", &pr.id)))
                            .desired_width((field_w - 20.0).max(120.0))
                            .margin(egui::vec2(10.0, 7.0))
                            .hint_text(hint),
                    );
                    model_anchor_rect = Some(edit_resp.rect);
                });
            });
            ui.add_space(10.0);

            let effective_fmt = if is_custom {
                vs.pp_api_format_draft
            } else {
                pr.api_format
            };
            if !is_apple && pr.id != "anthropic" && effective_fmt != PostProcessApiFormat::Anthropic {
                let (dr_re, _) = ui.allocate_exact_size(egui::vec2(inner_w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(dr_re, CornerRadius::ZERO, p.border);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Reasoning Effort").size(13.0).color(p.foreground));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let opts: Vec<(ReasoningEffort, String)> = ReasoningEffort::ALL
                            .iter()
                            .map(|&e| (e, e.label().to_string()))
                            .collect();
                        let dd_id = format!("pp_reasoning_effort_{}", pr.id);
                        if let Some(val) = widgets::wispr_dropdown(
                            ui,
                            p,
                            &dd_id,
                            vs.pp_reasoning_effort_draft.label(),
                            field_w,
                            &opts,
                            &vs.pp_reasoning_effort_draft,
                        ) {
                            vs.pp_reasoning_effort_draft = val;
                        }
                    });
                });
                ui.add_space(10.0);
            }

            if vs.pp_model_picker_open && !is_apple {
                if let Some(anchor) = model_anchor_rect {
                    render_pp_model_picker_popover(
                        ui.ctx(),
                        p,
                        vs,
                        pr,
                        preset_models,
                        anchor,
                        browse_btn_rect,
                    );
                }
            }
        });

    if let Some(ref err) = vs.pp_models_error {
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(err).size(11.5).color(p.destructive)).wrap());
    }
    if vs.pp_testing {
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Testing connection...").size(11.5).color(p.foreground_tertiary));
    } else if let Some((ok, ref msg)) = vs.pp_test_status {
        ui.add_space(10.0);
        let col = if ok { p.success } else { p.destructive };
        ui.add(egui::Label::new(egui::RichText::new(msg).size(11.5).color(col)).wrap());
    }
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.set_width(card_w);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let btn_lbl = if vs.pp_testing { "Testing..." } else { "Test & Save" };
            ui.add_enabled_ui(!vs.pp_testing, |ui| {
                if widgets::wispr_button(ui, p, btn_lbl, ButtonVariant::Primary, true).clicked() {
                    vs.pp_testing = true;
                    vs.pp_testing_provider = Some(pr.id.clone());
                    vs.pp_test_status = None;
                    vs.pp_pending_close_on_ok = true;
                    bridge::save_post_process_config(
                        pr.id.clone(),
                        is_custom.then(|| vs.pp_base_url_draft.clone()),
                        is_custom.then_some(vs.pp_api_format_draft),
                        vs.pp_api_key_draft.clone(),
                        vs.pp_model_draft.clone(),
                        vs.pp_reasoning_effort_draft,
                        true,
                        true,
                    );
                }
                if widgets::wispr_button(ui, p, "Save", ButtonVariant::Ghost, true).clicked() {
                    let eff_url = if is_custom {
                        vs.pp_base_url_draft.trim()
                    } else {
                        pr.base_url.trim()
                    };
                    if is_custom && !(eff_url.starts_with("http://") || eff_url.starts_with("https://")) {
                        vs.pp_test_status = Some((false, "Base URL must start with http:// or https://".into()));
                        return;
                    }
                    if !is_apple && !is_local_url(eff_url) && vs.pp_api_key_draft.trim().is_empty() {
                        vs.pp_test_status = Some((false, "API key is empty.".into()));
                        return;
                    }
                    bridge::save_post_process_config(
                        pr.id.clone(),
                        is_custom.then(|| vs.pp_base_url_draft.clone()),
                        is_custom.then_some(vs.pp_api_format_draft),
                        vs.pp_api_key_draft.clone(),
                        vs.pp_model_draft.clone(),
                        vs.pp_reasoning_effort_draft,
                        true,
                        false,
                    );
                    close_pp_modal(vs);
                }
            });
        });
    });
}

fn render_pp_model_picker_popover(
    ctx: &egui::Context,
    p: &Palette,
    vs: &mut ViewState,
    pr: &crate::settings::PostProcessProvider,
    preset_models: &[&str],
    anchor: Rect,
    browse_btn_rect: Option<Rect>,
) {
    let screen = ctx.screen_rect();
    let pop_w = 340.0_f32.min(screen.width() - 24.0).max(240.0);
    let pop_max_h = 330.0_f32.min(screen.height() - 24.0).max(180.0);
    let left = (anchor.right() - pop_w).clamp(screen.left() + 12.0, (screen.right() - pop_w - 12.0).max(12.0));
    let top = if anchor.bottom() + 6.0 + pop_max_h <= screen.bottom() - 12.0 {
        anchor.bottom() + 6.0
    } else {
        (anchor.top() - 6.0 - pop_max_h).max(screen.top() + 12.0)
    };

    let using_live = !vs.pp_fetched_models.is_empty();
    let source_models: Vec<String> = if using_live {
        vs.pp_fetched_models.clone()
    } else {
        preset_models.iter().map(|s| (*s).to_string()).collect()
    };
    let needle = vs.pp_model_search.trim().to_ascii_lowercase();
    let filtered: Vec<String> = source_models
        .iter()
        .filter(|m| needle.is_empty() || m.to_ascii_lowercase().contains(&needle))
        .cloned()
        .collect();

    let picker_rect_id = Id::new("pp_model_picker_rect");
    let area_resp = egui::Area::new(Id::new(("pp_model_picker_popover", &pr.id)))
        .order(egui::Order::Tooltip)
        .fixed_pos(egui::Pos2::new(left, top))
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(CornerRadius::same(10))
                .shadow(p.popover_shadow())
                .inner_margin(egui::Margin::symmetric(10, 10))
                .show(ui, |ui| {
                    let inner_w = pop_w - 20.0;
                    ui.set_width(inner_w);

                    // Top bar: Search input + Refresh button (matching Spokenly)
                    ui.horizontal(|ui| {
                        let search_w = (inner_w - 36.0).max(120.0);
                        let search_id = Id::new(("pp_model_search_input", &pr.id));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut vs.pp_model_search)
                                .id(search_id)
                                .desired_width(search_w)
                                .margin(egui::vec2(8.0, 6.0))
                                .hint_text("Search models..."),
                        );
                        let focused_key = Id::new("pp_model_search_autofocused");
                        let did_focus: bool = ui.data(|d| d.get_temp(focused_key)).unwrap_or(false);
                        if !did_focus {
                            resp.request_focus();
                            ui.data_mut(|d| d.insert_temp(focused_key, true));
                        }

                        let (rr, rresp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                        let rbg = if rresp.hovered() {
                            p.muted_hover
                        } else {
                            p.background_tertiary
                        };
                        ui.painter().rect(
                            rr,
                            CornerRadius::same(6),
                            rbg,
                            Stroke::new(1.0, p.border),
                            egui::StrokeKind::Inside,
                        );
                        crate::ui::icons::paint(
                            ui.painter(),
                            rr.center(),
                            14.0,
                            Icon::RefreshCw,
                            if vs.pp_fetching_models {
                                p.foreground_tertiary
                            } else {
                                p.foreground
                            },
                            1.55,
                        );
                        if rresp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if rresp.on_hover_text("Refresh live models").clicked() && !vs.pp_fetching_models {
                            trigger_pp_model_fetch(vs, pr, false);
                        }
                    });
                    ui.add_space(6.0);

                    let meta = if vs.pp_fetching_models {
                        "Loading all models...".to_string()
                    } else if using_live {
                        if needle.is_empty() {
                            format!("{} models from provider", source_models.len())
                        } else {
                            format!("Showing {} of {} models", filtered.len(), source_models.len())
                        }
                    } else if source_models.is_empty() {
                        "Click Refresh to fetch models from your server".to_string()
                    } else {
                        "Presets — add API key & Refresh to load all".to_string()
                    };
                    ui.label(egui::RichText::new(meta).size(10.5).color(p.foreground_tertiary));
                    ui.add_space(4.0);

                    let row_h = 28.0;
                    let desired_rows_h = (filtered.len().max(1) as f32 * row_h).max(row_h + 4.0);
                    let max_list_h = (pop_max_h - 86.0).max(168.0);
                    let list_h = desired_rows_h.min(max_list_h);
                    ui.allocate_ui_with_layout(
                        egui::vec2(inner_w, list_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_min_size(egui::vec2(inner_w, list_h));
                            ui.set_max_size(egui::vec2(inner_w, list_h));
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if filtered.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new("No matching models")
                                        .size(12.0)
                                        .color(p.foreground_tertiary),
                                );
                                return;
                            }
                            egui::ScrollArea::vertical()
                                .id_salt(("pp_model_picker_scroll", &pr.id))
                                .min_scrolled_height(list_h)
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                                .show_rows(ui, row_h, filtered.len(), |ui, range| {
                                    for idx in range {
                                        let model_id = &filtered[idx];
                                        let is_sel = model_id == &vs.pp_model_draft;
                                        let (rr, rresp) = ui.allocate_exact_size(
                                            egui::vec2(inner_w - 6.0, row_h),
                                            egui::Sense::click(),
                                        );
                                        let bg = if rresp.hovered() {
                                            p.muted_hover
                                        } else if is_sel {
                                            p.row_selected_bg
                                        } else {
                                            egui::Color32::TRANSPARENT
                                        };
                                        if bg != egui::Color32::TRANSPARENT {
                                            ui.painter().rect_filled(rr, CornerRadius::same(6), bg);
                                        }
                                        let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                            egui::Pos2::new(rr.left() + 8.0, rr.top()),
                                            egui::Pos2::new(rr.right() - 24.0, rr.bottom()),
                                        ));
                                        clip.text(
                                            egui::Pos2::new(rr.left() + 8.0, rr.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            model_id,
                                            egui::FontId::proportional(12.0),
                                            if is_sel { p.foreground } else { p.foreground_secondary },
                                        );
                                        if is_sel {
                                            crate::ui::icons::paint(
                                                ui.painter(),
                                                egui::Pos2::new(rr.right() - 12.0, rr.center().y),
                                                12.0,
                                                Icon::Check,
                                                p.foreground,
                                                1.8,
                                            );
                                        }
                                        if rresp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if rresp.clicked() {
                                            vs.pp_model_draft = model_id.clone();
                                            vs.pp_model_picker_open = false;
                                            vs.pp_model_search.clear();
                                            ui.data_mut(|d| d.remove::<bool>(Id::new("pp_model_search_autofocused")));
                                        }
                                    }
                                });
                        },
                    );
                });
        });

    let pop_rect = area_resp.response.rect;
    ctx.data_mut(|d| d.insert_temp(picker_rect_id, pop_rect));

    let clicked_outside = ctx.input(|i| {
        i.pointer.primary_clicked()
            && i.pointer.interact_pos().is_some_and(|pos| {
                !pop_rect.contains(pos)
                    && !anchor.contains(pos)
                    && browse_btn_rect.is_none_or(|br| !br.contains(pos))
            })
    });
    if clicked_outside {
        vs.pp_model_picker_open = false;
        vs.pp_model_search.clear();
        ctx.data_mut(|d| d.remove::<bool>(Id::new("pp_model_search_autofocused")));
    }
    if !vs.pp_model_picker_open {
        ctx.data_mut(|d| d.remove::<bool>(Id::new("pp_model_search_autofocused")));
    }
}
