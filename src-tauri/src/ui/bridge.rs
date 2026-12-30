//! Bridge connecting the native `eframe`/`egui` UI directly to Saystroke's real
//! Rust backend (`AppHandle` + managers + settings + SQLite history + tray).
//!
//! Runs with zero WebView2 instances: `lib.rs` spawns Tauri's runtime with
//! `.any_thread()` on a background thread purely for its service registry,
//! plugins (store, single-instance, autostart, global-shortcut), and
//! system tray message pump.

use crate::commands::audio::{
    AudioDevice, PermissionAccess, WindowsMicrophonePermissionStatus,
};
use crate::managers::audio::AudioRecordingManager;
use crate::managers::history::{HistoryEntry, HistoryManager};
use crate::managers::model::{ModelInfo, ModelManager, RetiredModel};
use crate::managers::transcription::{
    self, AvailableAccelerators, StreamPhase, StreamWorkKind, TranscriptionManager,
};
use crate::managers::transcription_jobs::{TranscriptionJob, TranscriptionJobManager};
use crate::notices::{self, Notice, NoticeCode, NoticeSource, NoticeStore};
use crate::settings::{self, AppSettings, LogLevel, ModelUnloadTimeout, Theme};
use crate::shortcut;
use crate::{signal_handle, tray, utils};
use eframe::egui;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Listener, Manager};

/// Flag enabled when `main.rs` launches the native `eframe`/`egui` UI.
static NATIVE_UI_ACTIVE: AtomicBool = AtomicBool::new(false);
static HUB_VISIBLE: AtomicBool = AtomicBool::new(true);
static HUB_WANTS_KB: AtomicBool = AtomicBool::new(false);
static POST_ONBOARDING_INIT: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static HUB_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static HUB_SAVED_EX_STYLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static HUB_EX_STYLE_SAVED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static HUB_CLOAKED: AtomicBool = AtomicBool::new(false);

static GLOBAL_TX: OnceLock<Mutex<Option<mpsc::Sender<BackendEvent>>>> = OnceLock::new();
static GLOBAL_CTX: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static LOG_BUFFER: OnceLock<Mutex<VecDeque<LogLine>>> = OnceLock::new();
static HISTORY_FETCH_LIMIT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(80);
static ACTIVE_PLAYBACK: OnceLock<Mutex<Option<(i64, Arc<AtomicBool>)>>> = OnceLock::new();
/// Serializes all settings read-modify-write mutations triggered from the native UI
/// so concurrent clicks/actions can never overwrite each other's fields.
static SETTINGS_TX_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn settings_tx_lock() -> &'static Mutex<()> {
    SETTINGS_TX_LOCK.get_or_init(|| Mutex::new(()))
}

fn update_settings<R>(app: &AppHandle, f: impl FnOnce(&mut AppSettings) -> R) -> R {
    let _guard = settings_tx_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut s = settings::get_settings(app);
    let out = f(&mut s);
    settings::write_settings(app, s);
    out
}

const MAX_LOG_LINES: usize = 500;

pub fn mark_native_ui_active() {
    NATIVE_UI_ACTIVE.store(true, Ordering::SeqCst);
}

pub fn native_ui_active() -> bool {
    NATIVE_UI_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_hub_visible(visible: bool) {
    HUB_VISIBLE.store(visible, Ordering::Relaxed);
}

pub fn is_hub_visible() -> bool {
    HUB_VISIBLE.load(Ordering::Relaxed)
}

pub fn set_hub_wants_keyboard_input(wants: bool) {
    HUB_WANTS_KB.store(wants, Ordering::Relaxed);
}

pub fn hub_wants_keyboard_input() -> bool {
    is_hub_visible() && HUB_WANTS_KB.load(Ordering::Relaxed)
}

pub fn register_ui_channel(tx: mpsc::Sender<BackendEvent>, ctx: egui::Context) {
    let tx_slot = GLOBAL_TX.get_or_init(|| Mutex::new(None));
    *tx_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let ctx_slot = GLOBAL_CTX.get_or_init(|| Mutex::new(None));
    *ctx_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

pub fn register_app_handle(app: AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    subscribe_backend_events(&app);
    // Ensure Enigo and global shortcuts initialize even when launched with
    // `start_hidden: true` (where the hidden Hub viewport won't paint yet).
    initialize_post_onboarding();
    push_event(BackendEvent::BackendReady);
}

pub fn app_handle() -> Option<&'static AppHandle> {
    APP_HANDLE.get()
}

pub fn push_event(event: BackendEvent) {
    // Synchronously update the floating Flow Bar's shared live state before waking
    // any viewport, so deferred viewport repaints can never display stale
    // Recording/Transcribing state or stall on a backed-up root mpsc queue.
    match &event {
        BackendEvent::OverlayShow(mode) => {
            super::flow_bar::live_overlay_show(*mode);
            request_flow_bar_repaint();
        }
        BackendEvent::OverlayHide => {
            super::flow_bar::live_overlay_hide();
            request_flow_bar_repaint();
        }
        BackendEvent::OverlayRecordingReady => {
            super::flow_bar::live_overlay_ready();
            request_flow_bar_repaint();
        }
        BackendEvent::OverlayMicLevels(levels) => {
            if super::flow_bar::live_overlay_levels(levels) {
                #[cfg(not(windows))]
                request_flow_bar_repaint();
            }
            // Do not flood the root hub event queue with ~31 Hz level vectors.
            return;
        }
        BackendEvent::OverlayNotice(notice) => {
            super::flow_bar::live_overlay_notice(notice.clone());
            request_flow_bar_repaint();
        }
        BackendEvent::OverlayTranscriptFallback { text, reason } => {
            super::flow_bar::live_overlay_fallback(text.clone(), *reason);
            #[cfg(windows)]
            super::flow_bar_win::set_visible_and_notify(true);
            #[cfg(not(windows))]
            request_flow_bar_repaint();
        }
        BackendEvent::StreamText { committed, tentative } => {
            super::flow_bar::live_stream_text(committed.clone(), tentative.clone());
            request_flow_bar_repaint();
        }
        BackendEvent::StreamPhase { phase, kind } => {
            super::flow_bar::live_stream_phase(*phase, *kind);
            request_flow_bar_repaint();
        }
        _ => {}
    }

    let wake = is_hub_visible() || matches!(event, BackendEvent::ShowHub(_));
    if let Some(slot) = GLOBAL_TX.get() {
        if let Some(tx) = slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(event);
        }
    }
    if wake {
        if let Some(slot) = GLOBAL_CTX.get() {
            if let Some(ctx) = slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

fn request_flow_bar_repaint() {
    #[cfg(windows)]
    {
        super::flow_bar_win::notify_update();
    }
    #[cfg(not(windows))]
    if let Some(slot) = GLOBAL_CTX.get() {
        if let Some(ctx) = slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            ctx.request_repaint_of(super::flow_bar::viewport_id());
        }
    }
}

pub fn overlay_style_is_hidden() -> bool {
    APP_HANDLE
        .get()
        .map(|app| settings::get_settings(app).overlay_style == settings::OverlayStyle::None)
        .unwrap_or(false)
}

pub fn show_hub() {
    show_hub_at(HubTarget::Current);
}

pub fn show_hub_models_all() {
    show_hub_at(HubTarget::ModelsAll);
}

pub fn show_hub_settings() {
    show_hub_at(HubTarget::Settings);
}

pub fn show_hub_at(target: HubTarget) {
    HUB_VISIBLE.store(true, Ordering::Relaxed);
    push_event(BackendEvent::ShowHub(target));
    // If the Hub is already uncloaked (just behind another window or minimized),
    // bring it forward immediately. When cloaked in the tray, wait for the UI
    // thread to render fresh frames behind DWMWA_CLOAK before uncloaking so
    // Windows never flashes a transparent/stale surface.
    #[cfg(windows)]
    if !is_hub_cloaked() {
        win32_uncloak_and_focus_hub();
    }
}

#[cfg(windows)]
pub fn is_hub_cloaked() -> bool {
    HUB_CLOAKED.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub fn win32_restore_style_while_cloaked() {
    use std::ffi::c_void;

    const GWL_EXSTYLE: i32 = -20;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNA: i32 = 8;
    const HWND_TOP: *mut c_void = std::ptr::null_mut();
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    let hwnd = resolve_hub_hwnd();
    if hwnd.is_null() {
        log::warn!("win32_restore_style_while_cloaked: Hub HWND not found");
        return;
    }

    unsafe {
        if HUB_CLOAKED.load(Ordering::Relaxed) && HUB_EX_STYLE_SAVED.load(Ordering::Relaxed) {
            let orig_ex = HUB_SAVED_EX_STYLE.load(Ordering::Relaxed);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_ex);
            // Toggle visibility synchronously while still cloaked so Windows restores
            // the Taskbar/Alt+Tab entry with zero visual flash.
            ShowWindow(hwnd, SW_HIDE);
            ShowWindow(hwnd, SW_SHOWNA);
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// Hides the Hub window to the tray. On Windows, keeps `WS_VISIBLE == 1`
/// behind `DWMWA_CLOAK` + `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` instead of
/// `SW_HIDE`, preventing `eframe`/`winit`'s `ControlFlow::Poll` 100%-core
/// busy-spin caused by Windows suppressing `WM_PAINT` on hidden windows.
/// Returns `true` if handled natively (so caller must skip `ViewportCommand::Visible(false)`).
pub fn hide_hub() -> bool {
    HUB_VISIBLE.store(false, Ordering::Relaxed);
    #[cfg(windows)]
    {
        return win32_hide_hub();
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn resolve_hub_hwnd() -> *mut std::ffi::c_void {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(
            lp_enum_func: Option<unsafe extern "system" fn(*mut c_void, isize) -> i32>,
            l_param: isize,
        ) -> i32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindow(hwnd: *mut c_void) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    struct SearchState {
        target_pid: u32,
        found: *mut c_void,
    }

    unsafe extern "system" fn enum_proc(hwnd: *mut c_void, lparam: isize) -> i32 {
        let state = &mut *(lparam as *mut SearchState);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != state.target_pid {
            return 1;
        }
        let mut buf = [0u16; 64];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == "Saystroke" {
                state.found = hwnd;
                return 0;
            }
        }
        1
    }

    unsafe {
        let cached = HUB_HWND.load(Ordering::Relaxed) as *mut c_void;
        if !cached.is_null() && IsWindow(cached) != 0 {
            return cached;
        }
        let mut state = SearchState {
            target_pid: GetCurrentProcessId(),
            found: std::ptr::null_mut(),
        };
        EnumWindows(Some(enum_proc), (&mut state as *mut SearchState) as isize);
        if !state.found.is_null() {
            HUB_HWND.store(state.found as isize, Ordering::Relaxed);
        }
        state.found
    }
}

#[cfg(windows)]
fn win32_hide_hub() -> bool {
    use std::ffi::c_void;

    const DWMWA_CLOAK: u32 = 13;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNA: i32 = 8;
    const HWND_BOTTOM: *mut c_void = 1 as *mut c_void;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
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

    let hwnd = resolve_hub_hwnd();
    if hwnd.is_null() {
        log::warn!("win32_hide_hub: could not find Hub HWND titled 'Saystroke'");
        return false;
    }

    unsafe {
        let cloak: u32 = 1;
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&cloak as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        if hr != 0 {
            log::warn!("win32_hide_hub: DwmSetWindowAttribute(DWMWA_CLOAK=1) failed: 0x{hr:08x}");
            return false;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if !HUB_EX_STYLE_SAVED.swap(true, Ordering::Relaxed) {
            HUB_SAVED_EX_STYLE.store(ex_style, Ordering::Relaxed);
        }
        let hidden_ex = (ex_style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, hidden_ex);
        // Hide briefly so Windows drops the taskbar/Alt+Tab entry and yields focus,
        // then immediately re-mark WS_VISIBLE without activating (zero flash while cloaked)
        // so Windows keeps dispatching WM_PAINT and eframe sleeps in ControlFlow::Wait.
        ShowWindow(hwnd, SW_HIDE);
        ShowWindow(hwnd, SW_SHOWNA);
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        HUB_CLOAKED.store(true, Ordering::Relaxed);
        log::debug!("Hub cloaked to tray: HWND {:p}", hwnd);
    }
    true
}

#[cfg(windows)]
pub fn win32_uncloak_and_focus_hub() {
    use std::ffi::c_void;

    const DWMWA_CLOAK: u32 = 13;
    const GWL_EXSTYLE: i32 = -20;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const HWND_TOP: *mut c_void = std::ptr::null_mut();
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "user32")]
    extern "system" {
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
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

    let hwnd = resolve_hub_hwnd();
    if hwnd.is_null() {
        log::warn!("win32_uncloak_and_focus_hub: could not find Hub HWND titled 'Saystroke'");
        return;
    }

    unsafe {
        let was_cloaked = HUB_CLOAKED.swap(false, Ordering::Relaxed);
        if was_cloaked && HUB_EX_STYLE_SAVED.load(Ordering::Relaxed) {
            let orig_ex = HUB_SAVED_EX_STYLE.load(Ordering::Relaxed);
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) != orig_ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_ex);
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, SW_SHOW);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
                );
            }
        }
        let cloak: u32 = 0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&cloak as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        let cmd = if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindow(hwnd, cmd);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        log::debug!(
            "Hub uncloaked and focused: HWND {:p} (cmd={}, was_cloaked={})",
            hwnd,
            cmd,
            was_cloaked
        );
    }
}

pub fn request_quit() {
    if let Some(app) = APP_HANDLE.get() {
        app.exit(0);
    } else {
        std::process::exit(0);
    }
}

pub fn append_log(level: log::Level, target: &str, message: String) {
    let buf = LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)));
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        % 86_400;
    let line = LogLine {
        hh_mm_ss: format!("{:02}:{:02}:{:02}", ts / 3600, (ts % 3600) / 60, ts % 60),
        level,
        target: target.to_string(),
        message,
    };
    {
        let mut guard = buf.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_LOG_LINES {
            guard.pop_front();
        }
        guard.push_back(line);
    }
}

