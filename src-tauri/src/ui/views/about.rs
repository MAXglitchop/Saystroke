//! About Hub screen: version, native Rust UI info, and app paths.

use crate::ui::bridge::{self, AppSnapshot};
use crate::ui::theme::{self, Palette, DAWN_400, DAWN_500, VAST_950};
use crate::ui::widgets::{self, BadgeTone, ButtonVariant};
use eframe::egui::{self, CornerRadius, Stroke, Ui};

pub fn render(ui: &mut Ui, p: &Palette, snap: &AppSnapshot) {
    let s = &snap.settings;

    widgets::page_header(ui, p, "About", "");

    // Editorial hero banner
    let banner_w = (ui.available_width() - 42.0).max(180.0);
    egui::Frame::NONE
        .fill(DAWN_400)
        .stroke(Stroke::new(1.0, DAWN_500))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.set_width(banner_w);
            ui.set_max_width(banner_w);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Saystroke")
                            .family(theme::serif_family())
                            .size(26.0)
                            .color(VAST_950),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Version {}  •  Native Rust eframe/egui UI  •  Zero WebView",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .size(12.5)
                        .color(VAST_950),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode_badge = if s.stt_mode == crate::settings::SttMode::Cloud {
                        "Cloud STT"
                    } else {
                        "100% Local"
                    };
                    widgets::badge(ui, p, mode_badge, BadgeTone::Dark);
                });
            });
        });
    ui.add_space(14.0);

    widgets::card(ui, p, |ui| {
        widgets::section_label(ui, p, "System & Paths");
        ui.add_space(8.0);

        widgets::setting_row(ui, p, "App Data Directory", &snap.app_data_dir, |ui| {
            if widgets::wispr_button(ui, p, "Open", ButtonVariant::Secondary, false).clicked() {
                bridge::open_folder("data");
            }
        });
        ui.separator();

        widgets::setting_row(ui, p, "Log Directory", &snap.log_dir, |ui| {
            if widgets::wispr_button(ui, p, "Open", ButtonVariant::Secondary, false).clicked() {
                bridge::open_folder("logs");
            }
        });
        ui.separator();

        widgets::setting_row(
            ui,
            p,
            "Active Compute Backend",
            snap.bound_backend.as_deref().unwrap_or("Will initialize on first model load"),
            |ui| {
                let label = if snap.is_portable { "Portable" } else { "Standard" };
                widgets::badge(ui, p, label, BadgeTone::Neutral);
            },
        );
    });
}
