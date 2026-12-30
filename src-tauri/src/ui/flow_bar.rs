//! Exact Wispr Flow Floating Flow Bar pill rendered as a native transparent,
//! frameless, always-on-top `egui` deferred viewport (`wispr_flow_bar_overlay`).
//!
//! States matching `FlowBar.module.scss`:
//! - **Resting:** Tiny `44×10` translucent pill (`rgba(0,0,0,0.5)`, `1px hsla(0,0%,100%,0.5)`)
//! - **Hover / Ready:** Expands via spring (`420/34`) to a `148×34` black pill with mic glyph & hotkey hint
//! - **Recording (`active_ptt` / `active_popo`):** `184×38` black capsule with cancel (`×`), live 9-bar bell-curve waveform, and stop (`■`)
//! - **Processing (`rainbowProcessing`):** **Spinning 1px conic-gradient rainbow border** (Dawn → Signal → Flare → Glow → Chord → Dawn, 6s linear) + 8-spoke spinner + `"Transcribing..."` / `"Polishing..."`
//! - **Instruct Mode:** Crisp `1px` `--signal-500` pink border + pink waveform bars
//! - **Live Streaming Panel:** Spring-grown transcript card anchored above/below the pill
//! - **Notice Pill:** Warning/error dot + Title Case message + click to open Hub

#[cfg(not(windows))]
use super::bridge::{self, OverlayMode};
#[cfg(windows)]
use super::bridge::OverlayMode;
use super::focused_app::FocusedAppInfo;
use crate::insertion_guard::FallbackReason;
#[cfg(not(windows))]
use super::icons::{self, Icon};
#[cfg(not(windows))]
use super::notices::notice_title;
#[cfg(not(windows))]
use super::theme::{
    mix_color, DAWN_500, FATHOM_500, GLOW_300, PURE_BLACK, PURE_WHITE, RED_450, SIGNAL_500,
    VAST_900,
};
#[cfg(not(windows))]
use super::widgets::{paint_flow_pill_bg, paint_rainbow_pill, paint_spinner, paint_waveform};
use crate::managers::transcription::{StreamPhase, StreamWorkKind};
#[cfg(not(windows))]
use crate::notices::{Notice, NoticeLevel};
#[cfg(windows)]
use crate::notices::Notice;
use crate::settings::{OverlayPosition, OverlayStyle};
#[cfg(not(windows))]
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, TextureHandle,
    ViewportBuilder, ViewportCommand, ViewportId,
};
#[cfg(windows)]
use eframe::egui::{self, TextureHandle, ViewportId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowBarPreviewMode {
    Off,
    Resting,
    Recording,
    Rainbow,
    Instruct,
    Live,
    Notice,
    Fallback,
}

pub const WAVE_BARS: usize = 30;
pub(crate) const BAR_MIN_H: f32 = 4.0;
pub(crate) const BAR_MAX_H: f32 = 20.0;
pub(crate) const SPRING_PERIOD: f32 = 0.30;
pub(crate) const SPRING_DAMPING: f32 = 0.60;

#[cfg(not(windows))]
#[derive(Clone, Copy, Debug)]
struct BarSpringState {
    heights: [f32; WAVE_BARS],
    vels: [f32; WAVE_BARS],
    last_time: f64,
}

#[cfg(not(windows))]
impl Default for BarSpringState {
    fn default() -> Self {
        Self {
            heights: [BAR_MIN_H; WAVE_BARS],
            vels: [0.0; WAVE_BARS],
            last_time: -1.0,
        }
    }
}

pub struct FlowBarState {
    pub mode: OverlayMode,
    pub capture_ready: bool,
    pub mic_levels: Vec<f32>,
    pub target_levels: [f32; WAVE_BARS],
    pub committed_text: String,
    pub tentative_text: String,
    pub stream_phase: Option<StreamPhase>,
    pub stream_work_kind: Option<StreamWorkKind>,
    pub notice: Option<Notice>,
    pub preview: FlowBarPreviewMode,
}

impl Default for FlowBarState {
    fn default() -> Self {
        Self {
            mode: OverlayMode::Hidden,
            capture_ready: false,
            mic_levels: Vec::new(),
            target_levels: [0.0; WAVE_BARS],
            committed_text: String::new(),
            tentative_text: String::new(),
            stream_phase: None,
            stream_work_kind: None,
            notice: None,
            preview: FlowBarPreviewMode::Off,
        }
    }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl FlowBarState {
    pub fn reset_bars(&mut self) {
        self.target_levels = [0.0; WAVE_BARS];
        self.mic_levels.clear();
    }

    pub fn update_levels(&mut self, raw: &[f32]) {
        if raw.is_empty() {
            self.target_levels = [0.0; WAVE_BARS];
            self.mic_levels.clear();
            return;
        }
        if raw.len() == WAVE_BARS {
            for (i, slot) in self.target_levels.iter_mut().enumerate() {
                *slot = clamp_unit(raw[i]);
            }
        } else {
            let last = (raw.len() - 1) as f32;
            for (i, slot) in self.target_levels.iter_mut().enumerate() {
                let pos = (i as f32 / (WAVE_BARS - 1) as f32) * last;
                let i0 = pos.floor() as usize;
                let i1 = (i0 + 1).min(raw.len() - 1);
                let v = raw[i0] + (raw[i1] - raw[i0]) * pos.fract();
                *slot = clamp_unit(v);
            }
        }
        self.mic_levels = self.target_levels.to_vec();
    }

    pub fn should_show(&self, style: OverlayStyle) -> bool {
        let g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
        let eff_preview = if g.last_synced_preview == Some(self.preview) {
            g.preview
        } else {
            self.preview
        };
        if eff_preview != FlowBarPreviewMode::Off {
            return true;
        }
        if g.mode == OverlayMode::TranscriptFallback {
            return true;
        }
        // Always show the tiny Wispr-style Resting pill when idle unless the user
        // explicitly picked "Hidden" (`OverlayStyle::None`).
        style != OverlayStyle::None
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(windows))]
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, OnceLock};
#[cfg(not(windows))]
use std::time::Duration;

static VIEWPORT_OPEN: AtomicBool = AtomicBool::new(false);
#[cfg(not(windows))]
static VIEWPORT_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub(crate) struct LiveOverlaySnapshot {
    pub(crate) mode: OverlayMode,
    pub(crate) capture_ready: bool,
    pub(crate) target_levels: [f32; WAVE_BARS],
    pub(crate) committed_text: String,
    pub(crate) tentative_text: String,
    pub(crate) stream_phase: Option<StreamPhase>,
    pub(crate) stream_work_kind: Option<StreamWorkKind>,
    pub(crate) notice: Option<Notice>,
    pub(crate) fallback_text: String,
    pub(crate) fallback_reason: Option<FallbackReason>,
    pub(crate) preview: FlowBarPreviewMode,
    pub(crate) last_synced_preview: Option<FlowBarPreviewMode>,
    pub(crate) position: OverlayPosition,
    pub(crate) hotkey: String,
    pub(crate) app_name: Option<String>,
    pub(crate) app_exe: Option<String>,
    #[cfg(not(windows))]
    pub(crate) app_icon: Option<TextureHandle>,
}

impl Default for LiveOverlaySnapshot {
    fn default() -> Self {
        Self {
            mode: OverlayMode::Hidden,
            capture_ready: false,
            target_levels: [0.0; WAVE_BARS],
            committed_text: String::new(),
            tentative_text: String::new(),
            stream_phase: None,
            stream_work_kind: None,
            notice: None,
            fallback_text: String::new(),
            fallback_reason: None,
            preview: FlowBarPreviewMode::Off,
            last_synced_preview: None,
            position: OverlayPosition::Bottom,
            hotkey: "CTRL+ALT".to_string(),
            app_name: None,
            app_exe: None,
            #[cfg(not(windows))]
            app_icon: None,
        }
    }
}

static LIVE_OVERLAY: OnceLock<Mutex<LiveOverlaySnapshot>> = OnceLock::new();

pub(crate) fn live_overlay() -> &'static Mutex<LiveOverlaySnapshot> {
    LIVE_OVERLAY.get_or_init(|| Mutex::new(LiveOverlaySnapshot::default()))
}