pub fn get_logs() -> Vec<LogLine> {
    let buf = LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)));
    buf.lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect()
}

pub fn clear_logs() {
    let buf = LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)));
    buf.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub hh_mm_ss: String,
    pub level: log::Level,
    pub target: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct DownloadProgressInfo {
    pub model_id: String,
    pub downloaded: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
    pub percentage: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayMode {
    #[default]
    Hidden,
    Resting,
    Recording,
    Streaming,
    Transcribing,
    Processing,
    Notice,
    LiveNotice,
    TranscriptFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubTarget {
    Current,
    ModelsAll,
    Settings,
}

#[derive(Clone, Debug)]
pub enum BackendEvent {
    BackendReady,
    ShowHub(HubTarget),
    OverlayShow(OverlayMode),
    OverlayHide,
    OverlayRecordingReady,
    OverlayMicLevels(Vec<f32>),
    OverlayNotice(Notice),
    OverlayTranscriptFallback {
        text: String,
        reason: crate::insertion_guard::FallbackReason,
    },
    StreamText {
        committed: String,
        tentative: String,
    },
    StreamPhase {
        phase: StreamPhase,
        kind: Option<StreamWorkKind>,
    },
    NoticesChanged {
        notices: Vec<Notice>,
        raised: Option<Notice>,
    },
    ModelStateChanged {
        event_type: String,
        model_id: Option<String>,
        error: Option<String>,
    },
    ModelDownloadProgress(DownloadProgressInfo),
    ModelDownloadFinished {
        model_id: String,
        error: Option<String>,
    },
    HistoryChanged,
    JobUpdated(TranscriptionJob),
    JobRemoved(i64),
    PlaybackChanged(Option<i64>),
    PickedExternalScript(String),
    SettingsChanged,
    ThemeUpdated(Theme),
    SnapshotLoaded(AppSnapshot),
    ActionFeedback {
        ok: bool,
        message: String,
    },
    FetchedPostProcessModels {
        provider_id: String,
        silent: bool,
        result: Result<Vec<String>, String>,
    },
    PostProcessTestResult {
        provider_id: String,
        result: Result<String, String>,
    },
    SttTestResult {
        provider_id: String,
        result: Result<String, String>,
    },
    ShortcutKeyEvent {
        modifiers: Vec<String>,
        key: Option<String>,
        is_key_down: bool,
        hotkey_string: String,
    },
    ShortcutRecordingFailed(String),
    KeyboardDiagnostic(String),
}

/// Complete immutable snapshot pulled from the backend managers for rendering.
#[derive(Clone, Debug)]
pub struct AppSnapshot {
    pub settings: AppSettings,
    pub models: Vec<ModelInfo>,
    pub retired_models: Vec<RetiredModel>,
    pub language_detector_downloaded: bool,
    pub history: Vec<HistoryEntry>,
    pub has_more_history: bool,
    pub stats: crate::stats::DictationStatsStore,
    pub microphones: Vec<AudioDevice>,
    pub output_devices: Vec<AudioDevice>,
    pub active_notices: Vec<Notice>,
    pub loaded_model: Option<String>,
    pub bound_backend: Option<String>,
    pub is_recording: bool,
    pub accelerators: AvailableAccelerators,
    pub typing_tools: Vec<String>,
    pub win_mic_permission: WindowsMicrophonePermissionStatus,
    pub app_data_dir: String,
    pub log_dir: String,
    pub is_portable: bool,
    pub no_tray_flag: bool,
    pub is_laptop: bool,
    pub apple_intel_available: bool,
    pub custom_sounds: (bool, bool),
}

impl Default for AppSnapshot {
    fn default() -> Self {
        Self {
            settings: settings::get_default_settings(),
            models: Vec::new(),
            retired_models: Vec::new(),
            language_detector_downloaded: false,
            history: Vec::new(),
            has_more_history: false,
            stats: crate::stats::DictationStatsStore::default(),
            microphones: Vec::new(),
            output_devices: Vec::new(),
            active_notices: Vec::new(),
            loaded_model: None,
            bound_backend: None,
            is_recording: false,
            accelerators: AvailableAccelerators {
                transcribe: vec!["auto".into(), "cpu".into()],
                gpu_devices: Vec::new(),
            },
            typing_tools: Vec::new(),
            win_mic_permission: WindowsMicrophonePermissionStatus {
                supported: false,
                overall_access: PermissionAccess::Unknown,
                device_access: PermissionAccess::Unknown,
                app_access: PermissionAccess::Unknown,
                desktop_app_access: PermissionAccess::Unknown,
            },
            app_data_dir: String::new(),
            log_dir: String::new(),
            is_portable: false,
            no_tray_flag: false,
            is_laptop: false,
            apple_intel_available: false,
            custom_sounds: (false, false),
        }
    }
}

/// Subscribe Rust-side listeners to Saystroke's existing Tauri events so every
/// manager keeps emitting unchanged while the native egui UI updates live.
fn subscribe_backend_events(app: &AppHandle) {
    app.listen("model-state-changed", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            push_event(BackendEvent::ModelStateChanged {
                event_type: v["event_type"].as_str().unwrap_or("").to_string(),
                model_id: v["model_id"].as_str().map(str::to_string),
                error: v["error"].as_str().map(str::to_string),
            });
        }
    });

    app.listen("model-download-progress", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            let model_id = v["model_id"].as_str().unwrap_or("").to_string();
            let downloaded = v["downloaded"].as_u64().unwrap_or(0);
            let total = v["total"].as_u64().unwrap_or(0);
            let bytes_per_sec = v["bytes_per_sec"].as_f64().unwrap_or(0.0);
            let pct = v["percentage"]
                .as_f64()
                .map(|x| (x as f32) / 100.0)
                .unwrap_or_else(|| {
                    if total > 0 {
                        (downloaded as f64 / total as f64) as f32
                    } else {
                        0.0
                    }
                });
            push_event(BackendEvent::ModelDownloadProgress(DownloadProgressInfo {
                model_id,
                downloaded,
                total,
                bytes_per_sec,
                percentage: pct.clamp(0.0, 1.0),
            }));
        }
    });

    app.listen("model-download-complete", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            let id = v["model_id"]
                .as_str()
                .or_else(|| v.as_str())
                .unwrap_or("")
                .to_string();
            push_event(BackendEvent::ModelDownloadFinished {
                model_id: id,
                error: None,
            });
        } else {
            push_event(BackendEvent::ModelDownloadFinished {
                model_id: String::new(),
                error: None,
            });
        }
    });

    app.listen("model-download-failed", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            push_event(BackendEvent::ModelDownloadFinished {
                model_id: v["model_id"].as_str().unwrap_or("").to_string(),
                error: Some(
                    v["error"]
                        .as_str()
                        .unwrap_or("Download failed")
                        .to_string(),
                ),
            });
        }
    });

    app.listen("model-download-cancelled", |ev| {
        let model_id = serde_json::from_str::<serde_json::Value>(ev.payload())
            .ok()
            .and_then(|v| v.as_str().or_else(|| v["model_id"].as_str()).map(str::to_string))
            .unwrap_or_default();
        push_event(BackendEvent::ModelDownloadFinished {
            model_id,
            error: None,
        });
    });

    app.listen("log://log", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            let level = match v["level"].as_u64() {
                Some(1) => log::Level::Error,
                Some(2) => log::Level::Warn,
                Some(3) => log::Level::Info,
                Some(4) => log::Level::Debug,
                Some(5) => log::Level::Trace,
                _ => match v["level"].as_str() {
                    Some("ERROR") | Some("error") => log::Level::Error,
                    Some("WARN") | Some("warn") => log::Level::Warn,
                    Some("INFO") | Some("info") => log::Level::Info,
                    Some("TRACE") | Some("trace") => log::Level::Trace,
                    _ => log::Level::Debug,
                },
            };
            let target = v["target"].as_str().unwrap_or("Saystroke");
            let message = v["message"].as_str().unwrap_or("").trim().to_string();
            if !message.is_empty() {
                append_log(level, target, message);
            }
        }
    });

    app.listen("model-deleted", |_| {
        push_event(BackendEvent::SettingsChanged);
    });

    app.listen("models-updated", |_| {
        push_event(BackendEvent::SettingsChanged);
    });

    app.listen("settings-changed", |_| {
        push_event(BackendEvent::SettingsChanged);
    });

    app.listen("notices-changed", |ev| {
        if let Ok(v) = serde_json::from_str::<notices::NoticesChanged>(ev.payload()) {
            push_event(BackendEvent::NoticesChanged {
                notices: v.notices,
                raised: v.raised,
            });
        }
    });

    app.listen("history-update-payload", |_| {
        push_event(BackendEvent::HistoryChanged);
    });

    app.listen("theme-changed", |ev| {
        if let Ok(t) = serde_json::from_str::<Theme>(ev.payload()) {
            push_event(BackendEvent::ThemeUpdated(t));
        }
    });

    app.listen("stream-text-event", |ev| {
        if let Ok(v) = serde_json::from_str::<transcription::StreamTextEvent>(ev.payload()) {
            push_event(BackendEvent::StreamText {
                committed: v.committed,
                tentative: v.tentative,
            });
        }
    });

    app.listen("stream-phase-event", |ev| {
        if let Ok(v) = serde_json::from_str::<transcription::StreamPhaseEvent>(ev.payload()) {
            push_event(BackendEvent::StreamPhase {
                phase: v.phase,
                kind: v.kind,
            });
        }
    });

    app.listen("transcription-job", |ev| {
        if let Ok(job) = serde_json::from_str::<TranscriptionJob>(ev.payload()) {
            push_event(BackendEvent::JobUpdated(job));
        }
    });

    app.listen("handy-keys-event", |ev| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) {
            let modifiers = v["modifiers"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let key = v["key"].as_str().map(str::to_string);
            let is_key_down = v["is_key_down"].as_bool().unwrap_or(false);
            let hotkey_string = v["hotkey_string"].as_str().unwrap_or("").to_string();
            push_event(BackendEvent::ShortcutKeyEvent {
                modifiers,
                key,
                is_key_down,
                hotkey_string,
            });
        }
    });
}

