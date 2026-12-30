//! Consolidated Wispr Flow-style Settings screen with segmented sub-tabs:
//! `General & Flow Bar` | `Advanced` | `Debug` | `About`

use super::{about, advanced, debug, general, ViewState};
use crate::ui::bridge::AppSnapshot;
use crate::ui::theme::Palette;
use crate::ui::widgets;
use eframe::egui::Ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Advanced,
    Debug,
    About,
}

pub fn render_header(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
) {
    let tabs: Vec<(SettingsTab, &str)> = if snap.settings.debug_mode {
        vec![
            (SettingsTab::General, "General & Flow Bar"),
            (SettingsTab::Advanced, "Advanced"),
            (SettingsTab::Debug, "Debug"),
            (SettingsTab::About, "About"),
        ]
    } else {
        vec![
            (SettingsTab::General, "General & Flow Bar"),
            (SettingsTab::Advanced, "Advanced"),
            (SettingsTab::About, "About"),
        ]
    };

    if !snap.settings.debug_mode && vs.settings_tab == SettingsTab::Debug {
        vs.settings_tab = SettingsTab::General;
    }

    if let Some(next) = widgets::segmented_control(ui, p, &tabs, vs.settings_tab) {
        vs.settings_tab = next;
    }
    ui.add_space(10.0);
}

pub fn render_body(
    ui: &mut Ui,
    p: &Palette,
    snap: &AppSnapshot,
    vs: &mut ViewState,
    on_start_onboarding: impl FnOnce(),
) {
    match vs.settings_tab {
        SettingsTab::General => general::render(ui, p, snap, vs),
        SettingsTab::Advanced => advanced::render(ui, p, snap, vs),
        SettingsTab::Debug => debug::render(ui, p, snap, vs, on_start_onboarding),
        SettingsTab::About => about::render(ui, p, snap),
    }
}