pub fn live_overlay_show(mode: OverlayMode) {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.mode = mode;
    if matches!(mode, OverlayMode::Recording | OverlayMode::Streaming) {
        g.capture_ready = false;
        g.stream_phase = None;
        g.stream_work_kind = None;
        g.committed_text.clear();
        g.tentative_text.clear();
        g.target_levels = [0.0; WAVE_BARS];
    }
    if mode != OverlayMode::TranscriptFallback {
        g.fallback_text.clear();
        g.fallback_reason = None;
    }
    if !matches!(mode, OverlayMode::Notice | OverlayMode::LiveNotice) {
        g.notice = None;
    }
}

pub fn live_overlay_hide() {
    let preview_off = {
        let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
        g.mode = OverlayMode::Hidden;
        g.capture_ready = false;
        g.target_levels = [0.0; WAVE_BARS];
        g.notice = None;
        g.stream_phase = None;
        g.stream_work_kind = None;
        g.committed_text.clear();
        g.tentative_text.clear();
        g.fallback_text.clear();
        g.fallback_reason = None;
        g.preview == FlowBarPreviewMode::Off
    };
    #[cfg(windows)]
    if preview_off && super::bridge::overlay_style_is_hidden() {
        VIEWPORT_OPEN.store(false, Ordering::SeqCst);
        super::flow_bar_win::set_visible_and_notify(false);
    }
    #[cfg(not(windows))]
    let _ = preview_off;
}

pub fn live_overlay_ready() {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.capture_ready = true;
}

pub fn live_overlay_levels(raw: &[f32]) -> bool {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    if matches!(g.mode, OverlayMode::Hidden | OverlayMode::Resting) {
        return false;
    }
    if raw.is_empty() {
        g.target_levels = [0.0; WAVE_BARS];
        return true;
    }
    if raw.len() == WAVE_BARS {
        for (i, slot) in g.target_levels.iter_mut().enumerate() {
            *slot = clamp_unit(raw[i]);
        }
    } else {
        let last = (raw.len() - 1) as f32;
        for (i, slot) in g.target_levels.iter_mut().enumerate() {
            let pos = (i as f32 / (WAVE_BARS - 1) as f32) * last;
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(raw.len() - 1);
            *slot = clamp_unit(raw[i0] + (raw[i1] - raw[i0]) * pos.fract());
        }
    }
    true
}

pub fn live_overlay_notice(notice: Notice) {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.notice = Some(notice);
}

pub fn live_overlay_fallback(text: String, reason: FallbackReason) {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.mode = OverlayMode::TranscriptFallback;
    g.fallback_text = text;
    g.fallback_reason = Some(reason);
    g.capture_ready = false;
    g.target_levels = [0.0; WAVE_BARS];
    g.notice = None;
}

pub fn live_overlay_dismiss_fallback() {
    let preview_off = {
        let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
        let was_fallback_mode = g.mode == OverlayMode::TranscriptFallback;
        let was_fallback_preview = g.preview == FlowBarPreviewMode::Fallback;
        if was_fallback_mode || was_fallback_preview {
            g.mode = OverlayMode::Hidden;
            g.fallback_text.clear();
            g.fallback_reason = None;
            if was_fallback_preview {
                g.preview = FlowBarPreviewMode::Off;
            }
        }
        g.preview == FlowBarPreviewMode::Off
    };
    #[cfg(windows)]
    if preview_off && super::bridge::overlay_style_is_hidden() {
        VIEWPORT_OPEN.store(false, Ordering::SeqCst);
        super::flow_bar_win::set_visible_and_notify(false);
    }
    #[cfg(not(windows))]
    let _ = preview_off;
}

pub fn live_stream_text(committed: String, tentative: String) {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.committed_text = committed;
    g.tentative_text = tentative;
}

pub fn live_stream_phase(phase: StreamPhase, kind: Option<StreamWorkKind>) {
    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
    g.stream_phase = Some(phase);
    g.stream_work_kind = kind;
}

pub fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("wispr_flow_bar_overlay")
}