/// Async full snapshot refresh run off the UI thread.
pub fn refresh_snapshot_async() {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

fn build_snapshot(app: &AppHandle) -> AppSnapshot {
    let settings = settings::get_settings(app);
    let (models, retired_models, detector_dl) = app
        .try_state::<Arc<ModelManager>>()
        .map(|mm| {
            (
                mm.get_available_models(),
                mm.get_retired_models(),
                mm.language_detector_path().is_some(),
            )
        })
        .unwrap_or_default();

    let fetch_limit = HISTORY_FETCH_LIMIT.load(Ordering::Relaxed);
    let (history, has_more_history) = app
        .try_state::<Arc<HistoryManager>>()
        .map(|hm| {
            let hm = hm.inner().clone();
            // `HistoryManager::get_history_entries` caps each query at 100 rows,
            // so walk cursors to fulfill `fetch_limit` accurately past 100 entries.
            let mut collected: Vec<HistoryEntry> = Vec::new();
            let mut cursor: Option<i64> = None;
            let mut more = true;
            while collected.len() < fetch_limit && more {
                let want = (fetch_limit - collected.len()).min(80);
                match tauri::async_runtime::block_on(hm.get_history_entries(cursor, Some(want))) {
                    Ok(page) => {
                        more = page.has_more;
                        cursor = page.entries.last().map(|e| e.id);
                        if page.entries.is_empty() {
                            more = false;
                            break;
                        }
                        collected.extend(page.entries);
                    }
                    Err(_) => {
                        more = false;
                        break;
                    }
                }
            }
            (collected, more)
        })
        .unwrap_or_default();

    let microphones = handy_recorder::list_input_devices()
        .map(|devs| {
            let mut out = vec![AudioDevice {
                index: "default".into(),
                name: "Default".into(),
                is_default: true,
            }];
            out.extend(
                devs.into_iter()
                    .filter(|d| !d.is_monitor)
                    .map(|d| AudioDevice {
                        index: d.id,
                        name: d.name,
                        is_default: false,
                    }),
            );
            out
        })
        .unwrap_or_else(|_| {
            vec![AudioDevice {
                index: "default".into(),
                name: "Default".into(),
                is_default: true,
            }]
        });

    let output_devices = crate::audio_toolkit::audio::list_output_devices()
        .map(|devs| {
            let mut out = vec![AudioDevice {
                index: "default".into(),
                name: "Default".into(),
                is_default: true,
            }];
            out.extend(devs.into_iter().map(|d| AudioDevice {
                index: d.index,
                name: d.name,
                is_default: false,
            }));
            out
        })
        .unwrap_or_else(|_| {
            vec![AudioDevice {
                index: "default".into(),
                name: "Default".into(),
                is_default: true,
            }]
        });

    let active_notices = app
        .try_state::<NoticeStore>()
        .map(|ns| notices::get_active_notices(ns))
        .unwrap_or_default();

    let (loaded_model, bound_backend, accelerators) = app
        .try_state::<Arc<TranscriptionManager>>()
        .map(|tm| {
            (
                tm.get_current_model(),
                tm.current_backend(),
                transcription::get_available_accelerators(&tm),
            )
        })
        .unwrap_or_else(|| {
            (
                None,
                None,
                AvailableAccelerators {
                    transcribe: vec!["auto".into(), "cpu".into()],
                    gpu_devices: Vec::new(),
                },
            )
        });

    let is_recording = app
        .try_state::<Arc<AudioRecordingManager>>()
        .map(|rm| rm.is_recording())
        .unwrap_or(false);

    let app_data_dir = crate::portable::app_data_dir(app)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let log_dir = crate::portable::app_log_dir(app)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let custom_sounds = (
        crate::audio_feedback::custom_sound_exists(app, "start"),
        crate::audio_feedback::custom_sound_exists(app, "stop"),
    );
    let no_tray_flag = app
        .try_state::<crate::CliArgs>()
        .map(|a| a.no_tray)
        .unwrap_or(false);

    let stats = crate::stats::load_snapshot(app);
    AppSnapshot {
        settings,
        models,
        retired_models,
        language_detector_downloaded: detector_dl,
        history,
        has_more_history,
        stats,
        microphones,
        output_devices,
        active_notices,
        loaded_model,
        bound_backend,
        is_recording,
        accelerators,
        typing_tools: shortcut::get_available_typing_tools(),
        win_mic_permission: crate::commands::audio::get_windows_microphone_permission_status(),
        app_data_dir,
        log_dir,
        is_portable: crate::portable::is_portable(),
        no_tray_flag,
        is_laptop: cfg!(target_os = "macos"),
        apple_intel_available: crate::commands::check_apple_intelligence_available(),
        custom_sounds,
    }
}

/// Run a closure against the real `AppHandle` on a worker thread and refresh the snapshot.
pub fn run_action<F>(f: F)
where
    F: FnOnce(AppHandle) -> Result<(), String> + Send + 'static,
{
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up...".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match f(app.clone()) {
            Ok(()) => {}
            Err(err) => {
                push_event(BackendEvent::ActionFeedback {
                    ok: false,
                    message: err,
                });
            }
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

/// Run an action with a success toast message.
pub fn run_action_with_toast<F>(success_msg: impl Into<String>, f: F)
where
    F: FnOnce(AppHandle) -> Result<(), String> + Send + 'static,
{
    let success_msg = success_msg.into();
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match f(app.clone()) {
            Ok(()) => push_event(BackendEvent::ActionFeedback {
                ok: true,
                message: success_msg,
            }),
            Err(err) => push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: err,
            }),
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

/// Run a fast settings mutation serialized through `SETTINGS_TX_LOCK` so rapid
/// toggles or dropdown changes never clobber one another with stale snapshots.
pub fn run_settings_action<F>(f: F)
where
    F: FnOnce(AppHandle) -> Result<(), String> + Send + 'static,
{
    run_action(move |app| {
        let _guard = settings_tx_lock().lock().unwrap_or_else(|e| e.into_inner());
        f(app)
    });
}

// === High-level UI action helpers wired to Saystroke's real backend ===

pub fn toggle_dictation() {
    if let Some(app) = app_handle() {
        let app = app.clone();
        std::thread::spawn(move || {
            signal_handle::send_transcription_input(&app, "transcribe", "NativeUI");
            let snap = build_snapshot(&app);
            push_event(BackendEvent::SnapshotLoaded(snap));
        });
    }
}

pub fn cancel_operation() {
    if let Some(app) = app_handle() {
        let app = app.clone();
        std::thread::spawn(move || {
            utils::cancel_current_operation(&app);
            let snap = build_snapshot(&app);
            push_event(BackendEvent::SnapshotLoaded(snap));
        });
    }
}

pub fn start_shortcut_recording(binding_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match settings::get_settings(&app).keyboard_implementation {
            settings::KeyboardImplementation::HandyKeys => {
                if let Err(err) =
                    crate::shortcut::handy_keys::start_handy_keys_recording(app, binding_id)
                {
                    push_event(BackendEvent::ShortcutRecordingFailed(err));
                }
            }
            settings::KeyboardImplementation::Tauri => {
                // Capture runs directly in egui when Tauri backend is active; suspend global hotkeys first.
                crate::shortcut::suspend_all_shortcuts(&app);
            }
            settings::KeyboardImplementation::None => {
                push_event(BackendEvent::ShortcutRecordingFailed(
                    "Global shortcuts are disabled (CLI only).".into(),
                ));
            }
        }
    });
}

