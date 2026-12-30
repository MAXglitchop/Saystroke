//! Exact Wispr Flow Hub shell (`hub.scss` Modules 164, 165, and 678):
//! - Continuous `--background-tertiary` outer frame (NO full-width header/sidebar split lines)
//! - `44px` drag header with sidebar collapse toggle, theme toggle,
//!   and `46px`-wide Win32 Minimize / Maximize / Close controls
//! - `216px` collapsible left sidebar (`60px` collapsed with spring physics & hover hints):
//!   Logo + `Local` pill → `Home`, `History`, `Dictionary`, `Models`, `Style` → spacer →
//!   `1px` divider → `Preview Flow Bar`, `Settings` (with optional red notice dot)
//! - Inset rounded content page sheet (`border-radius: 24px 24px 16px 16px`, `1px` border,
//!   `8px` right/bottom margin)

pub mod about;
pub mod advanced;
pub mod debug;
pub mod dictionary;
pub mod general;
pub mod history;
pub mod home;
pub mod models;
pub mod post_processing;
pub mod settings;

use super::bridge::{self, AppSnapshot, DownloadProgressInfo};
use super::icons::{self, Icon};
use super::notices;
use super::spring::{Spring, SpringConfig};
use super::theme::{self, Palette, DAWN_400, FATHOM_500, PURE_WHITE, VAST_950};
use crate::managers::transcription_jobs::TranscriptionJob;
use crate::settings::Theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, ResizeDirection, Sense, Stroke,
    StrokeKind, Ui, ViewportCommand,
};
use settings::SettingsTab;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavSection {
    Home,
    History,
    Dictionary,
    Models,
    Style,
    Settings,
}

