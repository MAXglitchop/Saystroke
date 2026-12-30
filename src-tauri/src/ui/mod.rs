//! Native Rust `eframe`/`egui` UI replacing Handy's React/WebView2 frontend.
//!
//! Renders a **frameless Wispr Flow desktop shell** (embedded OFL `Figtree`,
//! `EBGaramond`, `JetBrainsMono` fonts, true damped spring physics, custom
//! titlebar + drag/resize, `Home` with Fathom activity heatmap, `History` with
//! diffs, `Dictionary`, `Models`, `Style`, `Settings`) plus a floating
//! always-on-top **Flow Bar** pill viewport with conic-gradient rainbow ring.

pub mod bridge;
pub mod flow_bar;
#[cfg(windows)]
pub mod flow_bar_win;
pub mod focused_app;
pub mod icons;
pub mod notices;
pub mod onboarding;
pub mod provider_icons;
pub mod spring;
pub mod theme;
pub mod views;
pub mod widgets;

use crate::managers::transcription_jobs::{TranscriptionJob, TranscriptionJobStatus};
use bridge::{AppSnapshot, BackendEvent, DownloadProgressInfo, OverlayMode};
use eframe::egui::{self, ViewportBuilder, ViewportCommand};
use flow_bar::{FlowBarPreviewMode, FlowBarState};
use notices::Toast;
use onboarding::OnboardingState;
use spring::{Spring, SpringConfig};
use std::collections::HashMap;
use std::sync::mpsc;
use theme::Palette;
use views::{NavSection, ViewState};

fn build_app_icon() -> egui::IconData {
    let bytes = include_bytes!("../../icons/64x64.png");
    if let Some(img) = provider_icons::decode_png_rgba(bytes) {
        let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
        for px in img.pixels {
            rgba.extend_from_slice(&px.to_array());
        }
        return egui::IconData {
            rgba,
            width: img.size[0] as u32,
            height: img.size[1] as u32,
        };
    }
    egui::IconData::default()
}

fn os_data_root() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .map(|h| h.join("Library").join("Application Support"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .map(|h| h.join(".local").join("share"))
            })
    }
}

fn parse_start_hidden_from_json(raw: &str, no_tray: bool, is_macos: bool) -> bool {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let Some(settings_obj) = json.get("settings") else {
        return false;
    };
    let start_hidden = settings_obj
        .get("start_hidden")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !start_hidden {
        return false;
    }
    // Mirror `tray::starts_hidden`: on Windows/Linux, only hide on startup when
    // the tray icon is enabled so the user still has a way to open the hub.
    let show_tray_icon = settings_obj
        .get("show_tray_icon")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    is_macos || (!no_tray && show_tray_icon)
}

fn read_start_hidden_from_disk(cli_args: &crate::CliArgs) -> bool {
    if cli_args.start_hidden {
        return true;
    }
    let Some(data_dir) = crate::portable::data_dir()
        .cloned()
        .or_else(|| os_data_root().map(|root| root.join("com.saystroke.app")))
    else {
        return false;
    };
    let path = data_dir.join(crate::settings::SETTINGS_STORE_PATH);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    parse_start_hidden_from_json(&raw, cli_args.no_tray, cfg!(target_os = "macos"))
}

pub fn run_native_ui(cli_args: crate::CliArgs) {
    // Initialize portable detection before reading settings_store.json so
    // portable Data/ installs resolve their own settings file.
    crate::portable::init();
    bridge::mark_native_ui_active();

    let start_hidden = read_start_hidden_from_disk(&cli_args);
    let initial_visible = !start_hidden;
    bridge::set_hub_visible(initial_visible);

    let (tx, rx) = mpsc::channel::<BackendEvent>();

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Saystroke")
            .with_icon(std::sync::Arc::new(build_app_icon()))
            .with_decorations(false)
            .with_inner_size([1020.0, 680.0])
            .with_min_inner_size([860.0, 560.0])
            .with_visible(initial_visible),
        ..Default::default()
    };

    let res = eframe::run_native(
        "Saystroke",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            let initial_palette = Palette::light();
            theme::apply_theme(&cc.egui_ctx, &initial_palette);

            bridge::register_ui_channel(tx, cc.egui_ctx.clone());
            if start_hidden {
                bridge::hide_hub();
            }

            let cli_for_backend = cli_args.clone();
            std::thread::Builder::new()
                .name("saystroke-backend".into())
                .spawn(move || {
                    crate::run_backend_only(cli_for_backend);
                })
                .expect("Failed to spawn Saystroke backend thread");

            Ok(Box::new(HandyFlowApp::new(rx)))
        }),
    );

    if let Err(err) = res {
        eprintln!("Failed to run native Saystroke UI: {err}");
    }
}