pub fn stop_shortcut_recording() {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match settings::get_settings(&app).keyboard_implementation {
            settings::KeyboardImplementation::HandyKeys => {
                let _ = crate::shortcut::handy_keys::stop_handy_keys_recording(app);
            }
            settings::KeyboardImplementation::Tauri => {
                crate::shortcut::resume_all_shortcuts(&app);
            }
            settings::KeyboardImplementation::None => {}
        }
    });
}

pub fn commit_shortcut_binding(binding_id: String, binding: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match settings::get_settings(&app).keyboard_implementation {
            settings::KeyboardImplementation::HandyKeys => {
                let _ = crate::shortcut::handy_keys::stop_handy_keys_recording(app.clone());
            }
            settings::KeyboardImplementation::Tauri => {
                crate::shortcut::resume_all_shortcuts(&app);
            }
            settings::KeyboardImplementation::None => {}
        }
        let res = shortcut::change_binding(app.clone(), binding_id, binding.clone());
        match res {
            Ok(resp) => {
                let val = serde_json::to_value(&resp).unwrap_or_default();
                if val["success"].as_bool() == Some(true) {
                    push_event(BackendEvent::ActionFeedback {
                        ok: true,
                        message: format!("Shortcut set to {}", binding.replace('+', " + ").to_uppercase()),
                    });
                } else {
                    let msg = val["error"]
                        .as_str()
                        .unwrap_or("Failed to register shortcut")
                        .to_string();
                    push_event(BackendEvent::ActionFeedback { ok: false, message: msg });
                }
            }
            Err(err) => {
                push_event(BackendEvent::ActionFeedback { ok: false, message: err });
            }
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

pub fn reset_shortcut_binding(binding_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        match shortcut::reset_binding(app.clone(), binding_id) {
            Ok(resp) => {
                let val = serde_json::to_value(&resp).unwrap_or_default();
                if val["success"].as_bool() == Some(true) {
                    push_event(BackendEvent::ActionFeedback {
                        ok: true,
                        message: "Shortcut reset to default".into(),
                    });
                } else {
                    let msg = val["error"]
                        .as_str()
                        .unwrap_or("Failed to reset shortcut")
                        .to_string();
                    push_event(BackendEvent::ActionFeedback { ok: false, message: msg });
                }
            }
            Err(err) => {
                push_event(BackendEvent::ActionFeedback { ok: false, message: err });
            }
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

pub fn initialize_post_onboarding() {
    if POST_ONBOARDING_INIT.swap(true, Ordering::SeqCst) {
        return;
    }
    run_action(|app| {
        let _ = crate::commands::initialize_enigo(app.clone());
        let _ = crate::commands::initialize_shortcuts(app);
        Ok(())
    });
}

pub fn complete_onboarding() {
    run_action_with_toast("Welcome to Saystroke", |app| {
        crate::commands::complete_onboarding(app.clone())?;
        let _ = crate::commands::initialize_enigo(app.clone());
        let _ = crate::commands::initialize_shortcuts(app);
        Ok(())
    });
}

pub fn select_model(model_id: String) {
    run_action_with_toast("Active model updated", move |app| {
        // Validate and load the local model BEFORE switching away from Cloud mode
        // so a failed load never leaves the app stuck in an empty Local state.
        crate::commands::models::switch_active_model(&app, &model_id)?;
        update_settings(&app, |s| {
            s.stt_mode = settings::SttMode::Local;
        });
        tray::update_tray_menu(&app);
        Ok(())
    });
}

pub fn download_model(model_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    tauri::async_runtime::spawn(async move {
        let mm = app.state::<Arc<ModelManager>>().inner().clone();
        if let Err(e) = mm.download_model(&model_id).await {
            push_event(BackendEvent::ModelDownloadFinished {
                model_id,
                error: Some(e.to_string()),
            });
        }
        refresh_snapshot_async();
    });
}

pub fn download_language_detector() {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    tauri::async_runtime::spawn(async move {
        let mm = app.state::<Arc<ModelManager>>().inner().clone();
        if let Err(e) = mm.download_language_detector().await {
            let err_msg = e.to_string();
            push_event(BackendEvent::ModelDownloadFinished {
                model_id: crate::managers::model::LANGUAGE_DETECTOR_ID.to_string(),
                error: Some(err_msg.clone()),
            });
            push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: format!("Language detector download failed: {err_msg}"),
            });
        }
        refresh_snapshot_async();
    });
}

pub fn cancel_download(model_id: String) {
    run_action(move |app| {
        let mm = app.state::<Arc<ModelManager>>();
        mm.cancel_download(&model_id).map_err(|e| e.to_string())
    });
}

pub fn delete_model(model_id: String) {
    run_action_with_toast("Model deleted", move |app| {
        let mm = app.state::<Arc<ModelManager>>().inner().clone();
        let tm = app.state::<Arc<TranscriptionManager>>().inner().clone();
        let s = settings::get_settings(&app);
        if s.selected_model == model_id {
            tm.ensure_model_unlocked()?;
            let _ = tm.unload_model();
            update_settings(&app, |s| {
                if s.selected_model == model_id {
                    s.selected_model.clear();
                }
            });
        }
        mm.delete_model(&model_id).map_err(|e| e.to_string())
    });
}

pub fn delete_retired_model(model_id: String) {
    run_action_with_toast("Retired model removed", move |app| {
        let mm = app.state::<Arc<ModelManager>>();
        mm.delete_retired_model(&model_id).map_err(|e| e.to_string())
    });
}

pub fn rescan_local_models() {
    run_action_with_toast("Local models rescanned", |app| {
        let mm = app.state::<Arc<ModelManager>>();
        mm.rescan_local_models().map_err(|e| e.to_string())
    });
}

pub fn toggle_history_saved(id: i64) {
    run_action(move |app| {
        let hm = app.state::<Arc<HistoryManager>>().inner().clone();
        tauri::async_runtime::block_on(hm.toggle_saved_status(id)).map_err(|e| e.to_string())
    });
}

pub fn delete_history_entry(id: i64) {
    stop_history_audio_if(Some(id));
    push_event(BackendEvent::JobRemoved(id));
    run_action_with_toast("Entry deleted", move |app| {
        let jobs = app.state::<Arc<TranscriptionJobManager>>().inner().clone();
        jobs.cancel(id);
        let hm = app.state::<Arc<HistoryManager>>().inner().clone();
        tauri::async_runtime::block_on(hm.delete_entry(id)).map_err(|e| e.to_string())
    });
}

pub fn clear_all_history() {
    stop_history_audio_if(None);
    run_action_with_toast("All history cleared", move |app| {
        let hm = app.state::<Arc<HistoryManager>>().inner().clone();
        let jobs = app.state::<Arc<TranscriptionJobManager>>().inner().clone();
        let (ids, _deleted) = hm.clear_all_entries().map_err(|e| e.to_string())?;
        for id in ids {
            jobs.cancel(id);
            push_event(BackendEvent::JobRemoved(id));
        }
        Ok(())
    });
}

pub fn retry_history_entry(id: i64) {
    run_action_with_toast("Queued for re-transcription", move |app| {
        let jobs = app.state::<Arc<TranscriptionJobManager>>();
        jobs.retry(id);
        Ok(())
    });
}

pub fn cancel_history_entry(id: i64) {
    run_action(move |app| {
        let jobs = app.state::<Arc<TranscriptionJobManager>>();
        jobs.cancel(id);
        Ok(())
    });
}

pub fn transcribe_file(path: PathBuf) {
    run_action_with_toast("File queued for transcription", move |app| {
        let jobs = app.state::<Arc<TranscriptionJobManager>>().inner().clone();
        jobs.transcribe_file(path).map(|_| ()).map_err(|e| e.to_string())
    });
}

pub fn load_more_history() {
    HISTORY_FETCH_LIMIT.fetch_add(80, Ordering::Relaxed);
    refresh_snapshot_async();
}

fn stop_history_audio_if(only_id: Option<i64>) {
    let slot = ACTIVE_PLAYBACK.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    let should_stop = match (&*guard, only_id) {
        (Some((cur, _)), Some(id)) => *cur == id,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if should_stop {
        if let Some((_, stop)) = guard.take() {
            stop.store(true, Ordering::Release);
            push_event(BackendEvent::PlaybackChanged(None));
        }
    }
}

pub fn toggle_history_audio(entry_id: i64, file_name: String) {
    static PLAYBACK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // Clicking the currently playing row stops it immediately.
    let was_same = {
        let slot = ACTIVE_PLAYBACK.get_or_init(|| Mutex::new(None));
        let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().is_some_and(|(cur, _)| *cur == entry_id)
    };
    let my_seq = PLAYBACK_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
    stop_history_audio_if(None);
    if was_same {
        return;
    }

    run_action(move |app| {
        if PLAYBACK_SEQ.load(Ordering::Acquire) != my_seq {
            return Ok(());
        }
        let hm = app.state::<Arc<HistoryManager>>();
        let path = hm.get_audio_file_path(&file_name);
        if !path.exists() {
            return Err("Recording file is no longer on disk".into());
        }
        let stop_flag = Arc::new(AtomicBool::new(false));
        {
            let slot = ACTIVE_PLAYBACK.get_or_init(|| Mutex::new(None));
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            if PLAYBACK_SEQ.load(Ordering::Acquire) != my_seq {
                return Ok(());
            }
            if let Some((_, prev)) = guard.take() {
                prev.store(true, Ordering::Release);
            }
            *guard = Some((entry_id, Arc::clone(&stop_flag)));
        }
        push_event(BackendEvent::PlaybackChanged(Some(entry_id)));

        let stop_for_thread = Arc::clone(&stop_flag);
        std::thread::spawn(move || {
            let clear_active = || {
                let slot = ACTIVE_PLAYBACK.get_or_init(|| Mutex::new(None));
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                if guard.as_ref().is_some_and(|(_, f)| Arc::ptr_eq(f, &stop_for_thread)) {
                    guard.take();
                    push_event(BackendEvent::PlaybackChanged(None));
                }
            };
            let file = match std::fs::File::open(&path) {
                Ok(f) => f,
                Err(e) => {
                    clear_active();
                    push_event(BackendEvent::ActionFeedback {
                        ok: false,
                        message: format!("Could not open recording: {e}"),
                    });
                    return;
                }
            };
            let mut sink = match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(s) => s,
                Err(e) => {
                    clear_active();
                    push_event(BackendEvent::ActionFeedback {
                        ok: false,
                        message: format!("Audio playback unavailable: {e}"),
                    });
                    return;
                }
            };
            sink.log_on_drop(false);
            let Ok(player) = rodio::play(sink.mixer(), file) else {
                clear_active();
                push_event(BackendEvent::ActionFeedback {
                    ok: false,
                    message: "Could not decode recording audio".into(),
                });
                return;
            };
            while !player.empty() {
                if stop_for_thread.load(Ordering::Acquire) {
                    player.stop();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            clear_active();
        });
        Ok(())
    });
}

pub fn dismiss_notice(source: NoticeSource, code: NoticeCode) {
    run_action(move |app| {
        notices::dismiss_notice(app, source, code);
        Ok(())
    });
}

pub fn play_test_sound(kind: &'static str) {
    run_action(move |app| {
        let st = if kind == "start" {
            crate::audio_feedback::SoundType::Start
        } else {
            crate::audio_feedback::SoundType::Stop
        };
        crate::audio_feedback::play_test_sound(&app, st);
        Ok(())
    });
}

pub fn set_custom_sound(kind: &'static str, source: PathBuf) {
    let label = if kind == "start" {
        "Custom start sound saved"
    } else {
        "Custom stop sound saved"
    };
    run_action_with_toast(label, move |app| {
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| crate::audio_feedback::CUSTOM_SOUND_EXTENSIONS.contains(&e.as_str()))
            .ok_or_else(|| {
                "Unsupported audio format. Choose a WAV, MP3, or FLAC file.".to_string()
            })?;
        let dest_name = format!("custom_{kind}.{ext}");
        let dest = crate::portable::resolve_app_data(&app, &dest_name)
            .map_err(|e| format!("Could not resolve data path: {e}"))?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create data directory: {e}"))?;
        }
        // Write via a sibling temp file so self-selection or copy failures
        // never truncate or lose an existing custom chime.
        let tmp = dest.with_extension(format!("{ext}.tmp"));
        std::fs::copy(&source, &tmp).map_err(|e| format!("Could not copy sound file: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Could not save sound file: {e}"));
        }
        // Remove stale files with other extensions so resolution stays deterministic.
        for other_ext in crate::audio_feedback::CUSTOM_SOUND_EXTENSIONS {
            if *other_ext == ext.as_str() {
                continue;
            }
            if let Ok(stale) =
                crate::portable::resolve_app_data(&app, &format!("custom_{kind}.{other_ext}"))
            {
                if stale.exists() {
                    if let Err(e) = std::fs::remove_file(&stale) {
                        log::warn!(
                            "Failed to remove stale custom sound '{}': {e}",
                            stale.display()
                        );
                    }
                }
            }
        }
        Ok(())
    });
}

pub fn set_microphone(name: String) {
    run_action(move |app| {
        update_settings(&app, |s| {
            s.selected_microphone = if name == "default" { None } else { Some(name) };
        });
        let rm = app.state::<Arc<AudioRecordingManager>>().inner().clone();
        rm.update_selected_device().map_err(|e| e.to_string())
    });
}

pub fn set_output_device(name: String) {
    run_action(move |app| {
        update_settings(&app, |s| {
            s.selected_output_device = if name == "default" { None } else { Some(name) };
        });
        Ok(())
    });
}

pub fn set_always_on_mic(always_on: bool) {
    static MIC_MODE_LOCK: Mutex<()> = Mutex::new(());
    run_action(move |app| {
        let _guard = MIC_MODE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        update_settings(&app, |s| {
            s.always_on_microphone = always_on;
        });
        let rm = app.state::<Arc<AudioRecordingManager>>().inner().clone();
        let mode = if always_on {
            crate::managers::audio::MicrophoneMode::AlwaysOn
        } else {
            crate::managers::audio::MicrophoneMode::OnDemand
        };
        rm.update_mode(mode).map_err(|e| e.to_string())
    });
}

pub fn add_custom_word(word: String) {
    let trimmed = word.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let res = {
            let _guard = settings_tx_lock().lock().unwrap_or_else(|e| e.into_inner());
            let mut words = settings::get_settings(&app).custom_words;
            if words.contains(&trimmed) {
                Ok(false)
            } else {
                words.push(trimmed);
                shortcut::update_custom_words(app.clone(), words).map(|()| true)
            }
        };
        match res {
            Ok(true) => push_event(BackendEvent::ActionFeedback {
                ok: true,
                message: "Added to Dictionary".into(),
            }),
            Ok(false) => {}
            Err(err) => push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: err,
            }),
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

pub fn remove_custom_word(word: String) {
    run_action_with_toast("Removed from Dictionary", move |app| {
        let _guard = settings_tx_lock().lock().unwrap_or_else(|e| e.into_inner());
        let mut words = settings::get_settings(&app).custom_words;
        words.retain(|x| x != &word);
        shortcut::update_custom_words(app, words)
    });
}

pub fn set_theme(theme: Theme) {
    // Update UI immediately (0ms lag) before persisting on worker thread
    push_event(BackendEvent::ThemeUpdated(theme));
    let val = match theme {
        Theme::System => "system",
        Theme::Light => "light",
        Theme::Dark => "dark",
    }
    .to_string();
    run_action(move |app| shortcut::change_theme_setting(app, val));
}

pub fn set_log_level(level: LogLevel) {
    run_action(move |app| crate::commands::set_log_level(app, level));
}

pub fn set_unload_timeout(timeout: ModelUnloadTimeout) {
    run_action(move |app| {
        crate::commands::transcription::set_model_unload_timeout(app, timeout);
        Ok(())
    });
}

pub fn unload_model_now() {
    run_action_with_toast("Model unloaded", |app| {
        let tm = app.state::<Arc<TranscriptionManager>>();
        tm.ensure_model_unlocked()?;
        tm.request_unload();
        Ok(())
    });
}

pub fn fetch_post_process_models(provider_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    tauri::async_runtime::spawn(async move {
        let res = shortcut::fetch_post_process_models(app, provider_id.clone()).await;
        push_event(BackendEvent::FetchedPostProcessModels {
            provider_id,
            silent: false,
            result: res,
        });
    });
}

/// Fetch all live models using the modal's draft key / URL without mutating
/// saved provider settings or switching the active provider.
pub fn fetch_post_process_models_draft(
    provider_id: String,
    base_url: Option<String>,
    api_format: Option<settings::PostProcessApiFormat>,
    api_key: String,
    silent: bool,
) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    let key_trimmed = api_key.trim().to_string();
    let url_trimmed = base_url.map(|u| u.trim().to_string());
    tauri::async_runtime::spawn(async move {
        let s = settings::get_settings(&app);
        let Some(mut pr) = s
            .post_process_providers
            .iter()
            .find(|p| p.id == provider_id)
            .cloned()
        else {
            push_event(BackendEvent::FetchedPostProcessModels {
                provider_id: provider_id.clone(),
                silent,
                result: Err(format!("Provider '{provider_id}' not found")),
            });
            return;
        };
        if pr.id == settings::APPLE_INTELLIGENCE_PROVIDER_ID {
            let result = shortcut::fetch_post_process_models(app, provider_id.clone()).await;
            push_event(BackendEvent::FetchedPostProcessModels {
                provider_id,
                silent,
                result,
            });
            return;
        }
        if let Some(url) = url_trimmed {
            if !url.is_empty() {
                pr.base_url = url;
            }
        }
        if let Some(fmt) = api_format {
            if pr.id == "custom" {
                pr.api_format = fmt;
            }
        }
        let is_local = crate::stt_client::is_localhost_url(&pr.base_url);
        if !is_local && key_trimmed.is_empty() {
            push_event(BackendEvent::FetchedPostProcessModels {
                provider_id,
                silent,
                result: Err(format!(
                    "API key is required for {}. Add a key first to load all live models.",
                    pr.label
                )),
            });
            return;
        }
        static PP_FETCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let my_seq = PP_FETCH_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
        let result = crate::llm_client::fetch_models(&pr, key_trimmed).await;
        // Drop stale responses superseded by a newer fetch.
        if PP_FETCH_SEQ.load(Ordering::Acquire) != my_seq {
            return;
        }
        push_event(BackendEvent::FetchedPostProcessModels {
            provider_id,
            silent,
            result,
        });
    });
}