pub fn show_flow_bar(
    ctx: &egui::Context,
    state: &FlowBarState,
    style: OverlayStyle,
    position: OverlayPosition,
    hotkey_label: &str,
    focused_app: Option<&FocusedAppInfo>,
    focused_app_icon: Option<&TextureHandle>,
) {
    #[cfg(windows)]
    {
        let _ = (ctx, focused_app, focused_app_icon);
        let hk = hotkey_label
            .replace("_left", "")
            .replace("_right", "")
            .replace('_', " ")
            .to_uppercase();

        let (should_show, changed) = {
            let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
            let preview_changed = g.last_synced_preview != Some(state.preview);
            if preview_changed {
                g.preview = state.preview;
                g.last_synced_preview = Some(state.preview);
            }
            let eff_should_show = g.preview != FlowBarPreviewMode::Off
                || g.mode == OverlayMode::TranscriptFallback
                || style != OverlayStyle::None;
            let dirty = preview_changed || g.position != position || g.hotkey != hk;
            g.position = position;
            g.hotkey = hk;
            (eff_should_show, dirty)
        };
        let was_open = VIEWPORT_OPEN.swap(should_show, Ordering::SeqCst);
        if should_show != was_open || (should_show && changed) {
            super::flow_bar_win::set_visible_and_notify(should_show);
        }
        return;
    }

    #[cfg(not(windows))]
    {
    let hk = hotkey_label
        .replace("_left", "")
        .replace("_right", "")
        .replace('_', " ")
        .to_uppercase();
    let app_name = focused_app
        .map(|a| a.name.clone())
        .filter(|n| !n.trim().is_empty());
    let app_icon = focused_app_icon.cloned();

    // Sync UI-side settings/preview/focused-app into the shared live snapshot
    // while keeping backend-owned mode/levels untouched when preview is Off.
    let (should_show, eff_mode_for_win) = {
        let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
        if g.last_synced_preview != Some(state.preview) {
            g.preview = state.preview;
            g.last_synced_preview = Some(state.preview);
        }
        g.position = position;
        g.hotkey = hk;
        g.app_name = app_name;
        g.app_icon = app_icon;
        let show = g.preview != FlowBarPreviewMode::Off
            || g.mode == OverlayMode::TranscriptFallback
            || style != OverlayStyle::None;
        (show, effective_mode(&g).0)
    };
    if !should_show {
        if VIEWPORT_OPEN.swap(false, Ordering::SeqCst) {
            VIEWPORT_GEN.fetch_add(1, Ordering::SeqCst);
            ctx.send_viewport_cmd_to(viewport_id(), ViewportCommand::Visible(false));
            ctx.send_viewport_cmd_to(viewport_id(), ViewportCommand::Close);
            hide_pill_window_native();
        }
        return;
    }

    let just_opened = !VIEWPORT_OPEN.swap(true, Ordering::SeqCst);
    let cur_gen = VIEWPORT_GEN.load(Ordering::SeqCst);
    if just_opened {
        ctx.send_viewport_cmd_to(viewport_id(), ViewportCommand::Visible(true));
        show_pill_window_native(cur_gen);
    }

    let is_live_init = matches!(eff_mode_for_win, OverlayMode::Streaming | OverlayMode::LiveNotice);
    let init_win_size = if is_live_init {
        egui::vec2(420.0, 134.0)
    } else if matches!(eff_mode_for_win, OverlayMode::Notice) {
        egui::vec2(300.0, 60.0)
    } else {
        egui::vec2(280.0, 78.0)
    };

    let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::vec2(1920.0, 1080.0));
    let x = (monitor.x - init_win_size.x) * 0.5;
    let y = match position {
        OverlayPosition::Top => 6.0,
        OverlayPosition::Bottom => (monitor.y - init_win_size.y - 48.0).max(20.0),
    };

    let builder = ViewportBuilder::default()
        .with_title("Flow Status Indicator")
        .with_inner_size(init_win_size)
        .with_position(Pos2::new(x, y))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_active(false)
        .with_taskbar(false)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_close_button(false)
        .with_mouse_passthrough(false);

    ctx.show_viewport_deferred(viewport_id(), builder, move |ctx, _class| {
        // Read live state every repaint so deferred-viewport timer frames can NEVER
        // render stale Recording/Transcribing UI after OverlayHide.
        let snap = live_overlay().lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (eff_mode, is_instruct, demo_live, demo_notice) = effective_mode(&snap);
        let position = snap.position;
        let ready = snap.capture_ready || snap.preview != FlowBarPreviewMode::Off;
        let levels = snap.target_levels;
        let committed = if demo_live {
            "Send the updated roadmap to Alex before ".to_string()
        } else {
            snap.committed_text
        };
        let tentative = if demo_live {
            "Friday afternoon.".to_string()
        } else {
            snap.tentative_text
        };
        let phase = snap.stream_phase;
        let work_kind = snap.stream_work_kind;
        let notice = snap.notice;
        let hk = snap.hotkey;
        let app_name = snap.app_name;
        let app_icon = snap.app_icon;

        let is_live = matches!(eff_mode, OverlayMode::Streaming | OverlayMode::LiveNotice);
        let win_size = if is_live {
            egui::vec2(420.0, 134.0)
        } else if matches!(eff_mode, OverlayMode::Notice) {
            egui::vec2(300.0, 60.0)
        } else {
            egui::vec2(280.0, 78.0)
        };
        let wx = (monitor.x - win_size.x) * 0.5;
        let wy = match position {
            OverlayPosition::Top => 6.0,
            OverlayPosition::Bottom => (monitor.y - win_size.y - 48.0).max(20.0),
        };

        // Low-overhead poll while idle so hover stays responsive without starving the UI thread.
        if eff_mode == OverlayMode::Resting {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // Only send Win32 resize/reposition commands when geometry or open generation changes.
        {
            use std::cell::Cell;
            thread_local! {
                static LAST_GEOM: Cell<Option<(u64, i32, i32, i32, i32)>> = const { Cell::new(None) };
            }
            let geom = (cur_gen, win_size.x.round() as i32, win_size.y.round() as i32, wx.round() as i32, wy.round() as i32);
            if LAST_GEOM.with(|g| g.get() != Some(geom)) {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(win_size));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(wx, wy)));
                LAST_GEOM.with(|g| g.set(Some(geom)));
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let t = ui.input(|i| i.time);
                let full = ui.max_rect();
                let is_card = matches!(
                    eff_mode,
                    OverlayMode::Recording | OverlayMode::Transcribing | OverlayMode::Processing
                );
                let mut is_hovered = ui.rect_contains_pointer(full);
                if matches!(eff_mode, OverlayMode::Resting | OverlayMode::Recording) {
                    // Use live screen cursor against the exact rendered region so hover
                    // expands/reveals reliably and always exits cleanly under SetWindowRgn.
                    let hover_id = egui::Id::new("flow_bar_os_hovered");
                    let was_hovered = ctx.data(|d| d.get_temp::<bool>(hover_id)).unwrap_or(false);
                    let (pw, ph) = match eff_mode {
                        OverlayMode::Resting if was_hovered => (238.0, 34.0),
                        OverlayMode::Resting => (44.0, 10.0),
                        _ => (256.0, 66.0),
                    };
                    let py = match position {
                        OverlayPosition::Top => full.top() + 6.0,
                        OverlayPosition::Bottom => full.bottom() - ph - 6.0,
                    };
                    let probe_rect = Rect::from_min_size(Pos2::new(full.center().x - pw * 0.5, py), egui::vec2(pw, ph));
                    if let Some(os_hov) = os_cursor_in_pill_rect(probe_rect, ctx.pixels_per_point(), cur_gen) {
                        is_hovered = os_hov;
                    }
                    ctx.data_mut(|d| d.insert_temp(hover_id, is_hovered));
                }

                let resting_fill = Color32::from_rgb(0x0a, 0x0b, 0x0e);
                let pill_fill = Color32::from_rgb(0x16, 0x18, 0x1e);
                let card_fill = Color32::from_rgb(0x06, 0x07, 0x0a);
                let resting_rim = Color32::from_rgb(0x74, 0x76, 0x7d);
                let show_app_chip = false;
                let chip_sz = 28.0;
                let chip_gap = 5.0;

                let (pill_w, pill_h) = match eff_mode {
                    OverlayMode::Resting if !is_hovered => (44.0, 10.0),
                    OverlayMode::Resting => (238.0, 34.0),
                    OverlayMode::Recording | OverlayMode::Transcribing | OverlayMode::Processing => (256.0, 66.0),
                    OverlayMode::Notice => (268.0, 40.0),
                    OverlayMode::Streaming | OverlayMode::LiveNotice => (392.0, 38.0),
                    _ => (256.0, 66.0),
                };

                let pill_radius = if is_card { 16.0 } else { pill_h * 0.5 };
                let total_w = if show_app_chip {
                    pill_w + chip_gap + chip_sz
                } else {
                    pill_w
                };
                let start_x = full.center().x - total_w * 0.5;
                let pill_y = match position {
                    OverlayPosition::Top => full.top() + 6.0,
                    OverlayPosition::Bottom => full.bottom() - pill_h - 6.0,
                };
                let pill_rect = Rect::from_min_size(Pos2::new(start_x, pill_y), egui::vec2(pill_w, pill_h));
                let chip_rect = show_app_chip.then(|| {
                    Rect::from_min_size(
                        Pos2::new(pill_rect.right() + chip_gap, pill_rect.center().y - chip_sz * 0.5),
                        egui::vec2(chip_sz, chip_sz),
                    )
                });

                // Live streaming transcript panel above/below pill
                let mut live_card_rect: Option<Rect> = None;
                if is_live && (!committed.is_empty() || !tentative.is_empty() || notice.is_some()) {
                    let card_rect = match position {
                        OverlayPosition::Top => Rect::from_min_max(
                            Pos2::new(pill_rect.left(), pill_rect.bottom() + 6.0),
                            Pos2::new(pill_rect.right(), full.bottom() - 4.0),
                        ),
                        OverlayPosition::Bottom => Rect::from_min_max(
                            Pos2::new(pill_rect.left(), full.top() + 4.0),
                            Pos2::new(pill_rect.right(), pill_rect.top() - 6.0),
                        ),
                    };
                    live_card_rect = Some(card_rect);
                    let painter = ui.painter();
                    painter.rect(
                        card_rect,
                        CornerRadius::same(14),
                        Color32::from_rgba_unmultiplied(0x14, 0x14, 0x14, 242),
                        Stroke::new(1.0, VAST_900),
                        StrokeKind::Inside,
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(card_rect.shrink(12.0)));
                    child.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if let Some(ref n) = notice {
                            let col = if n.level == NoticeLevel::Error { RED_450 } else { GLOW_300 };
                            ui.label(
                                egui::RichText::new(notice_title(n.code))
                                    .size(12.5)
                                    .strong()
                                    .color(col),
                            );
                        } else {
                            if !committed.is_empty() {
                                ui.label(egui::RichText::new(&committed).size(13.0).color(PURE_WHITE));
                            }
                            if !tentative.is_empty() {
                                ui.label(
                                    egui::RichText::new(&tentative)
                                        .size(13.0)
                                        .italics()
                                        .color(DAWN_500.gamma_multiply(0.88)),
                                );
                            }
                        }
                    });
                }

                let painter = ui.painter();
                match eff_mode {
                    OverlayMode::Resting if !is_hovered => {
                        // Exact minimal Wispr Flow resting pill (`44×10`, thin crisp rim, no icon or badge)
                        painter.rect_filled(pill_rect, CornerRadius::same(255), resting_fill);
                        painter.rect_stroke(
                            pill_rect.shrink(0.5),
                            CornerRadius::same(255),
                            Stroke::new(1.0, resting_rim),
                            StrokeKind::Inside,
                        );
                    }
                    OverlayMode::Resting => {
                        // Compact hover pill: crisp Mic, target app name, dark hotkey badge, app icon + dot
                        painter.rect_filled(pill_rect, CornerRadius::same(255), pill_fill);
                        painter.rect_stroke(
                            pill_rect.shrink(0.5),
                            CornerRadius::same(255),
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 148, 255, 130)),
                            StrokeKind::Inside,
                        );
                        icons::paint(
                            painter,
                            Pos2::new(pill_rect.left() + 18.0, pill_rect.center().y),
                            15.5,
                            Icon::Mic,
                            PURE_WHITE,
                            1.65,
                        );
                        let icon_c = Pos2::new(pill_rect.right() - 18.0, pill_rect.center().y);
                        paint_app_icon_slot(painter, icon_c, 18.0, app_icon.as_ref(), true);

                        let hk_font = FontId::monospace(9.0);
                        let hk_g = painter.layout_no_wrap(hk.clone(), hk_font.clone(), PURE_WHITE);
                        let hk_w = hk_g.size().x + 11.0;
                        let hk_r = Rect::from_min_size(
                            Pos2::new(icon_c.x - 16.0 - hk_w, pill_rect.center().y - 9.0),
                            egui::vec2(hk_w, 18.0),
                        );
                        painter.rect(
                            hk_r,
                            CornerRadius::same(5),
                            Color32::from_rgb(0x3a, 0x3a, 0x3f),
                            Stroke::new(1.0, Color32::from_rgb(0x52, 0x52, 0x59)),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            hk_r.center(),
                            Align2::CENTER_CENTER,
                            &hk,
                            hk_font,
                            Color32::from_rgb(0xd4, 0xd4, 0xd8),
                        );

                        let label_left = pill_rect.left() + 33.0;
                        let label_right = (hk_r.left() - 8.0).max(label_left + 20.0);
                        let max_label_w = label_right - label_left;
                        let label_font = FontId::proportional(12.0);
                        let raw_title = app_name.as_deref().unwrap_or("Dictate");
                        let title = truncate_to_width(painter, raw_title, &label_font, max_label_w);
                        painter.text(
                            Pos2::new(label_left, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            title,
                            label_font,
                            PURE_WHITE,
                        );
                    }
                    OverlayMode::Transcribing | OverlayMode::Processing => {
                        paint_spokenly_card_bg(painter, pill_rect, pill_radius, card_fill, false);
                        paint_glitter_comet_border(painter, pill_rect, pill_radius, t, CometStyle::RainbowFast);
                        let status = if eff_mode == OverlayMode::Processing {
                            "Polishing..."
                        } else {
                            "Transcribing..."
                        };
                        let pulse = 0.58 + 0.34 * ((t * 4.2).sin() * 0.5 + 0.5) as f32;
                        paint_card_header(
                            painter,
                            pill_rect,
                            app_name.as_deref().unwrap_or("Saystroke"),
                            app_icon.as_ref(),
                            Some((status, Color32::from_rgba_unmultiplied(0xd8, 0xdc, 0xee, (pulse * 255.0).round() as u8))),
                        );
                        let wave_rect = Rect::from_min_max(
                            Pos2::new(pill_rect.left() + 14.0, pill_rect.bottom() - 29.0),
                            Pos2::new(pill_rect.right() - 14.0, pill_rect.bottom() - 9.0),
                        );
                        paint_loading_wave_bars(painter, wave_rect, t);
                        ctx.request_repaint_after(Duration::from_millis(20));
                    }
                    OverlayMode::Notice | OverlayMode::LiveNotice => {
                        let (accent, title) = if demo_notice {
                            (GLOW_300, "Post-Processing Failed")
                        } else if let Some(ref n) = notice {
                            let c = if n.level == NoticeLevel::Error { RED_450 } else { GLOW_300 };
                            (c, notice_title(n.code))
                        } else {
                            (GLOW_300, "Notice")
                        };
                        paint_flow_pill_bg(painter, pill_rect, accent, card_fill);
                        painter.circle_filled(Pos2::new(pill_rect.left() + 18.0, pill_rect.center().y), 4.5, accent);
                        painter.text(
                            Pos2::new(pill_rect.left() + 30.0, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::proportional(12.0),
                            PURE_WHITE,
                        );
                    }
                    OverlayMode::TranscriptFallback => {
                        paint_flow_pill_bg(painter, pill_rect, FATHOM_500, card_fill);
                        painter.text(
                            pill_rect.center(),
                            Align2::CENTER_CENTER,
                            "Transcript ready",
                            FontId::proportional(12.0),
                            PURE_WHITE,
                        );
                    }
                    OverlayMode::Streaming if phase == Some(StreamPhase::Working) => {
                        paint_rainbow_pill(painter, pill_rect, t, 1.5);
                        paint_spinner(
                            painter,
                            Pos2::new(pill_rect.left() + 24.0, pill_rect.center().y),
                            6.8,
                            t,
                            SIGNAL_500,
                        );
                        let label = match work_kind {
                            Some(StreamWorkKind::Polishing) => "Polishing...",
                            _ => "Transcribing...",
                        };
                        painter.text(
                            Pos2::new(pill_rect.left() + 42.0, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.0),
                            PURE_WHITE,
                        );
                        ctx.request_repaint_after(Duration::from_millis(20));
                    }
                    OverlayMode::Streaming => {
                        // Live streaming bar keeps inline controls alongside transcript card
                        let border = if is_instruct { SIGNAL_500 } else { VAST_900 };
                        let wave_col = if is_instruct { SIGNAL_500 } else { PURE_WHITE };
                        paint_flow_pill_bg(painter, pill_rect, border, card_fill);
                        let cc = Pos2::new(pill_rect.left() + 19.0, pill_rect.center().y);
                        painter.circle_filled(cc, 10.0, Color32::from_rgb(0x30, 0x30, 0x35));
                        let xs = Stroke::new(1.4, Color32::from_rgb(0xd4, 0xd4, 0xdc));
                        painter.line_segment([cc + egui::vec2(-3.0, -3.0), cc + egui::vec2(3.0, 3.0)], xs);
                        painter.line_segment([cc + egui::vec2(3.0, -3.0), cc + egui::vec2(-3.0, 3.0)], xs);
                        let wave_rect = Rect::from_center_size(
                            Pos2::new(pill_rect.center().x, pill_rect.center().y),
                            egui::vec2((pill_w - 86.0).max(60.0), 22.0),
                        );
                        paint_waveform(painter, wave_rect, &levels, t, ready, wave_col);
                        let sc = Pos2::new(pill_rect.right() - 19.0, pill_rect.center().y);
                        painter.circle_filled(sc, 10.0, if is_instruct { SIGNAL_500 } else { RED_450 });
                        painter.rect_filled(
                            Rect::from_center_size(sc, egui::vec2(7.0, 7.0)),
                            CornerRadius::same(2),
                            if is_instruct { PURE_BLACK } else { PURE_WHITE },
                        );
                        ctx.request_repaint_after(Duration::from_millis(20));
                    }
                    _ => {
                        // Spokenly-matched 256×66 recording card with spring-physics 30-bar FFT sync
                        // and deep jewel-tone comet glow border (zero white outline).
                        paint_spokenly_card_bg(painter, pill_rect, pill_radius, card_fill, is_instruct);
                        paint_glitter_comet_border(
                            painter,
                            pill_rect,
                            pill_radius,
                            t,
                            if is_instruct {
                                CometStyle::Instruct
                            } else {
                                CometStyle::Iridescent
                            },
                        );
                        paint_card_header(
                            painter,
                            pill_rect,
                            app_name.as_deref().unwrap_or("Listening"),
                            app_icon.as_ref(),
                            if is_hovered { Some(("", PURE_WHITE)) } else { None },
                        );
                        if is_hovered {
                            let hy = pill_rect.top() + 20.0;
                            let sc = Pos2::new(pill_rect.right() - 20.0, hy);
                            let cc = Pos2::new(pill_rect.right() - 44.0, hy);
                            painter.circle_filled(cc, 9.0, Color32::from_rgb(0x2d, 0x2d, 0x33));
                            let xs = Stroke::new(1.3, Color32::from_rgb(0xd4, 0xd4, 0xdc));
                            painter.line_segment([cc + egui::vec2(-2.8, -2.8), cc + egui::vec2(2.8, 2.8)], xs);
                            painter.line_segment([cc + egui::vec2(2.8, -2.8), cc + egui::vec2(-2.8, 2.8)], xs);
                            painter.circle_filled(sc, 9.0, if is_instruct { SIGNAL_500 } else { RED_450 });
                            painter.rect_filled(
                                Rect::from_center_size(sc, egui::vec2(6.0, 6.0)),
                                CornerRadius::same(1),
                                if is_instruct { PURE_BLACK } else { PURE_WHITE },
                            );
                        }
                        let spring_id = egui::Id::new("flow_bar_spring_state");
                        let mut spring = ctx
                            .data(|d| d.get_temp::<BarSpringState>(spring_id))
                            .unwrap_or_default();
                        step_spring_bars(&mut spring, &levels, t, ready);
                        ctx.data_mut(|d| d.insert_temp(spring_id, spring));

                        let wave_rect = Rect::from_min_max(
                            Pos2::new(pill_rect.left() + 14.0, pill_rect.bottom() - 29.0),
                            Pos2::new(pill_rect.right() - 14.0, pill_rect.bottom() - 9.0),
                        );
                        paint_spring_bars(painter, wave_rect, &spring.heights, is_instruct);
                        ctx.request_repaint_after(Duration::from_millis(20));
                    }
                }

                // Companion target-app circular badge (only on compact unhovered Resting pill)
                if let Some(cr) = chip_rect {
                    painter.rect(
                        cr,
                        CornerRadius::same(255),
                        pill_fill,
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)),
                        StrokeKind::Inside,
                    );
                    paint_app_icon_slot(painter, cr.center(), 16.0, app_icon.as_ref(), false);
                    let dot_c = Pos2::new(cr.right() - 6.5, cr.top() + 6.5);
                    painter.circle_filled(dot_c, 3.8, pill_fill);
                    painter.circle_filled(dot_c, 2.5, FATHOM_500);
                }

                // Clip the native OS window tightly to the rounded card/pill plus optional live card or app chip
                // so Windows never shows a black rectangular box behind the Flow Bar.
                let extra_rgn = live_card_rect.or(chip_rect);
                apply_pill_window_region(
                    pill_rect,
                    pill_radius,
                    extra_rgn,
                    live_card_rect.is_some(),
                    ctx.pixels_per_point(),
                    cur_gen,
                );

                // Interactions: distinct Cancel (×) vs Stop & Transcribe (■) hit areas
                let is_stream_rec = eff_mode == OverlayMode::Streaming && phase != Some(StreamPhase::Working);
                let is_card_rec = matches!(eff_mode, OverlayMode::Recording) && is_hovered;
                if is_stream_rec {
                    let cancel_rect = Rect::from_center_size(
                        Pos2::new(pill_rect.left() + 19.0, pill_rect.center().y),
                        egui::vec2(26.0, 26.0),
                    );
                    let stop_rect = Rect::from_center_size(
                        Pos2::new(pill_rect.right() - 19.0, pill_rect.center().y),
                        egui::vec2(26.0, 26.0),
                    );
                    if ui.interact(cancel_rect, egui::Id::new("flow_bar_cancel"), egui::Sense::click()).clicked() {
                        bridge::cancel_operation();
                    }
                    if ui.interact(stop_rect, egui::Id::new("flow_bar_stop"), egui::Sense::click()).clicked() {
                        bridge::toggle_dictation();
                    }
                } else if is_card_rec {
                    let hy = pill_rect.top() + 20.0;
                    let cancel_rect = Rect::from_center_size(Pos2::new(pill_rect.right() - 44.0, hy), egui::vec2(22.0, 22.0));
                    let stop_rect = Rect::from_center_size(Pos2::new(pill_rect.right() - 20.0, hy), egui::vec2(22.0, 22.0));
                    if ui.interact(cancel_rect, egui::Id::new("flow_bar_cancel"), egui::Sense::click()).clicked() {
                        bridge::cancel_operation();
                    }
                    if ui.interact(stop_rect, egui::Id::new("flow_bar_stop"), egui::Sense::click()).clicked() {
                        bridge::toggle_dictation();
                    }
                } else {
                    let click = ui.interact(pill_rect, egui::Id::new("flow_bar_click"), egui::Sense::click());
                    if click.clicked() {
                        match eff_mode {
                            OverlayMode::Resting => bridge::toggle_dictation(),
                            OverlayMode::Notice | OverlayMode::LiveNotice => bridge::show_hub(),
                            _ => bridge::cancel_operation(),
                        }
                    }
                }
                if let Some(cr) = chip_rect {
                    let chip_resp = ui.interact(cr, egui::Id::new("flow_bar_app_chip"), egui::Sense::click());
                    if chip_resp.clicked() {
                        bridge::show_hub();
                    }
                }
            });
    });
    }
}

