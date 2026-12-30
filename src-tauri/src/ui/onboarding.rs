//! Wispr Flow-inspired first-run onboarding & returning-user migration screens.

use super::bridge::{self, AppSnapshot, DownloadProgressInfo};
use super::theme::{self, Palette, DAWN_400, DAWN_500, VAST_950};
use super::widgets::{self, BadgeTone, ButtonVariant};
use crate::commands::audio::PermissionAccess;
use eframe::egui::{self, CornerRadius, Stroke, Ui};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Permissions,
    Model,
    TryIt,
    Done,
}

impl OnboardingStep {
    fn index(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Permissions => 1,
            Self::Model => 2,
            Self::TryIt => 3,
            Self::Done => 4,
        }
    }
}

pub struct OnboardingState {
    pub active: bool,
    pub step: OnboardingStep,
    pub test_transcript: String,
    pub preview_only: bool,
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self {
            active: false,
            step: OnboardingStep::Welcome,
            test_transcript: String::new(),
            preview_only: false,
        }
    }
}

pub fn render_onboarding(
    ui: &mut Ui,
    p: &Palette,
    state: &mut OnboardingState,
    snap: &AppSnapshot,
    downloads: &HashMap<String, DownloadProgressInfo>,
) {
    let total_steps = 4;
    let current_idx = state.step.index().min(total_steps);

    ui.vertical_centered(|ui| {
        ui.add_space(28.0);
        // Progress dots matching Wispr Flow stepper
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 80.0).max(0.0) / 2.0);
            for i in 0..total_steps {
                let active = i <= current_idx;
                let w = if i == current_idx { 22.0 } else { 8.0 };
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
                let col = if active { p.primary } else { p.border_strong };
                ui.painter().rect_filled(r, CornerRadius::same(255), col);
            }
        });
        ui.add_space(22.0);

        if state.step == OnboardingStep::Done {
            state.active = false;
            if !state.preview_only {
                bridge::complete_onboarding();
            }
            return;
        }
        ui.vertical(|ui| {
            ui.set_width(620.0);
            ui.set_max_width(620.0);
            widgets::card(ui, p, |ui| {
                match state.step {
                    OnboardingStep::Welcome => render_welcome(ui, p, state),
                    OnboardingStep::Permissions => render_permissions(ui, p, state, snap),
                    OnboardingStep::Model => render_model_pick(ui, p, state, snap, downloads),
                    OnboardingStep::TryIt => render_try_it(ui, p, state, snap),
                    OnboardingStep::Done => {}
                }
            });
        });
    });
}

fn render_welcome(ui: &mut Ui, p: &Palette, state: &mut OnboardingState) {
    ui.vertical_centered(|ui| {
        egui::Frame::NONE
            .fill(DAWN_400)
            .stroke(Stroke::new(1.0, DAWN_500))
            .corner_radius(CornerRadius::same(255))
            .inner_margin(egui::Margin::symmetric(14, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("VOICE-TYPING, REIMAGINED IN RUST")
                        .size(10.5)
                        .strong()
                        .color(VAST_950),
                );
            });
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new("Speak naturally.\nSaystroke writes it cleanly.")
                .family(theme::serif_family())
                .size(34.0)
                .color(p.foreground),
        );
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(
                "Local, private speech-to-text powered by Saystroke's native Rust engine — redesigned with a calm editorial Hub and a floating rainbow Flow Bar.",
            )
            .size(13.5)
            .color(p.foreground_tertiary),
        );
        ui.add_space(20.0);

        ui.horizontal(|ui| {
            let w = (ui.available_width() - 16.0) / 3.0;
            feature_tile(ui, p, w, "Local First", "Whisper, Parakeet & Moonshine on your GPU or CPU.");
            feature_tile(ui, p, w, "Floating Pill", "Always-on-top waveform & conic rainbow processing ring.");
            feature_tile(ui, p, w, "Zero WebView", "Pure native Rust eframe/egui — instant & lightweight.");
        });

        ui.add_space(24.0);
        if widgets::wispr_button(ui, p, "Get Started", ButtonVariant::EmbossedDawn, true).clicked() {
            state.step = OnboardingStep::Permissions;
        }
        ui.add_space(6.0);
        if widgets::wispr_button(ui, p, "Skip to Hub", ButtonVariant::Ghost, true).clicked() {
            state.active = false;
            if !state.preview_only {
                bridge::complete_onboarding();
            }
        }
    });
}

fn feature_tile(ui: &mut Ui, p: &Palette, width: f32, title: &str, body: &str) {
    let inner_w = (width - 26.0).max(100.0);
    egui::Frame::NONE
        .fill(p.background_tertiary)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).size(12.5).strong().color(p.foreground));
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(body).size(11.5).color(p.foreground_tertiary)).wrap());
            });
        });
}