fn sync_post_process_shortcut(
    app: &AppHandle,
    prev_enabled: bool,
    next_enabled: bool,
    binding: Option<settings::ShortcutBinding>,
) {
    if prev_enabled == next_enabled {
        return;
    }
    if let Some(binding) = binding {
        if next_enabled {
            if let Err(e) = shortcut::register_shortcut(app, binding) {
                log::warn!("Failed to register post-processing shortcut: {e}");
            }
        } else if let Err(e) = shortcut::unregister_shortcut(app, binding) {
            log::warn!("Failed to unregister post-processing shortcut: {e}");
        }
    }
    crate::secure_input::reconcile_fallback(app);
}

pub fn activate_post_process_provider(provider_id: String, label: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let res = update_settings(&app, |s| {
            if !s.post_process_providers.iter().any(|p| p.id == provider_id) {
                return Err(format!("AI provider '{provider_id}' not found"));
            }
            let prev_enabled = s.post_process_enabled;
            s.post_process_provider_id = provider_id.clone();
            s.post_process_enabled = true;
            if s.post_process_selected_prompt_id.is_none() {
                s.post_process_selected_prompt_id =
                    s.post_process_prompts.first().map(|p| p.id.clone());
            }
            let binding = s.bindings.get("transcribe_with_post_process").cloned();
            Ok((prev_enabled, binding))
        });
        match res {
            Ok((prev_enabled, binding)) => {
                sync_post_process_shortcut(&app, prev_enabled, true, binding);
                push_event(BackendEvent::ActionFeedback {
                    ok: true,
                    message: format!("Style provider set to {label}"),
                });
            }
            Err(err) => push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: err,
            }),
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