#[cfg(not(windows))]
fn paint_spokenly_card_bg(painter: &egui::Painter, rect: Rect, radius: f32, fill: Color32, is_instruct: bool) {
    let r = CornerRadius::same(radius.round() as u8);
    painter.rect_filled(rect, r, fill);
    // Keep the obsidian card interior seamlessly dark; let the rounded glow border carry the rim light.
    let _ = is_instruct;
}

#[cfg(not(windows))]
fn rounded_rect_loop(rect: Rect, radius: f32, segs: usize) -> Vec<Pos2> {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0_f32, std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    let mut pts = Vec::with_capacity(4 * (segs + 1));
    for (c, a0, a1) in corners {
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let ang = a0 + (a1 - a0) * t;
            pts.push(Pos2::new(c.x + r * ang.cos(), c.y + r * ang.sin()));
        }
    }
    pts
}

pub(crate) fn effective_mode(snap: &LiveOverlaySnapshot) -> (OverlayMode, bool, bool, bool) {
    match snap.preview {
        FlowBarPreviewMode::Off => {
            let m = if matches!(snap.mode, OverlayMode::Hidden) {
                OverlayMode::Resting
            } else {
                snap.mode
            };
            (m, false, false, false)
        }
        FlowBarPreviewMode::Resting => (OverlayMode::Resting, false, false, false),
        FlowBarPreviewMode::Recording => (OverlayMode::Recording, false, false, false),
        FlowBarPreviewMode::Rainbow => (OverlayMode::Processing, false, false, false),
        FlowBarPreviewMode::Instruct => (OverlayMode::Recording, true, false, false),
        FlowBarPreviewMode::Live => (OverlayMode::Streaming, false, true, false),
        FlowBarPreviewMode::Notice => (OverlayMode::Notice, false, false, true),
        FlowBarPreviewMode::Fallback => (OverlayMode::TranscriptFallback, false, false, false),
    }
}

