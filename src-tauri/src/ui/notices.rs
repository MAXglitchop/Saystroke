//! Notice display helpers, floating toast notifications, and footer notice chip.
//!
//! Maps all 12 `NoticeCode` variants from `src-tauri/src/notices.rs` to concise
//! Title Case labels and explanations, wired to Handy's real `NoticeStore`.

use super::bridge;
use super::theme::Palette;
use super::widgets::{self, ButtonVariant};
use crate::notices::{Notice, NoticeCode, NoticeLevel};
use eframe::egui::{self, CornerRadius, Stroke};
use std::time::{Duration, Instant};

pub fn notice_title(code: NoticeCode) -> &'static str {
    match code {
        NoticeCode::TranscriptionFailed => "Transcription Failed",
        NoticeCode::PasteFailed => "Paste Failed",
        NoticeCode::PasteBlockedElevated => "Paste Blocked by Elevated App",
        NoticeCode::NoMicrophone => "No Microphone Found",
        NoticeCode::MicrophoneSilent => "Microphone Is Silent",
        NoticeCode::MicPermissionDenied => "Microphone Permission Denied",
        NoticeCode::RecordingFailed => "Recording Failed",
        NoticeCode::ModelLoadFailed => "Model Load Failed",
        NoticeCode::NoModelSelected => "No Model Selected",
        NoticeCode::PostProcessFailed => "Post-Processing Failed",
        NoticeCode::FileTranscriptionFailed => "File Transcription Failed",
        NoticeCode::FilePostProcessFailed => "File Post-Processing Failed",
    }
}

pub fn notice_hint(code: NoticeCode) -> &'static str {
    match code {
        NoticeCode::TranscriptionFailed => "Try again or switch to another model in Models.",
        NoticeCode::PasteFailed => "Transcript was kept in History so you can copy it manually.",
        NoticeCode::PasteBlockedElevated => "The target window runs as Administrator. Copy from History or run Saystroke elevated.",
        NoticeCode::NoMicrophone => "Connect a microphone or select one under General → Audio.",
        NoticeCode::MicrophoneSilent => "Check mic mute switch, input gain, or selected input channel.",
        NoticeCode::MicPermissionDenied => "Enable desktop microphone access in OS privacy settings.",
        NoticeCode::RecordingFailed => "The input stream could not start. Check your audio device.",
        NoticeCode::ModelLoadFailed => "Verify the model file exists and check accelerator settings.",
        NoticeCode::NoModelSelected => "Download and activate a model in the Models tab.",
        NoticeCode::PostProcessFailed => "Raw transcript was kept. Check your API key, endpoint, and model.",
        NoticeCode::FileTranscriptionFailed => "Ensure the file contains supported audio and a model is loaded.",
        NoticeCode::FilePostProcessFailed => "Raw file transcript was saved to History.",
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub ok: bool,
    pub created_at: Instant,
    pub duration: Duration,
}

impl Toast {
    pub fn info(message: String, ok: bool) -> Self {
        Self {
            message,
            ok,
            created_at: Instant::now(),
            duration: Duration::from_secs(if ok { 3 } else { 5 }),
        }
    }

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.duration
    }
}

/// Render ephemeral action toasts (floating at bottom-right inside the Hub).
pub fn render_toasts(ctx: &egui::Context, p: &Palette, toasts: &mut Vec<Toast>) {
    toasts.retain(|t| !t.is_expired());
    if toasts.is_empty() {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(250));

    egui::Area::new(egui::Id::new("wispr_toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -48.0))
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for toast in toasts.iter() {
                    let accent = if toast.ok { p.success } else { p.destructive };
                    egui::Frame::NONE
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.7)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .shadow(p.card_shadow())
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                                ui.painter().circle_filled(dot.center(), 4.0, accent);
                                ui.label(egui::RichText::new(&toast.message).size(12.5).color(p.foreground));
                            });
                        });
                }
            });
        });
}

/// Render active backend notices banner/drawer inside the Hub.
pub fn render_notice_panel(ui: &mut egui::Ui, p: &Palette, notices: &[Notice]) {
    if notices.is_empty() {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for notice in notices {
            let (bg, fg) = match notice.level {
                NoticeLevel::Error => (p.destructive_bg, p.destructive),
                NoticeLevel::Warning => (p.warning_bg, p.warning),
            };
            egui::Frame::NONE
                .fill(bg)
                .stroke(Stroke::new(1.0, fg.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 96.0).max(140.0));
                            ui.label(
                                egui::RichText::new(notice_title(notice.code))
                                    .size(12.5)
                                    .strong()
                                    .color(fg),
                            );
                            ui.label(
                                egui::RichText::new(notice_hint(notice.code))
                                    .size(11.5)
                                    .color(p.foreground),
                            );
                            if let Some(ref detail) = notice.detail {
                                if !detail.is_empty() {
                                    ui.label(
                                        egui::RichText::new(detail)
                                            .size(11.0)
                                            .monospace()
                                            .color(p.foreground_tertiary),
                                    );
                                }
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::wispr_button(ui, p, "Dismiss", ButtonVariant::Ghost, true).clicked() {
                                bridge::dismiss_notice(notice.source, notice.code);
                            }
                        });
                    });
                });
        }
    });
    ui.add_space(8.0);
}