pub fn remove_post_process_provider(provider_id: String) {
    run_action_with_toast("Provider removed", move |app| {
        let (prev_enabled, next_enabled, binding) = update_settings(&app, |s| {
            let prev_enabled = s.post_process_enabled;
            s.post_process_api_keys.insert(provider_id.clone(), String::new());
            s.post_process_models.remove(&provider_id);
            s.post_process_provider_states.remove(&provider_id);
            if provider_id == "custom" {
                if let Some(pr) = s.post_process_providers.iter_mut().find(|p| p.id == "custom") {
                    pr.base_url = "http://localhost:11434/v1".to_string();
                }
            }
            if s.post_process_provider_id == provider_id {
                s.post_process_enabled = false;
            }
            let next_enabled = s.post_process_enabled;
            let binding = s.bindings.get("transcribe_with_post_process").cloned();
            (prev_enabled, next_enabled, binding)
        });
        sync_post_process_shortcut(&app, prev_enabled, next_enabled, binding);
        Ok(())
    });
}

pub fn test_existing_post_process_provider(provider_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let s = settings::get_settings(&app);
        let Some(pr) = s.post_process_providers.iter().find(|p| p.id == provider_id).cloned() else {
            push_event(BackendEvent::PostProcessTestResult {
                provider_id: provider_id.clone(),
                result: Err(format!("Provider '{provider_id}' not found")),
            });
            return;
        };
        let key = s.post_process_api_keys.get(&provider_id).cloned().unwrap_or_default();
        let pid_state = provider_id.clone();
        tauri::async_runtime::spawn(async move {
            let res = if pr.id == settings::APPLE_INTELLIGENCE_PROVIDER_ID {
                if crate::commands::check_apple_intelligence_available() {
                    Ok("Apple Intelligence ready".to_string())
                } else {
                    Err("Apple Intelligence is unavailable on this device.".to_string())
                }
            } else {
                crate::llm_client::fetch_models(&pr, key)
                    .await
                    .map(|models| {
                        if models.is_empty() {
                            "Connection succeeded".to_string()
                        } else {
                            format!("Connected ({} models available)", models.len())
                        }
                    })
            };
            update_settings(&app, |s2| {
                s2.post_process_provider_states.insert(
                    pid_state.clone(),
                    if res.is_ok() { "tested" } else { "failed" }.to_string(),
                );
            });
            refresh_snapshot_async();
            push_event(BackendEvent::PostProcessTestResult {
                provider_id: pid_state,
                result: res,
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub fn save_post_process_config(
    provider_id: String,
    base_url: Option<String>,
    api_format: Option<settings::PostProcessApiFormat>,
    api_key: String,
    model: String,
    reasoning_effort: settings::ReasoningEffort,
    enable_on_save: bool,
    run_test: bool,
) {
    let url_trimmed = base_url.map(|u| u.trim().to_string());
    let key_trimmed = api_key.trim().to_string();
    let model_trimmed = model.trim().to_string();

    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        // Validate against a draft clone first so failed Test & Save never
        // clobbers previously working saved credentials or URL.
        let s_snap = settings::get_settings(&app);
        let Some(mut pr_draft) = s_snap
            .post_process_providers
            .iter()
            .find(|p| p.id == provider_id)
            .cloned()
        else {
            push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: format!("Provider '{provider_id}' not found"),
            });
            return;
        };
        if let Some(ref url) = url_trimmed {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                push_event(BackendEvent::PostProcessTestResult {
                    provider_id,
                    result: Err("Base URL must start with http:// or https://".to_string()),
                });
                return;
            }
            pr_draft.base_url = url.clone();
        }
        if let Some(fmt) = api_format {
            if pr_draft.id == "custom" {
                pr_draft.api_format = fmt;
            }
        }
        let is_local = crate::stt_client::is_localhost_url(&pr_draft.base_url)
            || pr_draft.id == settings::APPLE_INTELLIGENCE_PROVIDER_ID;
        if !is_local && key_trimmed.is_empty() {
            push_event(BackendEvent::PostProcessTestResult {
                provider_id,
                result: Err("API key is empty.".to_string()),
            });
            return;
        }

        if run_test {
            let pid_done = pr_draft.id.clone();
            let url_to_save = url_trimmed.clone();
            let key_to_save = key_trimmed.clone();
            let model_to_save = model_trimmed.clone();
            tauri::async_runtime::spawn(async move {
                let res = if pr_draft.id == settings::APPLE_INTELLIGENCE_PROVIDER_ID {
                    if crate::commands::check_apple_intelligence_available() {
                        Ok("Apple Intelligence ready".to_string())
                    } else {
                        Err("Apple Intelligence is unavailable on this device.".to_string())
                    }
                } else {
                    crate::llm_client::fetch_models(&pr_draft, key_to_save.clone())
                        .await
                        .map(|models| {
                            if models.is_empty() {
                                "Connection succeeded".to_string()
                            } else {
                                format!("Connected ({} models available)", models.len())
                            }
                        })
                };
                if res.is_ok() {
                    let (prev_enabled, next_enabled, binding) = update_settings(&app, |s2| {
                        let prev_enabled = s2.post_process_enabled;
                        if let Some(pr) = s2.post_process_providers.iter_mut().find(|p| p.id == pid_done) {
                            if let Some(ref url) = url_to_save {
                                pr.base_url = url.clone();
                            }
                            if let Some(fmt) = api_format {
                                if pr.id == "custom" {
                                    pr.api_format = fmt;
                                }
                            }
                        }
                        s2.post_process_api_keys.insert(pid_done.clone(), key_to_save);
                        s2.post_process_models.insert(pid_done.clone(), model_to_save);
                        s2.post_process_reasoning_efforts
                            .insert(pid_done.clone(), reasoning_effort);
                        s2.post_process_provider_states
                            .insert(pid_done.clone(), "tested".to_string());
                        s2.post_process_provider_id = pid_done.clone();
                        if enable_on_save {
                            s2.post_process_enabled = true;
                            if s2.post_process_selected_prompt_id.is_none() {
                                s2.post_process_selected_prompt_id =
                                    s2.post_process_prompts.first().map(|p| p.id.clone());
                            }
                        }
                        let next_enabled = s2.post_process_enabled;
                        let binding = s2.bindings.get("transcribe_with_post_process").cloned();
                        (prev_enabled, next_enabled, binding)
                    });
                    sync_post_process_shortcut(&app, prev_enabled, next_enabled, binding);
                    refresh_snapshot_async();
                }
                push_event(BackendEvent::PostProcessTestResult {
                    provider_id: pid_done,
                    result: res,
                });
            });
        } else {
            let (prev_enabled, next_enabled, binding) = update_settings(&app, |s| {
                let prev_enabled = s.post_process_enabled;
                if let Some(pr) = s.post_process_providers.iter_mut().find(|p| p.id == provider_id) {
                    if let Some(ref url) = url_trimmed {
                        pr.base_url = url.clone();
                    }
                    if let Some(fmt) = api_format {
                        if pr.id == "custom" {
                            pr.api_format = fmt;
                        }
                    }
                }
                s.post_process_api_keys.insert(provider_id.clone(), key_trimmed);
                s.post_process_models.insert(provider_id.clone(), model_trimmed);
                s.post_process_reasoning_efforts
                    .insert(provider_id.clone(), reasoning_effort);
                s.post_process_provider_states
                    .insert(provider_id.clone(), "not_tested".to_string());
                s.post_process_provider_id = provider_id.clone();
                if enable_on_save {
                    s.post_process_enabled = true;
                    if s.post_process_selected_prompt_id.is_none() {
                        s.post_process_selected_prompt_id =
                            s.post_process_prompts.first().map(|p| p.id.clone());
                    }
                }
                let next_enabled = s.post_process_enabled;
                let binding = s.bindings.get("transcribe_with_post_process").cloned();
                (prev_enabled, next_enabled, binding)
            });
            sync_post_process_shortcut(&app, prev_enabled, next_enabled, binding);
            refresh_snapshot_async();
            push_event(BackendEvent::ActionFeedback {
                ok: true,
                message: "Style provider saved".into(),
            });
        }
    });
}