fn render_permissions(ui: &mut Ui, p: &Palette, state: &mut OnboardingState, snap: &AppSnapshot) {
    ui.label(
        egui::RichText::new("Microphone access")
            .family(theme::serif_family())
            .size(28.0)
            .color(p.foreground),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Saystroke listens only while you trigger dictation. Audio stays on this machine.")
            .size(13.0)
            .color(p.foreground_tertiary),
    );
    ui.add_space(16.0);

    let (status_text, tone) = match snap.win_mic_permission.overall_access {
        PermissionAccess::Allowed => ("Allowed", BadgeTone::Success),
        PermissionAccess::Denied => ("Denied", BadgeTone::Destructive),
        PermissionAccess::Unknown => ("Ready to verify", BadgeTone::Neutral),
    };
    widgets::sub_card(ui, p, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("System Microphone Permission").strong().size(13.5).color(p.foreground));
                ui.label(
                    egui::RichText::new("Required for live waveform capture and local transcription.")
                        .size(12.0)
                        .color(p.foreground_tertiary),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::badge(ui, p, status_text, tone);
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if widgets::wispr_button(ui, p, "Open Privacy Settings", ButtonVariant::Secondary, false).clicked() {
                bridge::open_mic_privacy();
            }
            if widgets::wispr_button(ui, p, "Re-check", ButtonVariant::Outline, false).clicked() {
                bridge::refresh_snapshot_async();
            }
        });
    });

    ui.add_space(20.0);
    nav_footer(ui, p, state, Some(OnboardingStep::Welcome), OnboardingStep::Model, "Continue");
}

fn render_model_pick(
    ui: &mut Ui,
    p: &Palette,
    state: &mut OnboardingState,
    snap: &AppSnapshot,
    downloads: &HashMap<String, DownloadProgressInfo>,
) {
    ui.label(
        egui::RichText::new("Pick your voice model")
            .family(theme::serif_family())
            .size(28.0)
            .color(p.foreground),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Start with a recommended model — you can switch or add more anytime in Models.")
            .size(13.0)
            .color(p.foreground_tertiary),
    );
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .max_height(280.0)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
        let mut shown = 0;
        for m in snap.models.iter().filter(|m| m.is_recommended || m.is_downloaded) {
            shown += 1;
            let is_selected = snap.settings.selected_model == m.id;
            let bg = if is_selected { p.row_selected_bg } else { p.background_tertiary };
            egui::Frame::NONE
                .fill(bg)
                .stroke(Stroke::new(1.0, if is_selected { DAWN_500 } else { p.border }))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width((ui.available_width() - 26.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&m.name).strong().size(13.5).color(p.foreground));
                                if m.is_recommended {
                                    widgets::badge(ui, p, "Recommended", BadgeTone::Brand);
                                }
                                if m.supports_streaming {
                                    widgets::badge(ui, p, "Live", BadgeTone::Success);
                                }
                            });
                            ui.label(
                                egui::RichText::new(format!("{} MB  •  {}", m.size_mb, m.description))
                                    .size(11.5)
                                    .color(p.foreground_tertiary),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(dp) = downloads.get(&m.id) {
                                if widgets::wispr_button(ui, p, "Cancel", ButtonVariant::Ghost, false).clicked() {
                                    bridge::cancel_download(m.id.clone());
                                }
                                ui.label(egui::RichText::new(format!("{:.0}%", dp.percentage * 100.0)).size(12.0));
                            } else if m.is_downloaded {
                                let label = if is_selected { "Selected" } else { "Use" };
                                let v = if is_selected { ButtonVariant::Dawn } else { ButtonVariant::Primary };
                                if widgets::wispr_button(ui, p, label, v, false).clicked() {
                                    bridge::select_model(m.id.clone());
                                }
                            } else if widgets::wispr_button(ui, p, "Download", ButtonVariant::Primary, false).clicked() {
                                bridge::download_model(m.id.clone());
                            }
                        });
                    });
                    if let Some(dp) = downloads.get(&m.id) {
                        ui.add_space(6.0);
                        widgets::progress_bar(ui, p, dp.percentage, 5.0, theme::DAWN_600);
                    }
                });
            ui.add_space(6.0);
        }
        if shown == 0 {
            ui.label(egui::RichText::new("Loading model catalog...").color(p.foreground_tertiary));
        }
    });

    ui.add_space(16.0);
    nav_footer(ui, p, state, Some(OnboardingStep::Permissions), OnboardingStep::TryIt, "Continue");
}

fn render_try_it(ui: &mut Ui, p: &Palette, state: &mut OnboardingState, snap: &AppSnapshot) {
    ui.label(
        egui::RichText::new("Try it out")
            .family(theme::serif_family())
            .size(28.0)
            .color(p.foreground),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Press your shortcut below and speak into the box — watch the Flow Bar animate.")
            .size(13.0)
            .color(p.foreground_tertiary),
    );
    ui.add_space(14.0);

    let binding = snap
        .settings
        .bindings
        .get("transcribe")
        .map(|b| b.current_binding.as_str())
        .unwrap_or("Ctrl+Space");
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Your shortcut:").size(13.0).color(p.foreground_tertiary));
        widgets::keycap_shortcut(ui, p, binding);
    });
    ui.add_space(10.0);

    ui.add(
        egui::TextEdit::multiline(&mut state.test_transcript)
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Click here, press your shortcut, and say anything..."),
    );

    ui.add_space(20.0);
    nav_footer(ui, p, state, Some(OnboardingStep::Model), OnboardingStep::Done, "Finish Setup");
}

fn nav_footer(
    ui: &mut Ui,
    p: &Palette,
    state: &mut OnboardingState,
    back: Option<OnboardingStep>,
    next: OnboardingStep,
    next_label: &str,
) {
    ui.horizontal(|ui| {
        if let Some(prev) = back {
            if widgets::wispr_button(ui, p, "Back", ButtonVariant::Outline, false).clicked() {
                state.step = prev;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::wispr_button(ui, p, next_label, ButtonVariant::EmbossedDawn, true).clicked() {
                state.step = next;
            }
        });
    });
}