#[cfg(not(windows))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CometStyle {
    Iridescent,
    Instruct,
    RainbowFast,
}

#[cfg(not(windows))]
fn sample_iridescent_color(t: f32, style: CometStyle) -> Color32 {
    // Rich deep jewel tones — no chalky white/pastel outline on dark obsidian cards.
    let stops: [Color32; 6] = match style {
        CometStyle::Iridescent => [
            Color32::from_rgb(0x1d, 0x4e, 0xd8), // deep sapphire
            Color32::from_rgb(0x3b, 0x82, 0xf6), // cobalt
            Color32::from_rgb(0x63, 0x66, 0xf1), // indigo
            Color32::from_rgb(0x93, 0x33, 0xea), // deep violet
            Color32::from_rgb(0x02, 0x84, 0xc7), // deep cyan
            Color32::from_rgb(0x1d, 0x4e, 0xd8),
        ],
        CometStyle::Instruct => [
            Color32::from_rgb(0x9d, 0x17, 0x4d), // deep rose
            Color32::from_rgb(0xdb, 0x27, 0x77), // pink
            Color32::from_rgb(0x93, 0x33, 0xea), // violet
            Color32::from_rgb(0xea, 0x58, 0x0c), // amber-coral
            Color32::from_rgb(0xc0, 0x26, 0xd3), // magenta
            Color32::from_rgb(0x9d, 0x17, 0x4d),
        ],
        CometStyle::RainbowFast => [
            Color32::from_rgb(0x25, 0x63, 0xeb), // blue
            Color32::from_rgb(0x7c, 0x3a, 0xed), // violet
            Color32::from_rgb(0xdb, 0x27, 0x77), // magenta
            Color32::from_rgb(0xea, 0x58, 0x0c), // amber-orange
            Color32::from_rgb(0x08, 0x91, 0xb2), // cyan-teal
            Color32::from_rgb(0x25, 0x63, 0xeb),
        ],
    };
    let n = stops.len() - 1;
    let scaled = t.rem_euclid(1.0) * n as f32;
    let i0 = (scaled.floor() as usize).min(n - 1);
    mix_color(stops[i0], stops[i0 + 1], scaled.fract())
}