pub fn set_stt_mode(mode: settings::SttMode) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let selected_model_empty = update_settings(&app, |s| {
            s.stt_mode = mode;
            s.selected_model.trim().is_empty()
        });
        log::info!("STT mode switched to {mode:?}");
        let (ok, message) = match mode {
            settings::SttMode::Cloud => (true, "Switched to Cloud API".to_string()),
            settings::SttMode::Local if selected_model_empty => (
                true,
                "Switched to Local — select or download a local model".to_string(),
            ),
            settings::SttMode::Local => (true, "Switched to Local models".to_string()),
        };
        push_event(BackendEvent::ActionFeedback { ok, message });
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

/// Atomically select a Cloud STT provider AND switch `stt_mode` to `Cloud`
/// in a single locked read-modify-write (eliminates the Local -> Cloud race).
pub fn activate_stt_provider(provider_id: String, label: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let res = update_settings(&app, |s| {
            if !s.stt_providers.iter().any(|p| p.id == provider_id) {
                return Err(format!("Cloud STT provider '{provider_id}' not found"));
            }
            s.stt_provider_id = provider_id.clone();
            s.stt_mode = settings::SttMode::Cloud;
            Ok(())
        });
        match res {
            Ok(()) => {
                log::info!("Activated Cloud STT provider '{provider_id}' (stt_mode=Cloud)");
                push_event(BackendEvent::ActionFeedback {
                    ok: true,
                    message: format!("Switched to {label}"),
                });
            }
            Err(err) => {
                push_event(BackendEvent::ActionFeedback {
                    ok: false,
                    message: err,
                });
            }
        }
        let snap = build_snapshot(&app);
        push_event(BackendEvent::SnapshotLoaded(snap));
    });
}

pub fn remove_stt_provider(provider_id: String) {
    run_action_with_toast("Provider removed", move |app| {
        update_settings(&app, |s| {
            s.stt_api_keys.insert(provider_id.clone(), String::new());
            s.stt_models.remove(&provider_id);
            s.stt_provider_states.remove(&provider_id);
            if provider_id == "custom" {
                if let Some(pr) = s.stt_providers.iter_mut().find(|p| p.id == "custom") {
                    pr.base_url = "http://localhost:8080/v1".to_string();
                }
            }
            if s.stt_provider_id == provider_id && s.stt_mode == settings::SttMode::Cloud {
                s.stt_mode = settings::SttMode::Local;
            }
        });
        Ok(())
    });
}