struct HandyFlowApp {
    rx: mpsc::Receiver<BackendEvent>,
    snap: AppSnapshot,
    section: NavSection,
    vs: ViewState,
    flow_bar: FlowBarState,
    #[cfg(not(target_os = "windows"))]
    focused_app: focused_app::FocusedAppTracker,
    onboarding: OnboardingState,
    downloads: HashMap<String, DownloadProgressInfo>,
    jobs: HashMap<i64, TranscriptionJob>,
    playing_entry_id: Option<i64>,
    toasts: Vec<Toast>,
    last_is_dark: Option<bool>,
    backend_ready: bool,
    onboarding_checked: bool,
    wpm_spring: Spring,
    preview_theme_override: Option<bool>,
    #[cfg(windows)]
    reveal_after_frames: u8,
}

impl HandyFlowApp {
    fn new(rx: mpsc::Receiver<BackendEvent>) -> Self {
        let preview_flow = match std::env::var("HANDY_PREVIEW_FLOWBAR").as_deref() {
            Ok("resting") => FlowBarPreviewMode::Resting,
            Ok("recording") => FlowBarPreviewMode::Recording,
            Ok("rainbow") => FlowBarPreviewMode::Rainbow,
            Ok("instruct") => FlowBarPreviewMode::Instruct,
            Ok("live") => FlowBarPreviewMode::Live,
            Ok("notice") => FlowBarPreviewMode::Notice,
            Ok("fallback") => FlowBarPreviewMode::Fallback,
            _ => FlowBarPreviewMode::Off,
        };
        let preview_theme_override = match std::env::var("HANDY_PREVIEW_THEME").as_deref() {
            Ok("light") => Some(false),
            Ok("dark") => Some(true),
            _ => None,
        };
        let initial_section = match std::env::var("HANDY_PREVIEW_TAB").as_deref() {
            Ok("history") => NavSection::History,
            Ok("dictionary") => NavSection::Dictionary,
            Ok("models") => NavSection::Models,
            Ok("style") => NavSection::Style,
            Ok("settings") => NavSection::Settings,
            _ => NavSection::Home,
        };

        let mut flow_bar = FlowBarState::default();
        flow_bar.preview = preview_flow;

        Self {
            rx,
            snap: AppSnapshot::default(),
            section: initial_section,
            vs: ViewState::default(),
            flow_bar,
            #[cfg(not(target_os = "windows"))]
            focused_app: focused_app::FocusedAppTracker::default(),
            onboarding: OnboardingState::default(),
            downloads: HashMap::new(),
            jobs: HashMap::new(),
            playing_entry_id: None,
            toasts: Vec::new(),
            last_is_dark: None,
            backend_ready: false,
            onboarding_checked: false,
            wpm_spring: Spring::new(0.0),
            preview_theme_override,
            #[cfg(windows)]
            reveal_after_frames: 0,
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BackendEvent::BackendReady => {
                    self.backend_ready = true;
                    bridge::append_log(log::Level::Info, "ui", "Backend ready".into());
                    bridge::refresh_snapshot_async();
                }
                BackendEvent::ShowHub(target) => {
                    match target {
                        bridge::HubTarget::Current => {}
                        bridge::HubTarget::ModelsAll => {
                            self.section = NavSection::Models;
                            self.vs.models_tab = views::ModelsTab::All;
                            self.vs.model_search.clear();
                        }
                        bridge::HubTarget::Settings => {
                            self.section = NavSection::Settings;
                        }
                    }
                    bridge::set_hub_visible(true);
                    #[cfg(windows)]
                    {
                        if bridge::is_hub_cloaked() {
                            // Restore Taskbar/Alt+Tab style behind the cloak first,
                            // then paint two fresh frames before uncloaking so Windows
                            // never exposes a transparent or stale GL surface.
                            bridge::win32_restore_style_while_cloaked();
                            self.reveal_after_frames = 3;
                            ctx.request_repaint();
                        } else {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                            ctx.send_viewport_cmd(ViewportCommand::Focus);
                            bridge::win32_uncloak_and_focus_hub();
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
                BackendEvent::OverlayShow(mode) => {
                    bridge::append_log(log::Level::Debug, "flow_bar", format!("Show overlay: {mode:?}"));
                    self.flow_bar.mode = mode;
                    if matches!(mode, OverlayMode::Recording | OverlayMode::Streaming) {
                        self.flow_bar.capture_ready = false;
                        self.flow_bar.stream_phase = None;
                        self.flow_bar.stream_work_kind = None;
                        self.flow_bar.committed_text.clear();
                        self.flow_bar.tentative_text.clear();
                        self.flow_bar.reset_bars();
                    }
                    if !matches!(mode, OverlayMode::Notice | OverlayMode::LiveNotice) {
                        self.flow_bar.notice = None;
                    }
                }
                BackendEvent::OverlayHide => {
                    self.flow_bar.mode = OverlayMode::Hidden;
                    self.flow_bar.capture_ready = false;
                    self.flow_bar.notice = None;
                }
                BackendEvent::OverlayRecordingReady => {
                    self.flow_bar.capture_ready = true;
                }
                BackendEvent::OverlayMicLevels(levels) => {
                    self.flow_bar.update_levels(&levels);
                }
                BackendEvent::OverlayNotice(notice) => {
                    self.flow_bar.notice = Some(notice);
                }
                BackendEvent::OverlayTranscriptFallback { .. } => {
                    self.flow_bar.mode = OverlayMode::TranscriptFallback;
                    self.flow_bar.capture_ready = false;
                    self.flow_bar.notice = None;
                }
                BackendEvent::StreamText { committed, tentative } => {
                    self.flow_bar.committed_text = committed;
                    self.flow_bar.tentative_text = tentative;
                }
                BackendEvent::StreamPhase { phase, kind } => {
                    self.flow_bar.stream_phase = Some(phase);
                    self.flow_bar.stream_work_kind = kind;
                }
                BackendEvent::NoticesChanged { notices, raised } => {
                    self.snap.active_notices = notices;
                    if let Some(n) = raised {
                        let title = notices::notice_title(n.code).to_string();
                        bridge::append_log(log::Level::Warn, "notice", title.clone());
                        self.toasts.push(Toast::info(title, false));
                    }
                }
                BackendEvent::ModelStateChanged { event_type, model_id, error } => {
                    if let Some(ref err) = error {
                        bridge::append_log(log::Level::Error, "model", format!("{event_type}: {err}"));
                        self.toasts.push(Toast::info(err.clone(), false));
                    } else {
                        bridge::append_log(log::Level::Info, "model", format!("{event_type} ({:?})", model_id));
                    }
                    bridge::refresh_snapshot_async();
                }
                BackendEvent::ModelDownloadProgress(dp) => {
                    self.downloads.insert(dp.model_id.clone(), dp);
                }
                BackendEvent::ModelDownloadFinished { model_id, error } => {
                    if !model_id.is_empty() {
                        self.downloads.remove(&model_id);
                    } else {
                        self.downloads.clear();
                    }
                    if let Some(err) = error {
                        self.toasts.push(Toast::info(format!("Download failed: {err}"), false));
                    } else if !model_id.is_empty() {
                        self.toasts.push(Toast::info("Model downloaded".into(), true));
                    }
                    bridge::refresh_snapshot_async();
                }
                BackendEvent::HistoryChanged | BackendEvent::SettingsChanged => {
                    bridge::refresh_snapshot_async();
                }
                BackendEvent::ThemeUpdated(t) => {
                    self.snap.settings.theme = t;
                }
                BackendEvent::JobUpdated(job) => {
                    match job.status {
                        TranscriptionJobStatus::Finished => {
                            self.jobs.remove(&job.entry_id);
                            bridge::refresh_snapshot_async();
                        }
                        TranscriptionJobStatus::Failed { .. } => {
                            self.jobs.insert(job.entry_id, job);
                            bridge::refresh_snapshot_async();
                        }
                        _ => {
                            self.jobs.insert(job.entry_id, job);
                        }
                    }
                }
                BackendEvent::JobRemoved(id) => {
                    self.jobs.remove(&id);
                }
                BackendEvent::PlaybackChanged(id) => {
                    self.playing_entry_id = id;
                }
                BackendEvent::PickedExternalScript(path) => {
                    self.vs.external_script_draft = path;
                }
                BackendEvent::SnapshotLoaded(snap) => {
                    let target_wpm = snap.stats.pace_wpm().unwrap_or(0.0);
                    self.wpm_spring.set_target(target_wpm);
                    if !self.onboarding_checked {
                        self.onboarding_checked = true;
                        if !snap.settings.onboarding_completed {
                            self.onboarding.active = true;
                            self.onboarding.preview_only = false;
                        }
                        // Always initialize shortcuts/enigo so Onboarding's "Try it out" step works too.
                        bridge::initialize_post_onboarding();
                    }
                    self.snap = snap;
                }
                BackendEvent::ActionFeedback { ok, message } => {
                    let lvl = if ok { log::Level::Info } else { log::Level::Error };
                    bridge::append_log(lvl, "action", message.clone());
                    self.toasts.push(Toast::info(message, ok));
                }
                BackendEvent::FetchedPostProcessModels {
                    provider_id,
                    silent,
                    result,
                } => {
                    let matches_active = self.vs.pp_editing_provider.as_deref()
                        == Some(provider_id.as_str())
                        || self.vs.pp_loaded_provider == provider_id;
                    if matches_active {
                        self.vs.pp_fetching_models = false;
                        match result {
                            Ok(models) => {
                                let count = models.len();
                                self.vs.pp_fetched_models = models;
                                self.vs.pp_models_error = None;
                                if !silent {
                                    self.toasts.push(Toast::info(
                                        format!("Loaded {count} models"),
                                        true,
                                    ));
                                }
                            }
                            Err(err) => {
                                if !silent {
                                    self.vs.pp_models_error = Some(err);
                                }
                            }
                        }
                    }
                }
                BackendEvent::PostProcessTestResult {
                    provider_id,
                    result: res,
                } => {
                    // Ignore stale responses superseded by a different provider test.
                    if self
                        .vs
                        .pp_testing_provider
                        .as_deref()
                        .is_some_and(|cur| cur != provider_id.as_str())
                    {
                        continue;
                    }
                    self.vs.pp_testing = false;
                    self.vs.pp_testing_provider = None;
                    match res {
                        Ok(msg) => {
                            self.vs.pp_test_status = Some((true, msg.clone()));
                            if self.vs.pp_pending_close_on_ok {
                                self.vs.pp_pending_close_on_ok = false;
                                self.vs.pp_modal_open = false;
                                self.vs.pp_editing_provider = None;
                                self.vs.pp_loaded_provider.clear();
                                self.vs.pp_model_picker_open = false;
                                self.vs.pp_model_search.clear();
                                self.vs.pp_fetching_models = false;
                            }
                            self.toasts.push(Toast::info(msg, true));
                        }
                        Err(err) => {
                            self.vs.pp_pending_close_on_ok = false;
                            self.vs.pp_test_status = Some((false, err.clone()));
                            self.toasts.push(Toast::info(format!("Connection failed: {err}"), false));
                        }
                    }
                }
                BackendEvent::SttTestResult {
                    provider_id,
                    result: res,
                } => {
                    // Ignore stale responses superseded by a different provider test.
                    if self
                        .vs
                        .stt_testing_provider
                        .as_deref()
                        .is_some_and(|cur| cur != provider_id.as_str())
                    {
                        continue;
                    }
                    self.vs.stt_testing = false;
                    self.vs.stt_testing_provider = None;
                    match res {
                        Ok(msg) => {
                            self.vs.stt_test_status = Some((true, msg.clone()));
                            if self.vs.stt_pending_close_on_ok {
                                self.vs.stt_pending_close_on_ok = false;
                                self.vs.stt_modal_open = false;
                                self.vs.stt_editing_provider = None;
                                self.vs.stt_loaded_provider.clear();
                            }
                            self.toasts.push(Toast::info(msg, true));
                        }
                        Err(err) => {
                            self.vs.stt_pending_close_on_ok = false;
                            self.vs.stt_test_status = Some((false, err.clone()));
                            self.toasts.push(Toast::info(format!("Connection failed: {err}"), false));
                        }
                    }
                }
                BackendEvent::ShortcutRecordingFailed(err) => {
                    self.vs.recording_shortcut_id = None;
                    self.vs.shortcut_live_preview.clear();
                    self.vs.shortcut_recorded_combo.clear();
                    let msg = if err == "secure-input-active" {
                        "Cannot record shortcut while Secure Input is active.".into()
                    } else {
                        format!("Could not record shortcut: {err}")
                    };
                    self.toasts.push(Toast::info(msg, false));
                }
                BackendEvent::ShortcutKeyEvent {
                    modifiers,
                    key,
                    is_key_down,
                    hotkey_string,
                } => {
                    let Some(binding_id) = self.vs.recording_shortcut_id.clone() else {
                        continue;
                    };
                    let is_mod_key = key.as_deref().is_some_and(|k| {
                        matches!(
                            k,
                            "ctrl"
                                | "ctrl_left"
                                | "ctrl_right"
                                | "control"
                                | "alt"
                                | "alt_left"
                                | "alt_right"
                                | "option"
                                | "shift"
                                | "shift_left"
                                | "shift_right"
                                | "super"
                                | "super_left"
                                | "super_right"
                                | "meta"
                                | "command"
                                | "fn"
                        )
                    });
                    if is_key_down {
                        // Pressing bare Escape while recording a non-cancel shortcut aborts capture.
                        if binding_id != "cancel"
                            && modifiers.is_empty()
                            && key.as_deref() == Some("escape")
                        {
                            self.vs.recording_shortcut_id = None;
                            self.vs.shortcut_live_preview.clear();
                            self.vs.shortcut_recorded_combo.clear();
                            bridge::stop_shortcut_recording();
                            continue;
                        }
                        if key.is_some() && !is_mod_key && !hotkey_string.is_empty() {
                            self.vs.recording_shortcut_id = None;
                            self.vs.shortcut_live_preview.clear();
                            self.vs.shortcut_recorded_combo.clear();
                            bridge::commit_shortcut_binding(binding_id, hotkey_string);
                        } else {
                            let candidate = if !hotkey_string.is_empty() {
                                hotkey_string
                            } else {
                                modifiers.join("+")
                            };
                            if !candidate.is_empty() {
                                let prev_parts = self.vs.shortcut_recorded_combo.split('+').filter(|s| !s.is_empty()).count();
                                let new_parts = candidate.split('+').filter(|s| !s.is_empty()).count();
                                if new_parts >= prev_parts {
                                    self.vs.shortcut_recorded_combo = candidate.clone();
                                }
                                self.vs.shortcut_live_preview = candidate;
                            }
                        }
                    } else if modifiers.is_empty() && !self.vs.shortcut_recorded_combo.is_empty() {
                        let combo = std::mem::take(&mut self.vs.shortcut_recorded_combo);
                        self.vs.recording_shortcut_id = None;
                        self.vs.shortcut_live_preview.clear();
                        bridge::commit_shortcut_binding(binding_id, combo);
                    }
                }
                BackendEvent::KeyboardDiagnostic(report) => {
                    self.vs.debug_diag_output = Some(report);
                }
            }
        }
    }
}

impl eframe::App for HandyFlowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Prevent accidental Ctrl+Scroll / Ctrl++/- zoom drift (dictation hotkey uses Ctrl!)
        // and boost Windows wheel scrolling (winit emits LineDelta(±1) per notch vs egui's 40pt default).
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.line_scroll_speed = 135.0;
        });
        if (ctx.zoom_factor() - 1.0).abs() > 0.001 {
            ctx.set_zoom_factor(1.0);
        }

        self.drain_events(ctx);

        // Once fresh frames have been rendered and swapped behind DWMWA_CLOAK,
        // lift the cloak and focus the Hub window cleanly.
        #[cfg(windows)]
        if self.reveal_after_frames > 0 {
            self.reveal_after_frames -= 1;
            if self.reveal_after_frames == 0 {
                bridge::win32_uncloak_and_focus_hub();
            } else {
                ctx.request_repaint();
            }
        }

        // When KeyboardImplementation::Tauri is active, capture shortcut presses straight from egui.
        if self.snap.settings.keyboard_implementation
            == crate::settings::KeyboardImplementation::Tauri
        {
            if let Some(binding_id) = self.vs.recording_shortcut_id.clone() {
                let captured = ctx.input(|i| {
                    let mut parts: Vec<&str> = Vec::new();
                    if i.modifiers.ctrl {
                        parts.push("ctrl");
                    }
                    if i.modifiers.alt {
                        parts.push("alt");
                    }
                    if i.modifiers.shift {
                        parts.push("shift");
                    }
                    if i.modifiers.mac_cmd || (cfg!(target_os = "macos") && i.modifiers.command) {
                        parts.push("super");
                    }
                    let mut key_hit: Option<String> = None;
                    let mut esc_abort = false;
                    for ev in &i.events {
                        if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                            if binding_id != "cancel" && *key == egui::Key::Escape && parts.is_empty() {
                                esc_abort = true;
                                break;
                            }
                            if let Some(name) = egui_key_to_shortcut_name(*key) {
                                key_hit = Some(name);
                                break;
                            }
                        }
                    }
                    (esc_abort, parts, key_hit)
                });
                let (esc_abort, parts, key_hit) = captured;
                if esc_abort {
                    self.vs.recording_shortcut_id = None;
                    self.vs.shortcut_live_preview.clear();
                    self.vs.shortcut_recorded_combo.clear();
                    bridge::stop_shortcut_recording();
                } else if let Some(k) = key_hit {
                    let mut combo = parts.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
                    combo.push(k);
                    let combo_str = combo.join("+");
                    self.vs.recording_shortcut_id = None;
                    self.vs.shortcut_live_preview.clear();
                    self.vs.shortcut_recorded_combo.clear();
                    bridge::commit_shortcut_binding(binding_id, combo_str);
                } else {
                    self.vs.shortcut_live_preview = parts.join("+");
                }
            }
        }

        // Advance damped spring for rolling WPM counter
        let dt = ctx.input(|i| i.unstable_dt).min(0.05);
        if self.wpm_spring.step(dt, SpringConfig::HUB_STANDARD) {
            ctx.request_repaint();
        }

        // Ctrl+Shift+D toggles Debug Mode & jumps straight to Settings -> Debug
        // (ignored while capturing a custom shortcut so the user can bind it).
        let debug_shortcut = self.vs.recording_shortcut_id.is_none()
            && ctx.input(|i| {
                i.modifiers.shift
                    && (i.modifiers.ctrl || i.modifiers.command)
                    && i.key_pressed(egui::Key::D)
            });
        if debug_shortcut {
            let next = !self.snap.settings.debug_mode;
            bridge::run_settings_action(move |app| crate::shortcut::change_debug_mode_setting(app, next));
            if next {
                self.section = NavSection::Settings;
                self.vs.settings_tab = views::settings::SettingsTab::Debug;
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            #[cfg(windows)]
            {
                self.reveal_after_frames = 0;
            }
            if bridge::tray_enabled() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                if !bridge::hide_hub() {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                }
            } else {
                bridge::request_quit();
            }
        }

        // Signature Wispr Flow Light (Sand) / Dark (Vast) theme resolution
        let sys_dark = matches!(ctx.system_theme(), Some(egui::Theme::Dark));
        let palette = if let Some(dark) = self.preview_theme_override {
            if dark { Palette::dark() } else { Palette::light() }
        } else {
            Palette::from_theme_setting(self.snap.settings.theme, sys_dark)
        };
        if self.last_is_dark != Some(palette.is_dark) {
            theme::apply_theme(ctx, &palette);
            self.last_is_dark = Some(palette.is_dark);
        }

        let hotkey = self
            .snap
            .settings
            .bindings
            .get("transcribe")
            .map(|b| b.current_binding.as_str())
            .unwrap_or("Ctrl+Space");

        // Floating Flow Bar viewport (shown after startup once not in onboarding,
        // displaying the sleek Resting pill + active target app icon when idle).
        let show_bar = self.backend_ready
            && (!self.onboarding.active
                || self.onboarding.step == onboarding::OnboardingStep::TryIt);
        if show_bar {
            // On Windows, `flow_bar_win.rs` polls focused apps directly.
            #[cfg(target_os = "windows")]
            let (app_info, app_icon) = (None, None);
            #[cfg(not(target_os = "windows"))]
            let (app_info, app_icon) = self.focused_app.update(ctx);
            flow_bar::show_flow_bar(
                ctx,
                &self.flow_bar,
                self.snap.settings.overlay_style,
                self.snap.settings.overlay_position,
                hotkey,
                app_info,
                app_icon,
            );
        }

        if !self.backend_ready {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(palette.background))
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.42);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                        widgets::paint_spinner(ui.painter(), r.center(), 12.0, ui.input(|i| i.time), palette.primary);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Starting Saystroke...")
                                .family(theme::serif_family())
                                .size(24.0)
                                .color(palette.foreground),
                        );
                        ctx.request_repaint();
                    });
                });
        } else if self.onboarding.active {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(palette.background))
                .show(ctx, |ui| {
                    onboarding::render_onboarding(ui, &palette, &mut self.onboarding, &self.snap, &self.downloads);
                });
        } else {
            let mut open_onboarding = false;
            views::render_hub(
                ctx,
                &palette,
                &mut self.section,
                &self.snap,
                &mut self.vs,
                &self.downloads,
                &self.jobs,
                self.playing_entry_id,
                self.wpm_spring.value,
                || open_onboarding = true,
            );
            if open_onboarding {
                self.onboarding.active = true;
                self.onboarding.step = onboarding::OnboardingStep::Welcome;
                self.onboarding.preview_only = true;
            }
        }

        notices::render_toasts(ctx, &palette, &mut self.toasts);
        bridge::set_hub_wants_keyboard_input(ctx.wants_keyboard_input());
    }
}