/// Spokenly-style deep obsidian comet border: ultra-subtle dark-slate base rim
/// (zero white outline), smooth premultiplied inner bloom halo, and drifting
/// jewel-tone rainbow shimmer around the rounded card edge.
#[cfg(not(windows))]
fn paint_glitter_comet_border(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    time_s: f64,
    style: CometStyle,
) {
    let (period_s, border_w, halo_w, halo_alpha) = match style {
        CometStyle::Iridescent => (3.0_f32, 1.0_f32, 10.5_f32, 76.0_f32),
        CometStyle::Instruct => (2.4_f32, 1.0_f32, 10.5_f32, 80.0_f32),
        CometStyle::RainbowFast => (1.25_f32, 1.15_f32, 11.0_f32, 92.0_f32),
    };

    let stroke_rect = rect.shrink(0.5);
    let stroke_r = (radius - 0.5).max(0.0);
    let outer = rounded_rect_loop(stroke_rect, stroke_r, 14);
    let inner = rounded_rect_loop(stroke_rect.shrink(border_w), (stroke_r - border_w).max(0.0), 14);
    let halo_in = rounded_rect_loop(
        stroke_rect.shrink(border_w + halo_w),
        (stroke_r - border_w - halo_w).max(0.0),
        14,
    );

    let center = stroke_rect.center();
    let spin = ((time_s as f32) * (std::f32::consts::TAU / period_s)) % std::f32::consts::TAU;
    // Dark obsidian-slate resting edge — invisible white outline against the card.
    let base_rim = Color32::from_rgb(0x16, 0x1b, 0x28);

    let sample_at = |p: Pos2| -> (Color32, f32) {
        let dx = (p.x - center.x) / (stroke_rect.width() * 0.5).max(1.0);
        let dy = (p.y - center.y) / (stroke_rect.height() * 0.5).max(1.0);
        let ang = dy.atan2(dx);
        let rel = (ang - spin).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        let comet = if rel < 0.72 {
            (rel / 0.72).powf(2.2)
        } else {
            ((1.0 - rel) / 0.28).powf(1.6)
        };
        // Subtle saturated jewel-tone shimmer pulses (never mixed with PURE_WHITE).
        let shimmer = ((ang * 5.0 - time_s as f32 * 2.4).cos() * 0.5 + 0.5).powf(10.0) * 0.28;
        let intensity = (comet + shimmer).clamp(0.0, 1.0);
        let hue_t = (rel * 0.95 + (time_s as f32) * 0.16).rem_euclid(1.0);
        (sample_iridescent_color(hue_t, style), intensity)
    };

    // Layer 1: soft diffused inner glass bloom halo (premultiplied alpha fade to 0)
    let mut halo_mesh = egui::Mesh::default();
    for i in 0..inner.len() {
        let (col, intensity) = sample_at(inner[i]);
        let a = (halo_alpha * intensity).round() as u8;
        let c_edge = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a);
        let c_zero = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 0);
        halo_mesh.colored_vertex(inner[i], c_edge);
        halo_mesh.colored_vertex(halo_in[i], c_zero);
    }
    for i in 0..inner.len() {
        let next = (i + 1) % inner.len();
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = (next * 2) as u32;
        let d = c + 1;
        halo_mesh.add_triangle(a, c, b);
        halo_mesh.add_triangle(b, c, d);
    }
    painter.add(halo_mesh);

    // Layer 2: thin 1px dark-slate rim blooming smoothly into saturated comet color
    let mut rim_mesh = egui::Mesh::default();
    for i in 0..outer.len() {
        let (col, intensity) = sample_at(outer[i]);
        let edge_col = mix_color(base_rim, col, intensity);
        rim_mesh.colored_vertex(outer[i], edge_col);
        rim_mesh.colored_vertex(inner[i], edge_col);
    }
    for i in 0..outer.len() {
        let next = (i + 1) % outer.len();
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = (next * 2) as u32;
        let d = c + 1;
        rim_mesh.add_triangle(a, c, b);
        rim_mesh.add_triangle(b, c, d);
    }
    painter.add(rim_mesh);
}