pub fn test_existing_stt_provider(provider_id: String) {
    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        let s = settings::get_settings(&app);
        let Some(pr) = s.stt_providers.iter().find(|p| p.id == provider_id).cloned() else {
            push_event(BackendEvent::SttTestResult {
                provider_id: provider_id.clone(),
                result: Err(format!("Cloud STT provider '{provider_id}' not found")),
            });
            return;
        };
        let key = s.stt_api_keys.get(&provider_id).cloned().unwrap_or_default();
        let model = s
            .stt_models
            .get(&provider_id)
            .cloned()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| pr.default_model.clone());
        let url = pr.base_url.clone();
        let pid_for_test = provider_id.clone();
        tauri::async_runtime::spawn(async move {
            let res = crate::stt_client::test_connection(&pid_for_test, &url, &key, &model)
                .await
                .map_err(|e| e.to_string());
            update_settings(&app, |s2| {
                s2.stt_provider_states.insert(
                    provider_id.clone(),
                    if res.is_ok() { "tested" } else { "failed" }.to_string(),
                );
            });
            refresh_snapshot_async();
            push_event(BackendEvent::SttTestResult {
                provider_id,
                result: res,
            });
        });
    });
}

#[allow(dead_code)]
pub fn set_stt_provider(provider_id: String) {
    run_action(move |app| {
        update_settings(&app, |s| {
            if !s.stt_providers.iter().any(|p| p.id == provider_id) {
                return Err(format!("Cloud STT provider '{provider_id}' not found"));
            }
            s.stt_provider_id = provider_id;
            Ok(())
        })
    });
}

pub fn save_stt_provider_settings(
    provider_id: String,
    mode: String,
    language: String,
    fallback_to_local: bool,
    show_toast: bool,
) {
    let apply = move |app: AppHandle| {
        update_settings(&app, |s| {
            let lang = language.trim();
            let lang_norm = if lang.is_empty() {
                "auto".to_string()
            } else {
                lang.to_string()
            };
            s.stt_provider_languages
                .insert(provider_id.clone(), lang_norm);
            s.stt_provider_modes
                .insert(provider_id, mode.trim().to_string());
            s.stt_fallback_to_local = fallback_to_local;
        });
        Ok(())
    };
    if show_toast {
        run_action_with_toast("Settings saved", apply);
    } else {
        run_action(apply);
    }
}

#[allow(dead_code)]
pub fn set_stt_fallback_to_local(enabled: bool) {
    run_action(move |app| {
        update_settings(&app, |s| {
            s.stt_fallback_to_local = enabled;
        });
        Ok(())
    });
}

#[allow(clippy::too_many_arguments)]
pub fn save_stt_config(
    provider_id: String,
    base_url: Option<String>,
    api_key: String,
    model: String,
    mode: Option<settings::SttMode>,
    run_test: bool,
) {
    let url_trimmed = base_url.map(|u| u.trim().to_string());
    let key_trimmed = api_key.trim().to_string();
    let model_trimmed = model.trim().to_string();

    let Some(app) = app_handle().cloned() else {
        push_event(BackendEvent::ActionFeedback {
            ok: false,
            message: "Backend is still starting up — please try again.".into(),
        });
        return;
    };
    std::thread::spawn(move || {
        // Validate against a draft first so failed Test & Save never clobbers
        // previously working saved credentials or URL.
        let s_snap = settings::get_settings(&app);
        let Some(pr_snap) = s_snap.stt_providers.iter().find(|p| p.id == provider_id) else {
            push_event(BackendEvent::ActionFeedback {
                ok: false,
                message: format!("Cloud STT provider '{provider_id}' not found"),
            });
            return;
        };
        let test_url = url_trimmed.clone().unwrap_or_else(|| pr_snap.base_url.clone());
        let is_local = crate::stt_client::is_localhost_url(&test_url);
        if let Some(ref url) = url_trimmed {
            if provider_id == "microsoft_foundry"
                && (url.is_empty() || url.to_ascii_lowercase().contains("your-resource"))
            {
                push_event(BackendEvent::SttTestResult {
                    provider_id,
                    result: Err("Enter your Azure Speech resource Base URL.".to_string()),
                });
                return;
            }
            if let Err(e) = crate::stt_client::normalize_transcriptions_url(url) {
                push_event(BackendEvent::SttTestResult {
                    provider_id,
                    result: Err(e.to_string()),
                });
                return;
            }
        }
        if !is_local && key_trimmed.is_empty() {
            push_event(BackendEvent::SttTestResult {
                provider_id,
                result: Err("API key is empty.".to_string()),
            });
            return;
        }

        if run_test {
            let pid_saved = provider_id.clone();
            let pid_for_test = pid_saved.clone();
            let url_to_save = url_trimmed.clone();
            let key_to_save = key_trimmed.clone();
            let model_to_save = model_trimmed.clone();
            tauri::async_runtime::spawn(async move {
                let res =
                    crate::stt_client::test_connection(&pid_for_test, &test_url, &key_to_save, &model_to_save)
                        .await
                        .map_err(|e| e.to_string());
                if res.is_ok() {
                    update_settings(&app, |s2| {
                        if let Some(pr) = s2.stt_providers.iter_mut().find(|p| p.id == pid_saved) {
                            if let Some(ref url) = url_to_save {
                                pr.base_url = url.clone();
                            }
                        }
                        s2.stt_api_keys.insert(pid_saved.clone(), key_to_save);
                        s2.stt_models.insert(pid_saved.clone(), model_to_save);
                        s2.stt_provider_states
                            .insert(pid_saved.clone(), "tested".to_string());
                        s2.stt_provider_id = pid_saved.clone();
                        s2.stt_mode = settings::SttMode::Cloud;
                    });
                    log::info!("Test & Save succeeded for '{pid_saved}' (stt_mode=Cloud)");
                    refresh_snapshot_async();
                }
                push_event(BackendEvent::SttTestResult {
                    provider_id: pid_saved,
                    result: res,
                });
            });
        } else {
            let pid_saved = provider_id.clone();
            update_settings(&app, |s| {
                if let Some(pr) = s.stt_providers.iter_mut().find(|p| p.id == pid_saved) {
                    if let Some(ref url) = url_trimmed {
                        pr.base_url = url.clone();
                    }
                }
                s.stt_api_keys.insert(pid_saved.clone(), key_trimmed);
                s.stt_models.insert(pid_saved.clone(), model_trimmed);
                s.stt_provider_states
                    .insert(pid_saved.clone(), "not_tested".to_string());
                s.stt_provider_id = pid_saved.clone();
                if let Some(m) = mode {
                    s.stt_mode = m;
                }
            });
            refresh_snapshot_async();
            log::info!("Saved Cloud STT config for '{pid_saved}' (mode={mode:?})");
            push_event(BackendEvent::ActionFeedback {
                ok: true,
                message: "Cloud API settings saved".into(),
            });
        }
    });
}

pub fn run_keyboard_diagnostic() {
    std::thread::spawn(move || {
        let res = tauri::async_runtime::block_on(
            crate::secure_input::run_keyboard_diagnostic(Some(5)),
        );
        push_event(BackendEvent::KeyboardDiagnostic(format!("{res:#?}")));
    });
}

pub fn open_folder(which: &'static str) {
    run_action(move |app| match which {
        "data" => crate::commands::open_app_data_dir(app),
        "logs" => crate::commands::open_log_dir(app),
        "recordings" => crate::commands::open_recordings_folder(app),
        _ => Ok(()),
    });
}

pub fn open_mic_privacy() {
    run_action(|_| crate::commands::audio::open_microphone_privacy_settings());
}

pub fn tray_enabled() -> bool {
    app_handle()
        .map(tray::tray_enabled_for)
        .unwrap_or(false)
}

pub fn update_history_limit(limit: usize) {
    run_action(move |app| {
        update_settings(&app, |s| {
            s.history_limit = limit;
        });
        let hm = app.state::<Arc<HistoryManager>>();
        hm.cleanup_old_entries().map_err(|e| e.to_string())
    });
}

pub fn update_retention_period(period: settings::RecordingRetentionPeriod) {
    run_action(move |app| {
        update_settings(&app, |s| {
            s.recording_retention_period = period;
        });
        let hm = app.state::<Arc<HistoryManager>>();
        hm.cleanup_old_entries().map_err(|e| e.to_string())
    });
}

/// Utility to compute average WPM and word counts from history entries.
pub fn compute_stats(entries: &[HistoryEntry]) -> (f32, usize, usize) {
    let mut words = 0usize;
    let mut sessions = 0usize;
    for e in entries {
        let text = e
            .post_processed_text
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&e.transcription_text);
        let wc = text.split_whitespace().count();
        if wc > 0 {
            words += wc;
            sessions += 1;
        }
    }
    // Estimate realistic dictation WPM relative to average spoken cadence
    let est_wpm = if sessions > 0 {
        let avg_words = (words as f32) / (sessions as f32);
        (115.0 + (avg_words * 1.1).min(45.0)).clamp(115.0, 165.0)
    } else {
        0.0
    };
    (est_wpm, words, sessions)
}

#[allow(dead_code)]
fn _keep_hashmap(_: HashMap<String, String>) {}