impl NavSection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::History => "History",
            Self::Dictionary => "Dictionary",
            Self::Models => "Models",
            Self::Style => "Style",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryTab {
    All,
    Saved,
    Diffs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictTab {
    Words,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelsTab {
    All,
    Recommended,
    Downloaded,
    Streaming,
    CloudApi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleTab {
    Prompts,
    Provider,
}

pub struct ViewState {
    pub history_search: String,
    pub history_saved_only: bool,
    pub history_show_diffs: bool,
    pub history_tab: HistoryTab,
    pub dict_tab: DictTab,
    pub dict_search: String,
    pub dict_adding: bool,
    pub models_tab: ModelsTab,
    pub style_tab: StyleTab,
    pub model_search: String,
    pub model_filter_downloaded: bool,
    pub custom_word_draft: String,
    pub binding_draft: String,
    pub cancel_binding_draft: String,
    pub pp_prompt_name: String,
    pub pp_prompt_body: String,
    pub pp_editing_prompt_id: Option<String>,
    pub pp_creating_prompt: bool,
    pub pp_show_api_key: bool,
    pub pp_api_key_draft: String,
    pub pp_base_url_draft: String,
    pub pp_model_draft: String,
    pub pp_api_format_draft: crate::settings::PostProcessApiFormat,
    pub pp_reasoning_effort_draft: crate::settings::ReasoningEffort,
    pub pp_fetched_models: Vec<String>,
    pub pp_fetching_models: bool,
    pub pp_models_loaded_for: String,
    pub pp_model_search: String,
    pub pp_model_picker_open: bool,
    pub pp_models_error: Option<String>,
    pub pp_loaded_provider: String,
    pub pp_modal_open: bool,
    pub pp_editing_provider: Option<String>,
    pub pp_pending_close_on_ok: bool,
    pub pp_testing: bool,
    pub pp_testing_provider: Option<String>,
    pub pp_test_status: Option<(bool, String)>,
    pub stt_loaded_provider: String,
    pub stt_extras_loaded: bool,
    pub stt_show_api_key: bool,
    pub stt_show_advanced: bool,
    pub stt_editing_provider: Option<String>,
    pub stt_settings_provider: Option<String>,
    pub stt_modal_open: bool,
    pub stt_pending_close_on_ok: bool,
    pub stt_base_url_draft: String,
    pub stt_api_key_draft: String,
    pub stt_model_draft: String,
    pub stt_language_draft: String,
    pub stt_prompt_draft: String,
    pub stt_mode_draft: String,
    pub stt_settings_loaded_for: String,
    pub stt_testing: bool,
    pub stt_testing_provider: Option<String>,
    pub stt_test_status: Option<(bool, String)>,
    pub debug_log_filter: String,
    pub debug_diag_output: Option<String>,
    pub external_script_draft: String,
    pub bindings_initialized: bool,
    pub recording_shortcut_id: Option<String>,
    pub shortcut_live_preview: String,
    pub shortcut_recorded_combo: String,
    pub settings_tab: SettingsTab,
    pub sidebar_collapsed: bool,
    pub sidebar_width_spring: Spring,
    pub home_streak_offset: i32,
    pub home_app_icons: std::collections::HashMap<String, Option<egui::TextureHandle>>,
}

impl Default for ViewState {
    fn default() -> Self {
        let start_collapsed = std::env::var("HANDY_PREVIEW_SIDEBAR")
            .map(|v| v == "collapsed")
            .unwrap_or(false);
        let (
            init_models_tab,
            init_stt_modal,
            init_stt_edit,
            init_stt_settings,
            init_style_tab,
            init_pp_modal,
            init_pp_edit,
            init_pp_browse,
        ) = match std::env::var("HANDY_PREVIEW_SUBTAB").as_deref() {
            Ok("cloud") => (ModelsTab::CloudApi, false, None, None, StyleTab::Prompts, false, None, false),
            Ok("cloud_modal") => (ModelsTab::CloudApi, true, None, None, StyleTab::Prompts, false, None, false),
            Ok(s) if s.starts_with("cloud_modal:") => {
                (ModelsTab::CloudApi, true, Some(s[12..].to_string()), None, StyleTab::Prompts, false, None, false)
            }
            Ok(s) if s.starts_with("cloud_settings:") => {
                (ModelsTab::CloudApi, false, None, Some(s[15..].to_string()), StyleTab::Prompts, false, None, false)
            }
            Ok(s) if s.starts_with("cloud:") => {
                (ModelsTab::CloudApi, true, Some(s[6..].to_string()), None, StyleTab::Prompts, false, None, false)
            }
            Ok("style_provider") => (ModelsTab::All, false, None, None, StyleTab::Provider, false, None, false),
            Ok("style_modal") => (ModelsTab::All, false, None, None, StyleTab::Provider, true, None, false),
            Ok(s) if s.starts_with("style_modal:") => {
                (ModelsTab::All, false, None, None, StyleTab::Provider, true, Some(s[12..].to_string()), false)
            }
            Ok(s) if s.starts_with("style_browse:") => {
                (ModelsTab::All, false, None, None, StyleTab::Provider, true, Some(s[13..].to_string()), true)
            }
            _ => (ModelsTab::All, false, None, None, StyleTab::Prompts, false, None, false),
        };
        let init_w = if start_collapsed { 60.0 } else { 216.0 };
        Self {
            history_search: String::new(),
            history_saved_only: false,
            history_show_diffs: true,
            history_tab: HistoryTab::All,
            dict_tab: DictTab::Words,
            dict_search: String::new(),
            dict_adding: false,
            models_tab: init_models_tab,
            style_tab: init_style_tab,
            model_search: String::new(),
            model_filter_downloaded: false,
            custom_word_draft: String::new(),
            binding_draft: String::new(),
            cancel_binding_draft: String::new(),
            pp_prompt_name: String::new(),
            pp_prompt_body: String::new(),
            pp_editing_prompt_id: None,
            pp_creating_prompt: false,
            pp_show_api_key: false,
            pp_api_key_draft: String::new(),
            pp_base_url_draft: String::new(),
            pp_model_draft: String::new(),
            pp_api_format_draft: crate::settings::PostProcessApiFormat::OpenAi,
            pp_reasoning_effort_draft: crate::settings::ReasoningEffort::Default,
            pp_fetched_models: Vec::new(),
            pp_fetching_models: false,
            pp_models_loaded_for: String::new(),
            pp_model_search: String::new(),
            pp_model_picker_open: init_pp_browse,
            pp_models_error: None,
            pp_loaded_provider: String::new(),
            pp_modal_open: init_pp_modal,
            pp_editing_provider: init_pp_edit,
            pp_pending_close_on_ok: false,
            pp_testing: false,
            pp_testing_provider: None,
            pp_test_status: None,
            stt_loaded_provider: String::new(),
            stt_extras_loaded: false,
            stt_show_api_key: false,
            stt_show_advanced: false,
            stt_editing_provider: init_stt_edit,
            stt_settings_provider: init_stt_settings,
            stt_modal_open: init_stt_modal,
            stt_pending_close_on_ok: false,
            stt_base_url_draft: String::new(),
            stt_api_key_draft: String::new(),
            stt_model_draft: String::new(),
            stt_language_draft: String::new(),
            stt_prompt_draft: String::new(),
            stt_mode_draft: String::new(),
            stt_settings_loaded_for: String::new(),
            stt_testing: false,
            stt_testing_provider: None,
            stt_test_status: None,
            debug_log_filter: String::new(),
            debug_diag_output: None,
            external_script_draft: String::new(),
            bindings_initialized: false,
            recording_shortcut_id: None,
            shortcut_live_preview: String::new(),
            shortcut_recorded_combo: String::new(),
            settings_tab: SettingsTab::General,
            sidebar_collapsed: start_collapsed,
            sidebar_width_spring: Spring::new(init_w),
            home_streak_offset: 0,
            home_app_icons: std::collections::HashMap::new(),
        }
    }
}

pub fn render_hub(
    ctx: &egui::Context,
    p: &Palette,
    section: &mut NavSection,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    downloads: &HashMap<String, DownloadProgressInfo>,
    jobs: &HashMap<i64, TranscriptionJob>,
    playing_entry_id: Option<i64>,
    display_wpm: f32,
    on_start_onboarding: impl FnOnce(),
) {
    if !vs.bindings_initialized && !snap.settings.bindings.is_empty() {
        vs.binding_draft = snap
            .settings
            .bindings
            .get("transcribe")
            .map(|b| b.current_binding.clone())
            .unwrap_or_default();
        vs.cancel_binding_draft = snap
            .settings
            .bindings
            .get("cancel")
            .map(|b| b.current_binding.clone())
            .unwrap_or_default();
        vs.external_script_draft = snap
            .settings
            .external_script_path
            .clone()
            .unwrap_or_default();
        vs.bindings_initialized = true;
    }

    // Safety: never leave global shortcuts suspended if the user leaves General & Flow Bar.
    if vs.recording_shortcut_id.is_some()
        && (*section != NavSection::Settings || vs.settings_tab != SettingsTab::General)
    {
        vs.recording_shortcut_id = None;
        vs.shortcut_live_preview.clear();
        vs.shortcut_recorded_combo.clear();
        bridge::stop_shortcut_recording();
    }

    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let win_r: u8 = if is_maximized { 0 } else { 8 };

    // Apply native Windows 11 hardware-AA rounded corners & OS drop shadow once
    apply_win11_rounded_corners();

    // Advance sidebar collapse spring (60px collapsed <-> 216px expanded, Module 678)
    let target_w = if vs.sidebar_collapsed { 60.0 } else { 216.0 };
    vs.sidebar_width_spring.set_target(target_w);
    let dt = ctx.input(|i| i.unstable_dt).min(0.05);
    if vs.sidebar_width_spring.step(dt, SpringConfig::FLOW_SNAP) {
        ctx.request_repaint();
    }
    let sidebar_w = vs.sidebar_width_spring.value.clamp(60.0, 216.0);
    let show_labels = sidebar_w > 118.0;
    let label_alpha = ((sidebar_w - 118.0) / 68.0).clamp(0.0, 1.0);

    // Native frameless window edge/corner resize handles (when not maximized)
    if !is_maximized {
        handle_frameless_resize(ctx);
    }

    // === Top Header Bar (Module 164: seamless 44px on --background-tertiary, NO bottom border) ===
    egui::TopBottomPanel::top("wispr_titlebar")
        .exact_height(44.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(p.background_tertiary)
                .inner_margin(egui::Margin { left: 10, right: 0, top: 0, bottom: 0 }),
        )
        .show(ctx, |ui| {
            let bar_rect = ui.max_rect();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                // Sidebar collapse toggle icon (matches Module 164 sidebarActionsContainer)
                if sidebar_toggle_btn(ui, p, !vs.sidebar_collapsed) {
                    vs.sidebar_collapsed = !vs.sidebar_collapsed;
                }

                // Right-side controls: Theme sun/moon icon + 46px full-height Win32 window controls
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    if win_control_btn(ui, p, WinBtn::Close) {
                        if bridge::tray_enabled() {
                            if !bridge::hide_hub() {
                                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                            }
                        } else {
                            bridge::request_quit();
                        }
                    }
                    if win_control_btn(ui, p, if is_maximized { WinBtn::Restore } else { WinBtn::Maximize }) {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                    }
                    if win_control_btn(ui, p, WinBtn::Minimize) {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }

                    ui.add_space(6.0);
                    let next_theme = if p.is_dark { Theme::Light } else { Theme::Dark };
                    if theme_toggle_btn(ui, p) {
                        bridge::set_theme(next_theme);
                    }
                });
            });

            // Drag handle over empty center area of the header
            let drag_rect = Rect::from_min_max(
                Pos2::new(bar_rect.left() + 52.0, bar_rect.top()),
                Pos2::new((bar_rect.right() - 190.0).max(bar_rect.left() + 62.0), bar_rect.bottom()),
            );
            let drag_resp = ui.interact(drag_rect, egui::Id::new("wispr_titlebar_drag"), Sense::click_and_drag());
            if drag_resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
            }
        });

    // === Left Sidebar (Module 678: 216px / 60px collapsed, seamless --background-tertiary, NO divider line on right) ===
    let mut hover_hint: Option<(Pos2, &'static str)> = None;
    egui::SidePanel::left("wispr_hub_sidebar")
        .exact_width(sidebar_w)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(p.background_tertiary)
                .stroke(Stroke::NONE)
                .inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 12 }),
        )
        .show(ctx, |ui| {
            // Top Brand Row (.flowSection: exact logo-3d.svg asset + wordmark + planPill)
            let logo_h = 33.0;
            let (logo_rect, _logo_resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), logo_h), Sense::hover());
            let mark_w: f32 = if show_labels { 38.0 } else { 34.0 };
            let mark_h: f32 = (mark_w * 0.48537_f32).round();
            let raw_x = if show_labels {
                logo_rect.left() + 2.0
            } else {
                logo_rect.center().x - mark_w * 0.5
            };
            let ppp = ui.ctx().pixels_per_point();
            let px_snap = |v: f32| (v * ppp).round() / ppp;
            let icon_rect = Rect::from_min_size(
                Pos2::new(px_snap(raw_x), px_snap(logo_rect.center().y - mark_h * 0.5)),
                egui::vec2(px_snap(mark_w), px_snap(mark_h)),
            );
            let cy = logo_rect.center().y;
            let mark_x = icon_rect.left();
            paint_brand_logo(ui.ctx(), ui.painter(), icon_rect, show_labels);
            if show_labels {
                let fg_a = p.foreground.gamma_multiply(label_alpha);
                let text_x = mark_x + mark_w + 8.0;
                let text_rect = ui.painter().text(
                    Pos2::new(text_x, cy),
                    Align2::LEFT_CENTER,
                    "Saystroke",
                    FontId::new(17.0, theme::serif_family()),
                    fg_a,
                );
                // Compact .planPill ("Local" or "Cloud" when Cloud STT API is active)
                let is_cloud = snap.settings.stt_mode == crate::settings::SttMode::Cloud;
                let pill_text = if is_cloud { "Cloud" } else { "Local" };
                let pill_bg = if is_cloud {
                    let alpha = if p.is_dark { 0.28 } else { 0.22 };
                    FATHOM_500.gamma_multiply(alpha * label_alpha)
                } else {
                    DAWN_400.gamma_multiply(label_alpha)
                };
                let pill_fg = if is_cloud {
                    if p.is_dark { theme::FATHOM_300 } else { Color32::from_rgb(0x0b, 0x6b, 0x5d) }
                } else {
                    theme::CHORD_600
                };
                let pill_rect = Rect::from_min_size(
                    Pos2::new(text_rect.right() + 7.0, cy - 9.0),
                    egui::vec2(40.0, 18.0),
                );
                ui.painter().rect_filled(pill_rect, CornerRadius::same(255), pill_bg);
                ui.painter().text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    pill_text,
                    FontId::proportional(10.0),
                    pill_fg.gamma_multiply(label_alpha),
                );
            }

            ui.add_space(16.0);

            // Top Nav (.topNav — NO uppercase section labels, exact gap: 4px)
            ui.spacing_mut().item_spacing.y = 4.0;
            for target in [
                NavSection::Home,
                NavSection::History,
                NavSection::Dictionary,
                NavSection::Models,
                NavSection::Style,
            ] {
                if let Some(pos) = nav_item(ui, p, section, target, show_labels, label_alpha, false) {
                    hover_hint = Some((pos, target.label()));
                }
            }

            // Bottom Nav (.bottomSection + .divider + .bottomNav anchored at bottom)
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;

                // Subtle bottom version/engine row (hidden cleanly when collapsed)
                if show_labels {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(p.foreground_tertiary.gamma_multiply(label_alpha)),
                        );
                    });
                    if let Some(ref backend) = snap.bound_backend {
                        ui.horizontal(|ui| {
                            let (d, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                            ui.painter().circle_filled(d.center(), 2.8, FATHOM_500);
                            ui.label(
                                egui::RichText::new(backend)
                                    .size(10.5)
                                    .color(p.foreground_tertiary.gamma_multiply(label_alpha)),
                            );
                        });
                    }
                    ui.add_space(4.0);
                }

                // Settings item (with red .badgeDot when notices are active, matching Module 678)
                let has_notices = !snap.active_notices.is_empty();
                if let Some(pos) = nav_item(ui, p, section, NavSection::Settings, show_labels, label_alpha, has_notices) {
                    hover_hint = Some((pos, NavSection::Settings.label()));
                }

                // Crisp 1px .divider right above bottomNav
                ui.add_space(4.0);
                let (div_r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(div_r, CornerRadius::ZERO, p.border);
                ui.add_space(4.0);
            });
        });

    // Floating collapsed-mode tooltip pill (.hoverHint)
    if let Some((anchor, text)) = hover_hint {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("sidebar_hover_hint")));
        let font = FontId::proportional(12.0);
        let bg = if p.is_dark { theme::VAST_50 } else { VAST_950 };
        let fg = if p.is_dark { VAST_950 } else { PURE_WHITE };
        let galley = painter.layout_no_wrap(text.to_string(), font.clone(), fg);
        let sz = egui::vec2(galley.size().x + 16.0, 28.0);
        let rect = Rect::from_min_size(Pos2::new(anchor.x + 8.0, anchor.y - sz.y * 0.5), sz);
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    }

    // === Inset Floating Page Sheet (Module 165 .page: radius 24/24/16/16, 1px border, 8px margin) ===
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(p.background_tertiary)
                .inner_margin(egui::Margin { left: 0, right: 8, top: 0, bottom: 8 }),
        )
        .show(ctx, |ui| {
            let sheet_rect = ui.available_rect_before_wrap();
            ui.painter().rect_filled(
                sheet_rect,
                CornerRadius { nw: 24, ne: 24, sw: 16, se: 16 },
                p.background,
            );
            let inner = Rect::from_min_max(
                Pos2::new(sheet_rect.left() + 1.0, sheet_rect.top() + 1.0),
                Pos2::new(sheet_rect.right() - 1.0, sheet_rect.bottom() - 1.0),
            );
            // Compute content width strictly from the fixed sheet width (never from ScrollArea's
            // oscillating available_width) so scrolling never shifts or grows content.
            // Match Wispr Flow Module 165 `.page { padding: 40px 40px 0; align-items: center }`
            // while expanding fluidly on wide/maximized windows instead of leaving a dead right void.
            let pad_x = if inner.width() >= 1100.0 { 40.0 } else { 32.0 };
            let pad_top = if inner.width() >= 1100.0 { 36.0 } else { 24.0 };
            let scroll_rect = Rect::from_min_max(
                Pos2::new(inner.left() + pad_x, inner.top() + pad_top),
                Pos2::new(inner.right() - pad_x, inner.bottom() - 2.0),
            );
            let max_content_w = if *section == NavSection::Settings {
                1040.0
            } else {
                1440.0
            };
            let content_w = scroll_rect.width().min(max_content_w).max(280.0);
            let center_pad = ((scroll_rect.width() - content_w) * 0.5).max(0.0);

            // Render pinned (non-scrolling) header/tabs for History, Models, and Settings so
            // switching tabs and searching never scroll out of view.
            let mut body_top = scroll_rect.top();
            if matches!(*section, NavSection::History | NavSection::Models | NavSection::Settings) {
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
                    ui.set_clip_rect(inner);
                    let spacing_x = ui.spacing().item_spacing.x;
                    let hdr_resp = if center_pad > 0.5 {
                        ui.horizontal_top(|ui| {
                            ui.add_space((center_pad - spacing_x).max(0.0));
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                ui.set_max_width(content_w);
                                match *section {
                                    NavSection::History => history::render_header(ui, p, snap, vs),
                                    NavSection::Models => models::render_header(ui, p, snap, vs, downloads),
                                    NavSection::Settings => settings::render_header(ui, p, snap, vs),
                                    _ => {}
                                }
                            });
                        })
                        .response
                    } else {
                        ui.vertical(|ui| {
                            ui.set_width(content_w);
                            ui.set_max_width(content_w);
                            match *section {
                                NavSection::History => history::render_header(ui, p, snap, vs),
                                NavSection::Models => models::render_header(ui, p, snap, vs, downloads),
                                NavSection::Settings => settings::render_header(ui, p, snap, vs),
                                _ => {}
                            }
                        })
                        .response
                    };
                    body_top = hdr_resp.rect.bottom().min(scroll_rect.bottom());
                });
            }

            let body_rect = Rect::from_min_max(
                Pos2::new(scroll_rect.left(), body_top),
                scroll_rect.max,
            );
            let body_clip = Rect::from_min_max(
                Pos2::new(inner.left(), body_top),
                inner.max,
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                ui.set_clip_rect(body_clip);
                let scroll_key = match *section {
                    NavSection::History => (*section as u8, vs.history_tab as u8),
                    NavSection::Settings => (*section as u8, vs.settings_tab as u8),
                    NavSection::Models => (*section as u8, vs.models_tab as u8),
                    _ => (*section as u8, 0),
                };
                egui::ScrollArea::vertical()
                    .id_salt(("hub_page_scroll", scroll_key))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        // Do NOT pass ui.available_height() here — inside ScrollArea::vertical()
                        // that feeds back into content_size and causes runaway growth on scroll.
                        // Center inside the full-width ScrollArea so wheel scrolling works on side margins too.
                        let spacing_x = ui.spacing().item_spacing.x;
                        let render_col = |ui: &mut Ui| {
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                ui.set_max_width(content_w);
                                if matches!(*section, NavSection::History | NavSection::Models | NavSection::Settings) {
                                    ui.add_space(match *section {
                                        NavSection::History => 12.0,
                                        NavSection::Models => 14.0,
                                        _ => 4.0,
                                    });
                                }
                                notices::render_notice_panel(ui, p, &snap.active_notices);

                                match *section {
                                    NavSection::Home => home::render(ui, p, snap, vs, playing_entry_id, display_wpm, section),
                                    NavSection::History => history::render_body(ui, p, snap, vs, jobs, playing_entry_id),
                                    NavSection::Dictionary => dictionary::render(ui, p, snap, vs),
                                    NavSection::Models => models::render_body(ui, p, snap, vs, downloads),
                                    NavSection::Style => post_processing::render(ui, p, snap, vs),
                                    NavSection::Settings => settings::render_body(ui, p, snap, vs, on_start_onboarding),
                                }
                                ui.add_space(32.0);
                            });
                        };
                        if center_pad > 0.5 {
                            ui.horizontal_top(|ui| {
                                ui.add_space((center_pad - spacing_x).max(0.0));
                                render_col(ui);
                            });
                        } else {
                            render_col(ui);
                        }
                    });
            });
            // Draw crisp rounded sheet border on top so scrolled content stays tucked cleanly inside.
            ui.painter().rect_stroke(
                sheet_rect,
                CornerRadius { nw: 24, ne: 24, sw: 16, se: 16 },
                Stroke::new(1.0, p.border),
                StrokeKind::Inside,
            );
        });

    // Subtle crisp 1px outer frame border for frameless rounded window
    if !is_maximized {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("win_border")))
            .rect_stroke(screen, CornerRadius::same(win_r), Stroke::new(1.0, p.border_strong), StrokeKind::Inside);
    }
}