#[cfg(not(windows))]
fn paint_card_header(
    painter: &egui::Painter,
    card: Rect,
    app_name: &str,
    icon: Option<&TextureHandle>,
    right_override: Option<(&str, Color32)>,
) {
    let cy = card.top() + 20.0;
    let icon_c = Pos2::new(card.left() + 22.0, cy);
    paint_app_icon_slot(painter, icon_c, 18.0, icon, false);

    let brand_col = Color32::from_rgba_unmultiplied(255, 255, 255, 108);
    let right_limit = match right_override {
        Some(("", _)) => card.right() - 62.0,
        Some((label, col)) => {
            let status_font = FontId::proportional(11.0);
            let g = painter.text(
                Pos2::new(card.right() - 14.0, cy),
                Align2::RIGHT_CENTER,
                label,
                status_font,
                col,
            );
            g.left() - 10.0
        }
        None => {
            let brand_font = FontId::proportional(11.0);
            let brand_g = painter.text(
                Pos2::new(card.right() - 14.0, cy),
                Align2::RIGHT_CENTER,
                "Saystroke",
                brand_font,
                brand_col,
            );
            // Tiny 5-bar Saystroke waveform logo mark just left of "Saystroke"
            let mark_right = brand_g.left() - 6.0;
            for (i, h) in [4.0_f32, 7.5, 10.5, 6.5, 4.0].iter().enumerate() {
                let x = mark_right - (4 - i) as f32 * 3.0 - 1.0;
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(x, cy), egui::vec2(1.5, *h)),
                    CornerRadius::same(255),
                    brand_col,
                );
            }
            mark_right - 20.0
        }
    };

    let name_left = card.left() + 38.0;
    let max_w = (right_limit - name_left).max(32.0);
    let name_font = FontId::proportional(13.0);
    let label = truncate_to_width(painter, app_name, &name_font, max_w);
    painter.text(
        Pos2::new(name_left, cy),
        Align2::LEFT_CENTER,
        label,
        name_font,
        Color32::from_rgba_unmultiplied(255, 255, 255, 232),
    );
}