fn egui_key_to_shortcut_name(key: egui::Key) -> Option<String> {
    use egui::Key;
    let s = match key {
        Key::Space => "space",
        Key::Escape => "escape",
        Key::Enter => "enter",
        Key::Tab => "tab",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Insert => "insert",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::F1 => "f1",
        Key::F2 => "f2",
        Key::F3 => "f3",
        Key::F4 => "f4",
        Key::F5 => "f5",
        Key::F6 => "f6",
        Key::F7 => "f7",
        Key::F8 => "f8",
        Key::F9 => "f9",
        Key::F10 => "f10",
        Key::F11 => "f11",
        Key::F12 => "f12",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "a",
        Key::B => "b",
        Key::C => "c",
        Key::D => "d",
        Key::E => "e",
        Key::F => "f",
        Key::G => "g",
        Key::H => "h",
        Key::I => "i",
        Key::J => "j",
        Key::K => "k",
        Key::L => "l",
        Key::M => "m",
        Key::N => "n",
        Key::O => "o",
        Key::P => "p",
        Key::Q => "q",
        Key::R => "r",
        Key::S => "s",
        Key::T => "t",
        Key::U => "u",
        Key::V => "v",
        Key::W => "w",
        Key::X => "x",
        Key::Y => "y",
        Key::Z => "z",
        Key::Minus => "minus",
        Key::Equals => "equal",
        Key::Comma => "comma",
        Key::Period => "period",
        Key::Slash => "slash",
        Key::Backslash => "backslash",
        Key::Semicolon => "semicolon",
        Key::Quote => "quote",
        Key::Backtick => "backquote",
        Key::OpenBracket => "bracketleft",
        Key::CloseBracket => "bracketright",
        _ => return None,
    };
    Some(s.to_string())
}