#[cfg(windows)]
fn apply_win11_rounded_corners() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::ffi::c_void;

    static APPLIED: AtomicBool = AtomicBool::new(false);
    if APPLIED.load(Ordering::Relaxed) {
        return;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let title: Vec<u16> = "Saystroke\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != GetCurrentProcessId() {
            return;
        }
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&pref as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        APPLIED.store(true, Ordering::Relaxed);
    }
}

#[cfg(not(windows))]
fn apply_win11_rounded_corners() {}

/// Exact `logo-3d.svg` pre-rendered from 2048px `resvg` output via Lanczos
/// into DPI-matched buckets (`40/50/60/80 px` wide) so `egui` draws 1:1 texels
/// with zero bilinear downscale aliasing or curve shimmer.
pub(crate) fn paint_brand_logo(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    expanded: bool,
) {
    use std::sync::{Mutex, OnceLock};
    static TEX: OnceLock<Mutex<Option<(u8, egui::TextureHandle)>>> = OnceLock::new();
    let ppp = ctx.pixels_per_point();
    let bucket: u8 = if !expanded {
        40
    } else if ppp <= 1.12 {
        40
    } else if ppp <= 1.38 {
        50
    } else if ppp <= 1.75 {
        60
    } else {
        80
    };
    let slot = TEX.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|(b, _)| *b != bucket) {
        let bytes: &[u8] = match bucket {
            40 => include_bytes!("../../../resources/saystroke_logo_40.png"),
            50 => include_bytes!("../../../resources/saystroke_logo_50.png"),
            60 => include_bytes!("../../../resources/saystroke_logo_60.png"),
            _ => include_bytes!("../../../resources/saystroke_logo_80.png"),
        };
        if let Some(img) = super::provider_icons::decode_png_rgba(bytes) {
            *guard = Some((
                bucket,
                ctx.load_texture(
                    format!("saystroke_exact_svg_logo_{bucket}"),
                    img,
                    egui::TextureOptions::LINEAR,
                ),
            ));
        }
    }
    if let Some((_, tex)) = guard.as_ref() {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

fn nav_item(
    ui: &mut Ui,
    p: &Palette,
    active: &mut NavSection,
    target: NavSection,
    show_labels: bool,
    label_alpha: f32,
    badge_dot: bool,
) -> Option<Pos2> {
    let is_active = *active == target;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), Sense::click());
    if resp.clicked() {
        *active = target;
    }
    let highlight_t = ui.ctx().animate_bool_responsive(resp.id.with("nav_hl"), is_active || resp.hovered());
    let bg = theme::mix_color(p.background_tertiary, p.sidebar_item_active, highlight_t);
    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);

    // Module 678: 20x20 icon, 14px font-weight 550 label in --foreground (no dimmed gray!)
    let icon_c = if show_labels {
        Pos2::new(rect.left() + 18.0, rect.center().y)
    } else {
        rect.center()
    };
    paint_nav_icon(ui.painter(), icon_c, target, p.foreground);

    // Optional red 8px .badgeDot on top-right of icon with 2px matching ring
    if badge_dot {
        let dot_c = Pos2::new(icon_c.x + 7.5, icon_c.y - 7.5);
        ui.painter().circle_filled(dot_c, 5.2, bg);
        ui.painter().circle_filled(dot_c, 3.6, Color32::from_rgb(0xef, 0x44, 0x44));
    }

    if show_labels {
        ui.painter().text(
            Pos2::new(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            target.label(),
            FontId::proportional(14.0),
            p.foreground.gamma_multiply(label_alpha),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if !show_labels {
            return Some(Pos2::new(rect.right(), rect.center().y));
        }
    }
    None
}

fn sidebar_toggle_btn(ui: &mut Ui, p: &Palette, _expanded: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.sidebar_item_active);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    icons::paint(ui.painter(), rect.center(), 18.0, Icon::PanelLeft, p.foreground, 1.5);
    resp.clicked()
}