/// Exact Spokenly 2nd-order underdamped harmonic spring physics (`T = 0.3s`, `ζ = 0.6`,
/// `dt` clamped ≤ 33.3 ms) driving all 30 FFT spectrum bars at 60 FPS.
#[cfg(not(windows))]
fn step_spring_bars(spring: &mut BarSpringState, targets: &[f32; WAVE_BARS], time_s: f64, ready: bool) {
    let dt = if spring.last_time < 0.0 {
        1.0 / 60.0
    } else {
        (time_s - spring.last_time).clamp(0.0, 1.0 / 30.0) as f32
    };
    spring.last_time = time_s;

    let omega = std::f32::consts::TAU / SPRING_PERIOD;
    let stiffness = omega * omega;
    let damping = 2.0 * SPRING_DAMPING * omega;
    let avg_energy = targets.iter().copied().sum::<f32>() / WAVE_BARS as f32;

    for i in 0..WAVE_BARS {
        let u = i as f32 / (WAVE_BARS as f32 - 1.0);
        // Gentle breathing pulse only when room audio is nearly silent (so preview & pauses feel alive)
        let lvl = if ready && avg_energy < 0.025 {
            let center_bias = 1.0 - ((u - 0.5).abs() * 1.9).clamp(0.0, 1.0);
            let wave = ((time_s as f32 * 4.0 - u * 5.8).sin() * 0.5 + 0.5).powf(2.4);
            (wave * center_bias * center_bias * 0.34).max(targets[i])
        } else {
            targets[i]
        };
        let target_h = (BAR_MIN_H + (BAR_MAX_H - BAR_MIN_H) * lvl).clamp(BAR_MIN_H, BAR_MAX_H);
        let err = target_h - spring.heights[i];
        if err.abs() < 0.05 && spring.vels[i].abs() < 0.05 {
            spring.heights[i] = target_h;
            spring.vels[i] = 0.0;
        } else {
            spring.vels[i] += (stiffness * err - damping * spring.vels[i]) * dt;
            spring.heights[i] = (spring.heights[i] + spring.vels[i] * dt).clamp(BAR_MIN_H, BAR_MAX_H);
        }
    }
}

/// Spokenly-matched 30-bar pill waveform (`4px` min-height rounded capsules across `228px`).
#[cfg(not(windows))]
fn paint_spring_bars(painter: &egui::Painter, rect: Rect, heights: &[f32; WAVE_BARS], is_instruct: bool) {
    let bar_w = 4.0_f32;
    let step = (rect.width() - bar_w) / (WAVE_BARS as f32 - 1.0);
    let cy = rect.center().y.round();
    let dim_col = Color32::from_rgba_unmultiplied(255, 255, 255, 108);
    let lit_col = if is_instruct {
        SIGNAL_500
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 232)
    };
    for i in 0..WAVE_BARS {
        let h = heights[i].clamp(BAR_MIN_H, rect.height().max(BAR_MIN_H));
        let energy = ((h - BAR_MIN_H) / (BAR_MAX_H - BAR_MIN_H)).clamp(0.0, 1.0);
        let x = rect.left() + i as f32 * step;
        let bar_r = Rect::from_center_size(Pos2::new(x + bar_w * 0.5, cy), egui::vec2(bar_w, h));
        painter.rect_filled(bar_r, CornerRadius::same(255), mix_color(dim_col, lit_col, energy));
    }
}

/// Smooth full-width traveling shimmer wave across all 30 bars.
#[cfg(not(windows))]
fn paint_loading_wave_bars(painter: &egui::Painter, rect: Rect, time_s: f64) {
    let t = time_s as f32;
    let bar_w = 3.2_f32;
    let max_h = (BAR_MIN_H + (BAR_MAX_H - BAR_MIN_H) * 0.78).max(BAR_MIN_H + 2.0);
    let step = (rect.width() - bar_w) / (WAVE_BARS as f32 - 1.0);
    let cy = rect.center().y.round();
    let dim_col = Color32::from_rgba_unmultiplied(255, 255, 255, 72);
    let lit_col = Color32::from_rgba_unmultiplied(255, 255, 255, 228);
    for i in 0..WAVE_BARS {
        let u = i as f32 / (WAVE_BARS as f32 - 1.0);
        let edge = (u * std::f32::consts::PI).sin().clamp(0.0, 1.0).powf(0.55);
        let primary =
            (((u * 2.1 - t * 1.45) * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let secondary =
            (((u * 3.6 + t * 0.85) * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let wave = primary.powf(1.5) * 0.74 + secondary.powf(2.0) * 0.26;
        let n = (wave * edge).clamp(0.0, 1.0);
        let h = BAR_MIN_H + n * (max_h - BAR_MIN_H);
        let x = rect.left() + i as f32 * step;
        let bar_r = Rect::from_center_size(Pos2::new(x + bar_w * 0.5, cy), egui::vec2(bar_w, h));
        painter.rect_filled(bar_r, CornerRadius::same(255), mix_color(dim_col, lit_col, n));
    }
}

#[cfg(not(windows))]
fn truncate_to_width(painter: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    if painter.layout_no_wrap(text.to_string(), font.clone(), PURE_WHITE).size().x <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>().trim_end());
        if painter.layout_no_wrap(candidate.clone(), font.clone(), PURE_WHITE).size().x <= max_w {
            return candidate;
        }
    }
    "…".to_string()
}

#[cfg(not(windows))]
fn paint_app_icon_slot(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    icon: Option<&TextureHandle>,
    with_dot: bool,
) {
    if let Some(tex) = icon {
        let ir = Rect::from_center_size(center, egui::vec2(size, size));
        painter.image(
            tex.id(),
            ir,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Clean concentric target ring fallback (matches Spokenly silhouette when no app icon is available)
        painter.circle_stroke(center, size * 0.44, Stroke::new(1.7, PURE_WHITE));
        painter.circle_filled(center, size * 0.22, PURE_WHITE);
    }
    if with_dot {
        let dot_c = Pos2::new(center.x + size * 0.36, center.y - size * 0.36);
        painter.circle_filled(dot_c, 4.2, Color32::from_rgb(0x27, 0x27, 0x29));
        painter.circle_filled(dot_c, 3.0, FATHOM_500);
    }
}

#[cfg(not(windows))]
fn apply_pill_window_region(
    _pill: Rect,
    _pill_radius: f32,
    _extra: Option<Rect>,
    _extra_is_card: bool,
    _ppp: f32,
    _gen: u64,
) {}

#[cfg(not(windows))]
fn os_cursor_in_pill_rect(_local_rect: Rect, _ppp: f32, _gen: u64) -> Option<bool> {
    None
}

#[cfg(not(windows))]
fn hide_pill_window_native() {}

#[cfg(not(windows))]
fn show_pill_window_native(_gen: u64) {}