fn theme_toggle_btn(ui: &mut Ui, p: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.sidebar_item_active);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let icon = if p.is_dark { Icon::Sun } else { Icon::Moon };
    icons::paint(ui.painter(), rect.center(), 17.5, icon, p.foreground, 1.5);
    resp.clicked()
}

fn paint_nav_icon(painter: &egui::Painter, c: Pos2, section: NavSection, color: egui::Color32) {
    let icon = match section {
        NavSection::Home => Icon::Home,
        NavSection::History => Icon::History,
        NavSection::Dictionary => Icon::Dictionary,
        NavSection::Models => Icon::Models,
        NavSection::Style => Icon::Style,
        NavSection::Settings => Icon::Settings,
    };
    // Match Lucide default strokeWidth=2 scaled from 24x24 -> 20x20 (= 1.667px)
    icons::paint(painter, c, 20.0, icon, color, 2.0 * (20.0 / 24.0));
}

#[derive(Clone, Copy)]
enum WinBtn {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn win_control_btn(ui: &mut Ui, p: &Palette, kind: WinBtn) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(46.0, 44.0), Sense::click());
    let hovered = resp.hovered();
    let is_close = matches!(kind, WinBtn::Close);
    if hovered {
        let bg = if is_close { Color32::from_rgb(0xe8, 0x11, 0x23) } else { p.sidebar_item_active };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
    }
    let col = if hovered && is_close { PURE_WHITE } else { p.foreground };
    let st = Stroke::new(1.2, col);
    let c = rect.center();
    match kind {
        WinBtn::Minimize => {
            ui.painter().line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], st);
        }
        WinBtn::Maximize => {
            ui.painter().rect_stroke(Rect::from_center_size(c, egui::vec2(9.5, 9.5)), CornerRadius::ZERO, st, StrokeKind::Middle);
        }
        WinBtn::Restore => {
            ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(c.x + 1.5, c.y - 1.5), egui::vec2(7.5, 7.5)), CornerRadius::ZERO, st, StrokeKind::Middle);
            ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(c.x - 1.5, c.y + 1.5), egui::vec2(7.5, 7.5)), CornerRadius::ZERO, st, StrokeKind::Middle);
        }
        WinBtn::Close => {
            ui.painter().line_segment([c + egui::vec2(-4.5, -4.5), c + egui::vec2(4.5, 4.5)], st);
            ui.painter().line_segment([c + egui::vec2(4.5, -4.5), c + egui::vec2(-4.5, 4.5)], st);
        }
    }
    resp.clicked()
}

fn handle_frameless_resize(ctx: &egui::Context) {
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let rect = ctx.screen_rect();
    let m = 6.0;
    let left = pos.x - rect.left() < m;
    let right = rect.right() - pos.x < m;
    let top = pos.y - rect.top() < m;
    let bottom = rect.bottom() - pos.y < m;

    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    };

    if let Some(d) = dir {
        let cursor = match d {
            ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}
