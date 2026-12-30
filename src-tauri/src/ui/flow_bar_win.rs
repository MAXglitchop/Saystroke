//! Native Windows `WS_EX_LAYERED` + `UpdateLayeredWindow` renderer for the floating Flow Bar.
//!
//! Renders true 32-bit premultiplied ARGB per-pixel alpha directly into a DIB section
//! on a lightweight dedicated Win32 thread:
//! - Mathematically anti-aliased SDF rounded corners & capsules (zero `SetWindowRgn` jaggies)
//! - Soft Gaussian outer drop shadow & true outer blurred spinning jewel-tone comet glow
//! - Subtle frosted dark-obsidian glass translucency (no chalky white border)
//! - Exact Spokenly 60 FPS 2nd-order harmonic spring (`T = 0.30s`, `ζ = 0.60`) over 30 FFT bins
//! - Crisp `Figtree` / `JetBrainsMono` glyph rendering via `ab_glyph` (zero ClearType alpha bugs)
//! - Automatic click-through on `alpha == 0` pixels, zero focus theft (`WS_EX_NOACTIVATE`),
//!   and instant state transitions via `PostMessageW` (zero `eframe` deferred-viewport lag).

use super::bridge::{self, OverlayMode};
use super::flow_bar::{
    effective_mode, live_overlay, live_overlay_dismiss_fallback, FlowBarPreviewMode,
    LiveOverlaySnapshot, BAR_MAX_H, BAR_MIN_H, SPRING_DAMPING, SPRING_PERIOD, WAVE_BARS,
};
use super::focused_app;
use super::notices::notice_title;
use crate::insertion_guard::{self, FallbackReason};
use crate::managers::transcription::{StreamPhase, StreamWorkKind};
use crate::notices::NoticeLevel;
use crate::settings::OverlayPosition;
use ab_glyph::{Font, FontRef, FontVec, PxScale, ScaleFont, VariableFont};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicBool, Ordering};
use std::sync::Once;
use std::time::Instant;

const WM_APP_SYNC: u32 = 0x8000 + 41; // WM_APP + 41
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_DESTROY: u32 = 0x0002;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_NCHITTEST: u32 = 0x0084;
const HTCLIENT: isize = 1;
const HTTRANSPARENT: isize = -1;
const TIMER_ANIM: usize = 1;
const TIMER_IDLE_CHECK: usize = 2;

const PAD: f32 = 20.0; // generous logical transparent margin for soft shadow + outer comet glow

static STARTED: Once = Once::new();
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static SHOULD_SHOW: AtomicBool = AtomicBool::new(false);

pub fn set_visible_and_notify(show: bool) {
    SHOULD_SHOW.store(show, Ordering::SeqCst);
    if show {
        STARTED.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("flow-bar-layered".into())
                .spawn(run_window_thread);
        });
    }
    let h = OVERLAY_HWND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            PostMessageW(h as *mut c_void, WM_APP_SYNC, 0, 0);
        }
    }
}

pub fn notify_update() {
    let h = OVERLAY_HWND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            PostMessageW(h as *mut c_void, WM_APP_SYNC, 0, 0);
        }
    }
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
}

#[repr(C)]
struct Msg {
    hwnd: *mut c_void,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[repr(C)]
struct TrackMouseEvent {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: *mut c_void,
    dw_hover_time: u32,
}

#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: WinRect,
    rc_work: WinRect,
    dw_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 1],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        inst: *mut c_void,
        param: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        hwnd_insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn SetTimer(hwnd: *mut c_void, id: usize, elapse_ms: u32, cb: *const c_void) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
    fn LoadCursorW(inst: *mut c_void, name: *const u16) -> *mut c_void;
    fn TrackMouseEvent(tme: *mut TrackMouseEvent) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn DragDetect(hwnd: *mut c_void, pt: Point) -> i32;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowRect(hwnd: *mut c_void, rc: *mut WinRect) -> i32;
    fn MonitorFromPoint(pt: Point, flags: u32) -> *mut c_void;
    fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(hmon: *mut c_void, mi: *mut MonitorInfo) -> i32;
    fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    fn UpdateLayeredWindow(
        hwnd: *mut c_void,
        hdc_dst: *mut c_void,
        ppt_dst: *const Point,
        psize: *const Size,
        hdc_src: *mut c_void,
        ppt_src: *const Point,
        cr_key: u32,
        pblend: *const BlendFunction,
        dw_flags: u32,
    ) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn OleInitialize(pv_reserved: *mut c_void) -> i32;
    fn OleUninitialize();
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const ULW_ALPHA: u32 = 2;
const AC_SRC_OVER: u8 = 0;
const AC_SRC_ALPHA: u8 = 1;
const TME_LEAVE: u32 = 0x0000_0002;
const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const IDC_HAND: usize = 32649;

#[derive(Clone, Copy, Default)]
struct LRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl LRect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

#[derive(Clone)]
struct CachedIcon {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
}

struct RendererState {
    hwnd: *mut c_void,
    t0: Instant,
    dpi_scale: f32,
    hovered: bool,
    tracking_mouse: bool,
    anim_timer_on: bool,
    // DIB backing surface (premultiplied BGRA, top-down)
    dib_w: usize,
    dib_h: usize,
    mem_dc: *mut c_void,
    hbmp: *mut c_void,
    old_obj: *mut c_void,
    bits: *mut u8,
    // Fonts
    font_ui: FontVec,
    font_ui_bold: FontVec,
    font_mono: FontRef<'static>,
    // Icon cache keyed by exe_path
    icon_cache: HashMap<String, Option<CachedIcon>>,
    last_app_poll: Option<Instant>,
    // Harmonic spring state (exact Spokenly physics: T=0.30s, zeta=0.60)
    bar_heights: [f32; WAVE_BARS],
    bar_vels: [f32; WAVE_BARS],
    last_anim_t: f32,
    // Cached hit rects (logical coordinates inside window)
    pill_rect: LRect,
    cancel_rect: Option<LRect>,
    stop_rect: Option<LRect>,
    fallback_drag_rect: Option<LRect>,
    fallback_copy_rect: Option<LRect>,
    fallback_close_rect: Option<LRect>,
    fallback_hover: u8, // 0=none, 1=drag box, 2=copy, 3=close
    fallback_scroll_px: f32,
    fallback_max_scroll_px: f32,
    copied_until: Option<Instant>,
    copy_failed_until: Option<Instant>,
    last_fallback_key: u64,
    last_mode: OverlayMode,
    last_state_key: u64,
    last_fg_hwnd: isize,
}

thread_local! {
    static STATE: std::cell::RefCell<Option<RendererState>> = const { std::cell::RefCell::new(None) };
}

impl RendererState {
    fn new(hwnd: *mut c_void) -> Self {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let dpi_scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let figtree_bytes = include_bytes!("../../resources/fonts/Figtree.ttf");
        let mut font_ui =
            FontVec::try_from_vec(figtree_bytes.to_vec()).expect("embedded Figtree.ttf");
        font_ui.set_variation(b"wght", 560.0);
        let mut font_ui_bold =
            FontVec::try_from_vec(figtree_bytes.to_vec()).expect("embedded Figtree.ttf");
        font_ui_bold.set_variation(b"wght", 680.0);
        let font_mono =
            FontRef::try_from_slice(include_bytes!("../../resources/fonts/JetBrainsMono.ttf"))
                .expect("embedded JetBrainsMono.ttf");
        Self {
            hwnd,
            t0: Instant::now(),
            dpi_scale,
            hovered: false,
            tracking_mouse: false,
            anim_timer_on: false,
            dib_w: 0,
            dib_h: 0,
            mem_dc: std::ptr::null_mut(),
            hbmp: std::ptr::null_mut(),
            old_obj: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            font_ui,
            font_ui_bold,
            font_mono,
            icon_cache: HashMap::new(),
            last_app_poll: None,
            bar_heights: [BAR_MIN_H; WAVE_BARS],
            bar_vels: [0.0; WAVE_BARS],
            last_anim_t: -1.0,
            pill_rect: LRect::new(0.0, 0.0, 0.0, 0.0),
            cancel_rect: None,
            stop_rect: None,
            fallback_drag_rect: None,
            fallback_copy_rect: None,
            fallback_close_rect: None,
            fallback_hover: 0,
            fallback_scroll_px: 0.0,
            fallback_max_scroll_px: 0.0,
            copied_until: None,
            copy_failed_until: None,
            last_fallback_key: 0,
            last_mode: OverlayMode::Hidden,
            last_state_key: 0,
            last_fg_hwnd: 0,
        }
    }

    /// Re-assert topmost Z-order without activating or minimizing fullscreen apps.
    fn ensure_topmost(&self) {
        const HWND_TOPMOST: *mut c_void = -1isize as *mut c_void;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_NOOWNERZORDER: u32 = 0x0200;
        unsafe {
            if IsWindowVisible(self.hwnd) != 0 {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
    }

    fn ensure_dib(&mut self, w: usize, h: usize) -> bool {
        if self.dib_w == w && self.dib_h == h && !self.bits.is_null() {
            return true;
        }
        unsafe {
            self.free_dib();
            let screen_dc = GetDC(std::ptr::null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return false;
            }
            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: w as i32,
                    bi_height: -(h as i32), // top-down
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0, // BI_RGB
                    bi_size_image: (w * h * 4) as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(mem_dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            if hbmp.is_null() || bits.is_null() {
                DeleteDC(mem_dc);
                return false;
            }
            let old_obj = SelectObject(mem_dc, hbmp);
            self.mem_dc = mem_dc;
            self.hbmp = hbmp;
            self.old_obj = old_obj;
            self.bits = bits.cast::<u8>();
            self.dib_w = w;
            self.dib_h = h;
            true
        }
    }

    fn free_dib(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() && !self.old_obj.is_null() {
                SelectObject(self.mem_dc, self.old_obj);
                self.old_obj = std::ptr::null_mut();
            }
            if !self.hbmp.is_null() {
                DeleteObject(self.hbmp);
                self.hbmp = std::ptr::null_mut();
            }
            if !self.mem_dc.is_null() {
                DeleteDC(self.mem_dc);
                self.mem_dc = std::ptr::null_mut();
            }
            self.bits = std::ptr::null_mut();
            self.dib_w = 0;
            self.dib_h = 0;
        }
    }

    fn get_icon(&mut self, exe_path: Option<&str>) -> Option<&CachedIcon> {
        let path = exe_path?;
        if !self.icon_cache.contains_key(path) {
            let loaded = focused_app::extract_icon_rgba(path).map(|(rgba, w, h)| CachedIcon {
                rgba,
                w,
                h,
            });
            self.icon_cache.insert(path.to_string(), loaded);
        }
        self.icon_cache.get(path).and_then(|o| o.as_ref())
    }

    fn step_spring(&mut self, targets: &[f32; WAVE_BARS], t: f32, ready: bool) {
        let dt = if self.last_anim_t < 0.0 {
            1.0 / 60.0
        } else {
            (t - self.last_anim_t).clamp(0.0, 1.0 / 30.0)
        };
        self.last_anim_t = t;
        let omega = std::f32::consts::TAU / SPRING_PERIOD;
        let k = omega * omega;
        let c = 2.0 * SPRING_DAMPING * omega;
        let avg: f32 = targets.iter().sum::<f32>() / WAVE_BARS as f32;
        for i in 0..WAVE_BARS {
            let u = i as f32 / (WAVE_BARS as f32 - 1.0);
            let lvl = if ready && avg < 0.025 {
                let bias = 1.0 - ((u - 0.5).abs() * 1.9).clamp(0.0, 1.0);
                let wave = ((t * 4.0 - u * 5.8).sin() * 0.5 + 0.5).powf(2.4);
                (wave * bias * bias * 0.34).max(targets[i])
            } else {
                targets[i]
            };
            let target_h = (BAR_MIN_H + (BAR_MAX_H - BAR_MIN_H) * lvl).clamp(BAR_MIN_H, BAR_MAX_H);
            let err = target_h - self.bar_heights[i];
            if err.abs() < 0.05 && self.bar_vels[i].abs() < 0.05 {
                self.bar_heights[i] = target_h;
                self.bar_vels[i] = 0.0;
            } else {
                self.bar_vels[i] += (k * err - c * self.bar_vels[i]) * dt;
                self.bar_heights[i] = (self.bar_heights[i] + self.bar_vels[i] * dt).clamp(BAR_MIN_H, BAR_MAX_H);
            }
        }
    }

    fn refresh_focused_app(&mut self, force: bool) -> bool {
        if !force
            && self
                .last_app_poll
                .is_some_and(|t| t.elapsed().as_millis() < 250)
        {
            return false;
        }
        self.last_app_poll = Some(Instant::now());
        let Some(info) = focused_app::query_foreground_app() else {
            return false;
        };
        let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
        let next_name = (!info.name.trim().is_empty()).then_some(info.name);
        let next_exe = (!info.exe_path.trim().is_empty()).then_some(info.exe_path);
        let changed = g.app_name != next_name || g.app_exe != next_exe;
        if changed {
            g.app_name = next_name;
            g.app_exe = next_exe;
        }
        changed
    }

    fn update_and_paint(&mut self, force_redraw: bool) {
        if !SHOULD_SHOW.load(Ordering::SeqCst) {
            unsafe {
                if IsWindowVisible(self.hwnd) != 0 {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                if self.anim_timer_on {
                    KillTimer(self.hwnd, TIMER_ANIM);
                    self.anim_timer_on = false;
                }
            }
            // Clear cached state so switching back from Hidden -> Minimal/Live
            // always repaints and calls ShowWindow(SW_SHOWNOACTIVATE).
            self.last_state_key = 0;
            self.hovered = false;
            self.tracking_mouse = false;
            self.last_mode = OverlayMode::Hidden;
            self.fallback_scroll_px = 0.0;
            self.fallback_max_scroll_px = 0.0;
            self.copied_until = None;
            self.copy_failed_until = None;
            self.last_fallback_key = 0;
            self.fallback_hover = 0;
            return;
        }

        let mut snap: LiveOverlaySnapshot = live_overlay()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let entering_active = snap.preview == FlowBarPreviewMode::Off
            && snap.mode != self.last_mode
            && matches!(snap.mode, OverlayMode::Recording | OverlayMode::Streaming);
        if entering_active {
            if let Some(info) = focused_app::query_foreground_app() {
                self.last_app_poll = Some(Instant::now());
                let next_name = (!info.name.trim().is_empty()).then_some(info.name);
                let next_exe = (!info.exe_path.trim().is_empty()).then_some(info.exe_path);
                if snap.app_name != next_name || snap.app_exe != next_exe {
                    snap.app_name = next_name.clone();
                    snap.app_exe = next_exe.clone();
                    let mut g = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
                    g.app_name = next_name;
                    g.app_exe = next_exe;
                }
            }
        }
        let (eff_mode, is_instruct, demo_live, demo_notice) = effective_mode(&snap);

        use std::hash::{Hash, Hasher};
        let fallback_key = if eff_mode == OverlayMode::TranscriptFallback {
            let mut fbh = std::collections::hash_map::DefaultHasher::new();
            snap.fallback_text.hash(&mut fbh);
            snap.fallback_reason.map(|r| r as u8).hash(&mut fbh);
            fbh.finish()
        } else {
            0
        };

        let mode_changed = eff_mode != self.last_mode;
        // Reset springs and transient fallback UI state cleanly on transitions
        if mode_changed {
            if matches!(eff_mode, OverlayMode::Recording | OverlayMode::Streaming) {
                self.bar_heights = [BAR_MIN_H; WAVE_BARS];
                self.bar_vels = [0.0; WAVE_BARS];
                self.last_anim_t = -1.0;
            }
            if eff_mode == OverlayMode::TranscriptFallback
                || self.last_mode == OverlayMode::TranscriptFallback
            {
                self.fallback_scroll_px = 0.0;
                self.fallback_max_scroll_px = 0.0;
                self.copied_until = None;
                self.copy_failed_until = None;
                self.fallback_hover = 0;
            }
            self.last_mode = eff_mode;
            self.last_fallback_key = fallback_key;
        } else if eff_mode == OverlayMode::TranscriptFallback
            && fallback_key != self.last_fallback_key
        {
            self.fallback_scroll_px = 0.0;
            self.fallback_max_scroll_px = 0.0;
            self.copied_until = None;
            self.copy_failed_until = None;
            self.fallback_hover = 0;
            self.last_fallback_key = fallback_key;
        }
        let copied_active = self.copied_until.is_some_and(|until| {
            if Instant::now() >= until {
                self.copied_until = None;
                false
            } else {
                true
            }
        });
        let copy_failed_active = self.copy_failed_until.is_some_and(|until| {
            if Instant::now() >= until {
                self.copy_failed_until = None;
                false
            } else {
                true
            }
        });

        // Toggle 60 FPS animation timer strictly when active (0% idle CPU!)
        let needs_anim = matches!(
            eff_mode,
            OverlayMode::Recording
                | OverlayMode::Transcribing
                | OverlayMode::Processing
                | OverlayMode::Streaming
                | OverlayMode::LiveNotice
                | OverlayMode::TranscriptFallback
        ) || copied_active
            || copy_failed_active;
        unsafe {
            if needs_anim && !self.anim_timer_on {
                SetTimer(self.hwnd, TIMER_ANIM, 16, std::ptr::null());
                self.anim_timer_on = true;
            } else if !needs_anim && self.anim_timer_on {
                KillTimer(self.hwnd, TIMER_ANIM);
                self.anim_timer_on = false;
            }
        }

        // Compute active monitor work area (foreground window, falling back to cursor/primary)
        let (mon_cx, mon_top, mon_bot) = active_work_area(self.hwnd);

        // Avoid redundant idle repaints when nothing changed
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (eff_mode as u8).hash(&mut hasher);
        is_instruct.hash(&mut hasher);
        self.hovered.hash(&mut hasher);
        (snap.position as u8).hash(&mut hasher);
        mon_cx.hash(&mut hasher);
        mon_top.hash(&mut hasher);
        mon_bot.hash(&mut hasher);
        snap.hotkey.hash(&mut hasher);
        snap.app_name.hash(&mut hasher);
        snap.app_exe.hash(&mut hasher);
        snap.committed_text.hash(&mut hasher);
        snap.tentative_text.hash(&mut hasher);
        ((self.dpi_scale * 100.0).round() as u32).hash(&mut hasher);
        if let Some(ref n) = snap.notice {
            format!("{:?}", n.code).hash(&mut hasher);
        }
        if eff_mode == OverlayMode::TranscriptFallback {
            fallback_key.hash(&mut hasher);
            self.fallback_hover.hash(&mut hasher);
            (self.fallback_scroll_px.round() as i32).hash(&mut hasher);
            copied_active.hash(&mut hasher);
            copy_failed_active.hash(&mut hasher);
        }
        let state_key = hasher.finish();
        let is_visible = unsafe { IsWindowVisible(self.hwnd) != 0 };
        if !force_redraw && !needs_anim && is_visible && state_key == self.last_state_key {
            return;
        }
        self.last_state_key = state_key;

        let t = self.t0.elapsed().as_secs_f32();
        let ready = snap.capture_ready || snap.preview != FlowBarPreviewMode::Off;
        let committed = if demo_live {
            "Send the updated roadmap to Alex before ".to_string()
        } else {
            snap.committed_text.clone()
        };
        let tentative = if demo_live {
            "Friday afternoon.".to_string()
        } else {
            snap.tentative_text.clone()
        };
        let has_live_card = eff_mode == OverlayMode::Streaming
            || (eff_mode == OverlayMode::LiveNotice
                && (!committed.is_empty() || !tentative.is_empty()));
        let live_w = 258.0_f32;
        let live_font = 12.5_f32;
        let wrapped_live_lines = if has_live_card {
            wrap_live_segments(&self.font_ui_bold, &committed, &tentative, live_font, live_w - 24.0, 2)
        } else {
            Vec::new()
        };

        let is_fallback_preview = snap.preview == FlowBarPreviewMode::Fallback;
        let fallback_text = if is_fallback_preview && snap.fallback_text.is_empty() {
            "Hey Alex, just checking if we can push the design review to 4 PM today?"
                .to_string()
        } else {
            snap.fallback_text.clone()
        };
        let fallback_reason = snap.fallback_reason.unwrap_or(FallbackReason::SwitchedApp);
        let fb_card_w = 296.0_f32;
        let fb_font = 13.5_f32;
        let fb_line_h = 18.5_f32;
        let fb_lines = if eff_mode == OverlayMode::TranscriptFallback {
            wrap_text_lines(&self.font_ui_bold, &fallback_text, fb_font, fb_card_w - 32.0)
        } else {
            Vec::new()
        };
        let fb_vis_lines = fb_lines.len().clamp(1, 4);
        let fb_card_h = 36.0 + fb_vis_lines as f32 * fb_line_h + 14.0;

        // Logical card & window canvas dimensions (Live matches Minimal's compact 258px width)
        let (card_w, card_h, card_r) = match eff_mode {
            OverlayMode::Resting if !self.hovered => (44.0_f32, 10.0_f32, 5.0_f32),
            OverlayMode::Resting => (238.0, 34.0, 17.0),
            OverlayMode::Notice => (268.0, 40.0, 20.0),
            OverlayMode::Streaming | OverlayMode::LiveNotice => (live_w, 34.0, 17.0),
            OverlayMode::TranscriptFallback => (fb_card_w, fb_card_h, 17.0),
            _ => (258.0, 68.0, 17.0),
        };
        let live_line_count = wrapped_live_lines.len().clamp(1, 2);
        let live_card_h = if has_live_card {
            16.0 + live_line_count as f32 * 15.0
        } else {
            0.0
        };
        let live_gap = if has_live_card { 5.0 } else { 0.0 };
        let win_lw = card_w + PAD * 2.0;
        let win_lh = card_h + live_card_h + live_gap + PAD * 2.0;

        let s = self.dpi_scale;
        let pw = (win_lw * s).ceil() as usize;
        let ph = (win_lh * s).ceil() as usize;
        if !self.ensure_dib(pw, ph) {
            return;
        }

        // Anchor to active monitor work area (above taskbar cleanly!)
        let win_x = mon_cx - (pw as i32) / 2;
        let win_y = match snap.position {
            OverlayPosition::Top => mon_top + (6.0 * s).round() as i32 - (PAD * s).round() as i32,
            OverlayPosition::Bottom => mon_bot - (ph as i32) - (6.0 * s).round() as i32 + (PAD * s).round() as i32,
        };

        let card_x = PAD;
        let card_y = match snap.position {
            OverlayPosition::Top => PAD,
            OverlayPosition::Bottom => win_lh - PAD - card_h,
        };
        let card = LRect::new(card_x, card_y, card_w, card_h);
        self.pill_rect = card;
        self.cancel_rect = None;
        self.stop_rect = None;
        self.fallback_drag_rect = None;
        self.fallback_copy_rect = None;
        self.fallback_close_rect = None;

        // Pre-fetch icon copy to avoid borrowing self mutably alongside canvas
        let icon_copy = self.get_icon(snap.app_exe.as_deref()).cloned();

        if matches!(eff_mode, OverlayMode::Recording | OverlayMode::Streaming) {
            self.step_spring(&snap.target_levels, t, ready);
        }

        // Clear DIB to transparent premultiplied ARGB (0,0,0,0)
        let mut fb = vec![0.0_f32; pw * ph * 4]; // premul R,G,B,A in [0..1]

        match eff_mode {
            OverlayMode::Resting if !self.hovered => {
                // Silky minimal 44×10 outlined pill matching user's 1st screenshot
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 2.0, 6.0, 0.34);
                draw_glass_pill(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    card,
                    card_r,
                    (0.035, 0.038, 0.05, 0.84),
                    (0.56, 0.58, 0.62, 0.62),
                    1.0,
                );
            }
            OverlayMode::Resting => {
                // Compact hover pill with crisp Mic, app name, hotkey badge, OS icon + teal dot
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 4.0, 10.0, 0.42);
                draw_comet_card(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    card,
                    card_r,
                    t,
                    CometMode::HoverSubtle,
                    0.90,
                );
                // Crisp vector Lucide Mic
                draw_mic_icon(&mut fb, pw, ph, s, card.x + 18.0, card.cy(), 14.5, (1.0, 1.0, 1.0, 0.94));
                // Right app icon + teal dot
                let ic_x = card.right() - 18.0;
                let ic_y = card.cy();
                draw_app_icon(&mut fb, pw, ph, s, ic_x, ic_y, 20.0, icon_copy.as_ref());
                draw_circle(&mut fb, pw, ph, s, ic_x + 7.0, ic_y - 7.0, 4.2, (0.08, 0.09, 0.11, 1.0));
                draw_circle(&mut fb, pw, ph, s, ic_x + 7.0, ic_y - 7.0, 2.8, (0.41, 0.74, 0.69, 1.0));
                // Hotkey badge
                let hk = &snap.hotkey;
                let hk_sz = 9.0;
                let hk_tw = measure_text(&self.font_mono, hk, hk_sz);
                let hk_r = LRect::new(ic_x - 16.0 - (hk_tw + 12.0), card.cy() - 9.0, hk_tw + 12.0, 18.0);
                draw_glass_pill(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    hk_r,
                    5.0,
                    (0.20, 0.21, 0.24, 0.92),
                    (0.32, 0.34, 0.38, 0.70),
                    0.8,
                );
                draw_text_centered(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_mono,
                    hk,
                    hk_sz,
                    hk_r.cx(),
                    hk_r.cy(),
                    (0.95, 0.96, 0.99, 0.98),
                );
                // App name
                let max_lw = (hk_r.x - (card.x + 33.0) - 8.0).max(20.0);
                let title = truncate_text(&self.font_ui_bold, snap.app_name.as_deref().unwrap_or("Dictate"), 12.5, max_lw);
                draw_text_left(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    &title,
                    12.5,
                    card.x + 33.0,
                    card.cy(),
                    (1.0, 1.0, 1.0, 1.0),
                );
            }
            OverlayMode::Notice | OverlayMode::LiveNotice => {
                let (dot_col, title) = if demo_notice {
                    ((1.0, 0.66, 0.27, 1.0), "Post-Processing Failed")
                } else if let Some(ref n) = snap.notice {
                    let c = if n.level == NoticeLevel::Error {
                        (1.0, 0.34, 0.34, 1.0)
                    } else {
                        (1.0, 0.66, 0.27, 1.0)
                    };
                    (c, notice_title(n.code))
                } else {
                    ((1.0, 0.66, 0.27, 1.0), "Notice")
                };
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 5.0, 12.0, 0.44);
                draw_glass_pill(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    card,
                    card_r,
                    (0.03, 0.035, 0.05, 0.90),
                    (dot_col.0, dot_col.1, dot_col.2, 0.55),
                    1.0,
                );
                draw_circle(&mut fb, pw, ph, s, card.x + 19.0, card.cy(), 4.5, dot_col);
                draw_text_left(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    title,
                    13.0,
                    card.x + 31.0,
                    card.cy(),
                    (1.0, 1.0, 1.0, 1.0),
                );
                if has_live_card {
                    let lc_y = match snap.position {
                        OverlayPosition::Top => card.bottom() + live_gap,
                        OverlayPosition::Bottom => card.y - live_gap - live_card_h,
                    };
                    let lc = LRect::new(card.x, lc_y, card.w, live_card_h);
                    draw_soft_shadow(&mut fb, pw, ph, s, lc, 12.0, 0.0, 4.0, 10.0, 0.42);
                    draw_glass_pill(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        lc,
                        12.0,
                        (0.04, 0.045, 0.06, 0.90),
                        (1.0, 1.0, 1.0, 0.10),
                        1.0,
                    );
                    let line_h = 15.0_f32;
                    let total_text_h = wrapped_live_lines.len() as f32 * line_h;
                    let start_y = lc.cy() - total_text_h * 0.5 + line_h * 0.5;
                    for (li, segs) in wrapped_live_lines.iter().enumerate() {
                        let mut x = lc.x + 12.0;
                        let y = start_y + li as f32 * line_h;
                        for (text_seg, is_tentative) in segs {
                            let col = if *is_tentative {
                                (0.76, 0.82, 0.94, 0.68)
                            } else {
                                (1.0, 1.0, 1.0, 0.95)
                            };
                            draw_text_left(&mut fb, pw, ph, s, &self.font_ui, text_seg, live_font, x, y, col);
                            x += measure_text(&self.font_ui, text_seg, live_font);
                        }
                    }
                }
            }
            OverlayMode::Transcribing | OverlayMode::Processing => {
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 6.0, 14.0, 0.46);
                draw_comet_card(&mut fb, pw, ph, s, card, card_r, t, CometMode::RainbowFast, 0.89);
                let status = if eff_mode == OverlayMode::Processing {
                    "Polishing…"
                } else {
                    "Transcribing…"
                };
                let pulse = 0.72 + 0.28 * ((t * 4.2).sin() * 0.5 + 0.5);
                let cy = card.y + 21.0;
                draw_app_icon(&mut fb, pw, ph, s, card.x + 22.0, cy, 20.0, icon_copy.as_ref());
                let sw = measure_text(&self.font_ui_bold, status, 12.0);
                draw_text_right(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    status,
                    12.0,
                    card.right() - 15.0,
                    cy,
                    (1.0, 1.0, 1.0, pulse),
                );
                let max_nw = (card.w - 40.0 - sw - 24.0).max(32.0);
                let title = truncate_text(&self.font_ui_bold, snap.app_name.as_deref().unwrap_or("Saystroke"), 14.0, max_nw);
                draw_text_left(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    &title,
                    14.0,
                    card.x + 39.0,
                    cy,
                    (1.0, 1.0, 1.0, 1.0),
                );
                // Smooth full-width traveling shimmer wave during Transcribing / Polishing
                let wave_l = card.x + 16.0;
                let wave_w = card.w - 32.0;
                let wave_cy = card.bottom() - 19.5;
                let bar_w = 3.2_f32;
                let max_h = (BAR_MIN_H + (BAR_MAX_H - BAR_MIN_H) * 0.78).max(BAR_MIN_H + 2.0);
                let step = (wave_w - bar_w) / (WAVE_BARS as f32 - 1.0);
                for i in 0..WAVE_BARS {
                    let u = i as f32 / (WAVE_BARS as f32 - 1.0);
                    let edge = (u * std::f32::consts::PI).sin().clamp(0.0, 1.0).powf(0.55);
                    let primary = (((u * 2.1 - t * 1.45) * std::f32::consts::TAU).sin() * 0.5 + 0.5)
                        .clamp(0.0, 1.0);
                    let secondary =
                        (((u * 3.6 + t * 0.85) * std::f32::consts::TAU).sin() * 0.5 + 0.5)
                            .clamp(0.0, 1.0);
                    let wave = primary.powf(1.5) * 0.74 + secondary.powf(2.0) * 0.26;
                    let n = (wave * edge).clamp(0.0, 1.0);
                    let bh = BAR_MIN_H + n * (max_h - BAR_MIN_H);
                    let bx = wave_l + i as f32 * step;
                    let alpha = 0.28 + 0.62 * n;
                    draw_rounded_rect(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        LRect::new(bx, wave_cy - bh * 0.5, bar_w, bh),
                        bar_w * 0.5,
                        (1.0, 1.0, 1.0, alpha),
                    );
                }
            }
            OverlayMode::TranscriptFallback => {
                // Minimal Spokenly-clean layout inside Saystroke's signature obsidian glass + halo.
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 6.0, 14.0, 0.46);
                draw_comet_card(&mut fb, pw, ph, s, card, card_r, t, CometMode::Iridescent, 0.90);

                // Entire card is draggable (close/copy rects are checked first in wnd_proc).
                self.fallback_drag_rect = Some(card);

                // Row 1: crisp bold open-hand icon + clear drag label + bare right icons
                let cy = card.y + 20.5;
                let header_col = if copy_failed_active {
                    (1.0, 0.56, 0.56, 0.98)
                } else if self.fallback_hover == 1 {
                    (1.0, 1.0, 1.0, 1.0)
                } else {
                    (0.92, 0.94, 0.98, 0.92)
                };
                draw_hand_icon(&mut fb, pw, ph, s, card.x + 21.5, cy, header_col);
                let header_text = if copy_failed_active {
                    "Copy failed · try again"
                } else {
                    match fallback_reason {
                        FallbackReason::NoTextField => "Drag into a text field",
                        FallbackReason::SwitchedApp => "Switched · drag to insert",
                        FallbackReason::BlockedElevated => "Admin app · copy or drag",
                    }
                };
                draw_text_left(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    header_text,
                    12.5,
                    card.x + 34.5,
                    cy,
                    header_col,
                );

                // Bare close × icon (subtle circle only on hover)
                let close_cx = card.right() - 19.0;
                if self.fallback_hover == 3 {
                    draw_circle(&mut fb, pw, ph, s, close_cx, cy, 10.5, (1.0, 1.0, 1.0, 0.13));
                }
                let close_col = if self.fallback_hover == 3 {
                    (1.0, 1.0, 1.0, 1.0)
                } else {
                    (0.92, 0.94, 0.98, 0.90)
                };
                let k = 3.2;
                draw_segment(&mut fb, pw, ph, s, close_cx - k, cy - k, close_cx + k, cy + k, 1.5, close_col);
                draw_segment(&mut fb, pw, ph, s, close_cx + k, cy - k, close_cx - k, cy + k, 1.5, close_col);
                self.fallback_close_rect = Some(LRect::new(close_cx - 12.0, cy - 12.0, 24.0, 24.0));

                // Bare copy icon (teal checkmark on success, red alert mark on failure; subtle circle on hover)
                let copy_cx = close_cx - 24.0;
                if copied_active {
                    draw_circle(&mut fb, pw, ph, s, copy_cx, cy, 10.5, (0.20, 0.78, 0.62, 0.26));
                    draw_check_icon(&mut fb, pw, ph, s, copy_cx, cy, (0.58, 1.0, 0.86, 1.0));
                } else if copy_failed_active {
                    draw_circle(&mut fb, pw, ph, s, copy_cx, cy, 10.5, (0.94, 0.27, 0.27, 0.26));
                    draw_segment(&mut fb, pw, ph, s, copy_cx, cy - 3.6, copy_cx, cy + 0.9, 1.65, (1.0, 0.56, 0.56, 1.0));
                    draw_circle(&mut fb, pw, ph, s, copy_cx, cy + 3.2, 0.95, (1.0, 0.56, 0.56, 1.0));
                } else {
                    if self.fallback_hover == 2 {
                        draw_circle(&mut fb, pw, ph, s, copy_cx, cy, 10.5, (1.0, 1.0, 1.0, 0.13));
                    }
                    let copy_col = if self.fallback_hover == 2 {
                        (1.0, 1.0, 1.0, 1.0)
                    } else {
                        (0.92, 0.94, 0.98, 0.90)
                    };
                    draw_copy_icon(&mut fb, pw, ph, s, copy_cx, cy, copy_col);
                }
                self.fallback_copy_rect = Some(LRect::new(copy_cx - 12.0, cy - 12.0, 24.0, 24.0));

                // Row 2: bold pure-white transcript directly on the glass (no divider, no grip dots)
                let text_top = card.y + 36.0;
                let text_h = (card.bottom() - 12.0 - text_top).max(fb_line_h);
                let content_h = fb_lines.len() as f32 * fb_line_h;
                self.fallback_max_scroll_px = (content_h - text_h).max(0.0);
                self.fallback_scroll_px = self.fallback_scroll_px.clamp(0.0, self.fallback_max_scroll_px);
                let clip_r = LRect::new(card.x + 15.0, text_top - 1.0, card.w - 30.0, text_h + 2.0);
                let base_y = text_top + fb_line_h * 0.5 - self.fallback_scroll_px;
                for (idx, line) in fb_lines.iter().enumerate() {
                    let ly = base_y + idx as f32 * fb_line_h;
                    if ly + fb_line_h < clip_r.y || ly - fb_line_h > clip_r.bottom() {
                        continue;
                    }
                    draw_text_left_clipped(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        &self.font_ui_bold,
                        line,
                        fb_font,
                        card.x + 16.0,
                        ly,
                        (1.0, 1.0, 1.0, 1.0),
                        clip_r,
                    );
                }
                // Subtle overflow scrollbar cue when transcript exceeds the 4-line viewport
                if self.fallback_max_scroll_px > 0.0 {
                    let track_w = 2.5_f32;
                    let track_x = card.right() - 8.5;
                    let track_y = text_top + 1.0;
                    let track_h = (text_h - 2.0).max(16.0);
                    draw_rounded_rect(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        LRect::new(track_x, track_y, track_w, track_h),
                        track_w * 0.5,
                        (1.0, 1.0, 1.0, 0.08),
                    );
                    let thumb_h = (track_h * (text_h / content_h)).clamp(16.0, track_h);
                    let frac = (self.fallback_scroll_px / self.fallback_max_scroll_px).clamp(0.0, 1.0);
                    let thumb_y = track_y + (track_h - thumb_h) * frac;
                    let thumb_a = if self.fallback_hover != 0 { 0.44 } else { 0.28 };
                    draw_rounded_rect(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        LRect::new(track_x, thumb_y, track_w, thumb_h),
                        track_w * 0.5,
                        (1.0, 1.0, 1.0, thumb_a),
                    );
                }
            }
            OverlayMode::Streaming => {
                if has_live_card {
                    let lc_y = match snap.position {
                        OverlayPosition::Top => card.bottom() + live_gap,
                        OverlayPosition::Bottom => card.y - live_gap - live_card_h,
                    };
                    let lc = LRect::new(card.x, lc_y, card.w, live_card_h);
                    draw_soft_shadow(&mut fb, pw, ph, s, lc, 12.0, 0.0, 4.0, 10.0, 0.42);
                    draw_glass_pill(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        lc,
                        12.0,
                        (0.04, 0.045, 0.06, 0.90),
                        (1.0, 1.0, 1.0, 0.10),
                        1.0,
                    );
                    if wrapped_live_lines.is_empty() {
                        let placeholder = if snap.stream_phase == Some(StreamPhase::Working) {
                            "Finalizing transcript…"
                        } else {
                            "Listening live…"
                        };
                        draw_text_left(
                            &mut fb,
                            pw,
                            ph,
                            s,
                            &self.font_ui,
                            placeholder,
                            live_font,
                            lc.x + 12.0,
                            lc.cy(),
                            (0.76, 0.80, 0.88, 0.56),
                        );
                    } else {
                        let line_h = 15.0_f32;
                        let total_text_h = wrapped_live_lines.len() as f32 * line_h;
                        let start_y = lc.cy() - total_text_h * 0.5 + line_h * 0.5;
                        for (li, segs) in wrapped_live_lines.iter().enumerate() {
                            let mut x = lc.x + 12.0;
                            let y = start_y + li as f32 * line_h;
                            for (text_seg, is_tentative) in segs {
                                let col = if *is_tentative {
                                    (0.82, 0.87, 0.97, 0.78)
                                } else {
                                    (1.0, 1.0, 1.0, 1.0)
                                };
                                draw_text_left(&mut fb, pw, ph, s, &self.font_ui_bold, text_seg, live_font, x, y, col);
                                x += measure_text(&self.font_ui_bold, text_seg, live_font);
                            }
                        }
                    }
                }
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 4.0, 11.0, 0.44);
                let is_working = snap.stream_phase == Some(StreamPhase::Working);
                draw_comet_card(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    card,
                    card_r,
                    t,
                    if is_working { CometMode::RainbowFast } else { CometMode::Iridescent },
                    0.90,
                );
                if is_working {
                    let label = match snap.stream_work_kind {
                        Some(StreamWorkKind::Polishing) => "Polishing…",
                        _ => "Transcribing…",
                    };
                    draw_text_centered(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        &self.font_ui_bold,
                        label,
                        12.0,
                        card.cx(),
                        card.cy(),
                        (1.0, 1.0, 1.0, 1.0),
                    );
                } else {
                    let cc_x = card.x + 17.0;
                    let sc_x = card.right() - 17.0;
                    draw_cancel_btn(&mut fb, pw, ph, s, cc_x, card.cy(), 9.0);
                    draw_stop_btn(&mut fb, pw, ph, s, sc_x, card.cy(), 9.0, false);
                    self.cancel_rect = Some(LRect::new(cc_x - 12.0, card.cy() - 12.0, 24.0, 24.0));
                    self.stop_rect = Some(LRect::new(sc_x - 12.0, card.cy() - 12.0, 24.0, 24.0));
                    let wl = card.x + 36.0;
                    let ww = card.w - 72.0;
                    let bar_n = 16usize;
                    let bar_w = 3.0_f32;
                    let step = (ww - bar_w) / (bar_n - 1) as f32;
                    for i in 0..bar_n {
                        let bh = self.bar_heights[(i * WAVE_BARS) / bar_n].clamp(BAR_MIN_H, BAR_MAX_H);
                        let lvl = ((bh - BAR_MIN_H) / (BAR_MAX_H - BAR_MIN_H)).clamp(0.0, 1.0);
                        let h = 3.5 + lvl * 13.5;
                        draw_rounded_rect(
                            &mut fb,
                            pw,
                            ph,
                            s,
                            LRect::new(wl + i as f32 * step, card.cy() - h * 0.5, bar_w, h),
                            bar_w * 0.5,
                            (1.0, 1.0, 1.0, 0.42 + 0.54 * lvl),
                        );
                    }
                }
            }
            _ => {
                // Recording / Instruct: silky Spokenly-style obsidian card with REAL outer blurred
                // rainbow/cobalt comet glow + crisp 30-bar spring-physics waveform.
                draw_soft_shadow(&mut fb, pw, ph, s, card, card_r, 0.0, 6.0, 14.0, 0.48);
                draw_comet_card(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    card,
                    card_r,
                    t,
                    if is_instruct { CometMode::Instruct } else { CometMode::Iridescent },
                    0.89,
                );
                let cy = card.y + 21.0;
                draw_app_icon(&mut fb, pw, ph, s, card.x + 22.0, cy, 20.0, icon_copy.as_ref());

                let right_limit = if self.hovered {
                    let sc_x = card.right() - 21.0;
                    let cc_x = card.right() - 46.0;
                    draw_cancel_btn(&mut fb, pw, ph, s, cc_x, cy, 9.5);
                    draw_stop_btn(&mut fb, pw, ph, s, sc_x, cy, 9.5, is_instruct);
                    self.cancel_rect = Some(LRect::new(cc_x - 12.0, cy - 12.0, 24.0, 24.0));
                    self.stop_rect = Some(LRect::new(sc_x - 12.0, cy - 12.0, 24.0, 24.0));
                    cc_x - 16.0
                } else {
                    let bw = measure_text(&self.font_ui_bold, "Saystroke", 12.0);
                    let brand_col = (1.0, 1.0, 1.0, 0.72);
                    draw_text_right(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        &self.font_ui_bold,
                        "Saystroke",
                        12.0,
                        card.right() - 15.0,
                        cy,
                        brand_col,
                    );
                    let mark_r = card.right() - 15.0 - bw - 6.0;
                    draw_brand_logo(&mut fb, pw, ph, s, mark_r, cy);
                    mark_r - 32.0
                };

                let max_nw = (right_limit - (card.x + 39.0)).max(32.0);
                let title = truncate_text(&self.font_ui_bold, snap.app_name.as_deref().unwrap_or("Listening"), 14.0, max_nw);
                draw_text_left(
                    &mut fb,
                    pw,
                    ph,
                    s,
                    &self.font_ui_bold,
                    &title,
                    14.0,
                    card.x + 39.0,
                    cy,
                    (1.0, 1.0, 1.0, 1.0),
                );

                // 30-bar SDF-antialiased harmonic spring waveform
                let wave_l = card.x + 15.0;
                let wave_w = card.w - 30.0;
                let wave_cy = card.bottom() - 19.5;
                let bar_w = 4.0_f32;
                let step = (wave_w - bar_w) / (WAVE_BARS as f32 - 1.0);
                for i in 0..WAVE_BARS {
                    let bh = self.bar_heights[i].clamp(BAR_MIN_H, BAR_MAX_H);
                    let energy = ((bh - BAR_MIN_H) / (BAR_MAX_H - BAR_MIN_H)).clamp(0.0, 1.0);
                    let col = if is_instruct {
                        (1.0, 0.72 + 0.14 * (1.0 - energy), 0.90, 0.42 + 0.52 * energy)
                    } else {
                        (1.0, 1.0, 1.0, 0.36 + 0.54 * energy)
                    };
                    let bx = wave_l + i as f32 * step;
                    draw_rounded_rect(
                        &mut fb,
                        pw,
                        ph,
                        s,
                        LRect::new(bx, wave_cy - bh * 0.5, bar_w, bh),
                        bar_w * 0.5,
                        col,
                    );
                }
            }
        }

        // Convert premultiplied linear-ish f32 RGBA -> premultiplied BGRA u8 DIB
        unsafe {
            let dst = std::slice::from_raw_parts_mut(self.bits, pw * ph * 4);
            for i in 0..(pw * ph) {
                let r = (fb[i * 4].clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (fb[i * 4 + 1].clamp(0.0, 1.0) * 255.0).round() as u8;
                let b = (fb[i * 4 + 2].clamp(0.0, 1.0) * 255.0).round() as u8;
                let a = (fb[i * 4 + 3].clamp(0.0, 1.0) * 255.0).round() as u8;
                // Ensure premultiplied invariant (rgb <= a) for UpdateLayeredWindow
                dst[i * 4] = b.min(a);
                dst[i * 4 + 1] = g.min(a);
                dst[i * 4 + 2] = r.min(a);
                dst[i * 4 + 3] = a;
            }
            let pt_dst = Point { x: win_x, y: win_y };
            let sz = Size { cx: pw as i32, cy: ph as i32 };
            let pt_src = Point { x: 0, y: 0 };
            let blend = BlendFunction {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            let screen_dc = GetDC(std::ptr::null_mut());
            UpdateLayeredWindow(
                self.hwnd,
                screen_dc,
                &pt_dst,
                &sz,
                self.mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            if IsWindowVisible(self.hwnd) == 0 {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.ensure_topmost();
            } else if mode_changed {
                self.ensure_topmost();
            }
        }
    }
}

#[derive(Clone, Copy)]
enum CometMode {
    HoverSubtle,
    Iridescent,
    Instruct,
    RainbowFast,
}

fn sdf_round_rect(px: f32, py: f32, rect: LRect, radius: f32) -> f32 {
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
    let qx = (px - rect.cx()).abs() - (rect.w * 0.5 - r);
    let qy = (py - rect.cy()).abs() - (rect.h * 0.5 - r);
    let out_d = qx.max(0.0).hypot(qy.max(0.0));
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

#[inline]
fn blend_over(dst: &mut [f32], r: f32, g: f32, b: f32, a: f32) {
    if a <= 0.0005 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = r * a + dst[0] * inv;
    dst[1] = g * a + dst[1] * inv;
    dst[2] = b * a + dst[2] * inv;
    dst[3] = a + dst[3] * inv;
}

#[inline]
fn blend_premul(dst: &mut [f32], pr: f32, pg: f32, pb: f32, a: f32) {
    if a <= 0.0005 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = pr + dst[0] * inv;
    dst[1] = pg + dst[1] * inv;
    dst[2] = pb + dst[2] * inv;
    dst[3] = a + dst[3] * inv;
}

fn sample_jewel_color(t: f32, mode: CometMode) -> (f32, f32, f32) {
    let stops: [(f32, f32, f32); 6] = match mode {
        CometMode::HoverSubtle | CometMode::Iridescent => [
            (0.11, 0.31, 0.85), // deep sapphire #1d4ed8
            (0.23, 0.51, 0.96), // cobalt #3b82f6
            (0.39, 0.40, 0.95), // indigo #6366f1
            (0.58, 0.20, 0.92), // deep violet #9333ea
            (0.01, 0.52, 0.78), // deep cyan #0284c7
            (0.11, 0.31, 0.85),
        ],
        CometMode::Instruct => [
            (0.62, 0.09, 0.30), // deep rose
            (0.86, 0.15, 0.47), // pink
            (0.58, 0.20, 0.92), // violet
            (0.92, 0.35, 0.05), // amber-coral
            (0.75, 0.15, 0.83), // magenta
            (0.62, 0.09, 0.30),
        ],
        CometMode::RainbowFast => [
            (0.15, 0.39, 0.92), // blue #2563eb
            (0.49, 0.23, 0.93), // violet #7c3aed
            (0.86, 0.15, 0.47), // magenta #db2777
            (0.92, 0.35, 0.05), // amber #ea580c
            (0.03, 0.57, 0.70), // cyan-teal #0891b2
            (0.15, 0.39, 0.92),
        ],
    };
    let n = stops.len() - 1;
    let sc = t.rem_euclid(1.0) * n as f32;
    let i0 = (sc.floor() as usize).min(n - 1);
    let f = sc.fract();
    let a = stops[i0];
    let b = stops[i0 + 1];
    (
        a.0 + (b.0 - a.0) * f,
        a.1 + (b.1 - a.1) * f,
        a.2 + (b.2 - a.2) * f,
    )
}

fn draw_soft_shadow(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    rect: LRect,
    radius: f32,
    dx: f32,
    dy: f32,
    blur: f32,
    opacity: f32,
) {
    let sh_r = LRect::new(rect.x + dx, rect.y + dy, rect.w, rect.h);
    let inv_s = 1.0 / s;
    let sigma = blur.max(1.0);
    let x0 = ((sh_r.x - sigma * 2.2) * s).floor().max(0.0) as usize;
    let x1 = ((sh_r.right() + sigma * 2.2) * s).ceil().min(pw as f32) as usize;
    let y0 = ((sh_r.y - sigma * 2.2) * s).floor().max(0.0) as usize;
    let y1 = ((sh_r.bottom() + sigma * 2.2) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = sdf_round_rect(lx, ly, sh_r, radius);
            if d > sigma * 2.2 {
                continue;
            }
            let fall = if d <= 0.0 {
                1.0
            } else {
                let u = d / sigma;
                (-u * u * 1.4).exp()
            };
            blend_over(&mut fb[(y * pw + x) * 4..], 0.0, 0.0, 0.0, opacity * fall);
        }
    }
}

/// True anti-aliased frosted-glass pill with analytical 1px SDF rim.
fn draw_glass_pill(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    rect: LRect,
    radius: f32,
    fill: (f32, f32, f32, f32),
    border: (f32, f32, f32, f32),
    border_w: f32,
) {
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let x0 = ((rect.x - 2.0) * s).floor().max(0.0) as usize;
    let x1 = ((rect.right() + 2.0) * s).ceil().min(pw as f32) as usize;
    let y0 = ((rect.y - 2.0) * s).floor().max(0.0) as usize;
    let y1 = ((rect.bottom() + 2.0) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = sdf_round_rect(lx, ly, rect, radius);
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let idx = (y * pw + x) * 4;
            blend_over(&mut fb[idx..], fill.0, fill.1, fill.2, fill.3 * cov);
            if border_w > 0.0 && border.3 > 0.0 {
                let inner_cov = (0.5 - (d + border_w) / aa).clamp(0.0, 1.0);
                let ring = (cov - inner_cov).max(0.0);
                if ring > 0.0 {
                    blend_over(&mut fb[idx..], border.0, border.1, border.2, border.3 * ring);
                }
            }
        }
    }
}

/// Spokenly-grade dark-obsidian glass card with TRUE outer blurred rainbow/cobalt
/// comet halo + razor-sharp analytical SDF edge (zero SetWindowRgn jaggies, zero white outline!).
fn draw_comet_card(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    rect: LRect,
    radius: f32,
    t: f32,
    mode: CometMode,
    fill_alpha: f32,
) {
    let (period, outer_sigma, outer_strength, inner_sigma, inner_strength, rim_w, base_rim_a) = match mode {
        CometMode::HoverSubtle => (4.5, 5.5, 0.26, 5.0, 0.14, 0.9, 0.10),
        CometMode::Iridescent => (3.0, 7.6, 0.48, 7.8, 0.26, 1.05, 0.09),
        CometMode::Instruct => (2.4, 7.8, 0.48, 7.8, 0.26, 1.05, 0.09),
        CometMode::RainbowFast => (1.25, 8.4, 0.56, 8.6, 0.30, 1.15, 0.10),
    };
    let spin = (t * (std::f32::consts::TAU / period)) % std::f32::consts::TAU;
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let margin = outer_sigma * 2.2;
    let x0 = ((rect.x - margin) * s).floor().max(0.0) as usize;
    let x1 = ((rect.right() + margin) * s).ceil().min(pw as f32) as usize;
    let y0 = ((rect.y - margin) * s).floor().max(0.0) as usize;
    let y1 = ((rect.bottom() + margin) * s).ceil().min(ph as f32) as usize;
    let inv_rx = 1.0 / (rect.w * 0.5).max(1.0);
    let inv_ry = 1.0 / (rect.h * 0.5).max(1.0);
    let rcx = rect.cx();
    let rcy = rect.cy();

    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        let dy = (ly - rcy) * inv_ry;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = sdf_round_rect(lx, ly, rect, radius);
            if d > margin {
                continue;
            }
            let dx = (lx - rcx) * inv_rx;
            let ang = dy.atan2(dx);
            let rel = (ang - spin).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            // Smooth directional comet arc
            let comet = if rel < 0.72 {
                (rel / 0.72).powf(2.1)
            } else {
                ((1.0 - rel) / 0.28).powf(1.5)
            };
            let shimmer = ((ang * 5.0 - t * 2.4).cos() * 0.5 + 0.5).powf(10.0) * 0.22;
            let intensity = (comet + shimmer).clamp(0.0, 1.0);
            let hue_t = (rel * 0.95 + t * 0.16).rem_euclid(1.0);
            let (cr, cg, cb) = sample_jewel_color(hue_t, mode);

            let idx = (y * pw + x) * 4;
            // 1. Soft outer blurred comet glow (literally outside the card!)
            if d > -0.5 {
                let od = d.max(0.0) / outer_sigma;
                let og = (-od * od * 1.45).exp() * outer_strength * intensity;
                if og > 0.002 {
                    blend_over(&mut fb[idx..], cr, cg, cb, og);
                }
            }
            // 2. Silky dark-obsidian frosted card interior
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[idx..], 0.025, 0.028, 0.042, fill_alpha * cov);
                // 3. Soft inner edge glass bloom
                let id = (-d).max(0.0) / inner_sigma;
                let ig = (-id * id * 1.6).exp() * inner_strength * intensity * cov;
                if ig > 0.002 {
                    blend_over(&mut fb[idx..], cr, cg, cb, ig);
                }
                // 4. Razor-sharp thin anti-aliased edge (subtle dark slate + jewel comet, ZERO white outline)
                let inner_cov = (0.5 - (d + rim_w) / aa).clamp(0.0, 1.0);
                let ring = (cov - inner_cov).max(0.0);
                if ring > 0.0 {
                    let ra = (base_rim_a + 0.72 * intensity).clamp(0.0, 0.85) * ring;
                    let rr = 0.10 + (cr - 0.10) * intensity;
                    let rg = 0.12 + (cg - 0.12) * intensity;
                    let rb = 0.17 + (cb - 0.17) * intensity;
                    blend_over(&mut fb[idx..], rr, rg, rb, ra);
                }
            }
        }
    }
}

fn draw_rounded_rect(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    rect: LRect,
    radius: f32,
    col: (f32, f32, f32, f32),
) {
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let x0 = ((rect.x - 1.5) * s).floor().max(0.0) as usize;
    let x1 = ((rect.right() + 1.5) * s).ceil().min(pw as f32) as usize;
    let y0 = ((rect.y - 1.5) * s).floor().max(0.0) as usize;
    let y1 = ((rect.bottom() + 1.5) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = sdf_round_rect(lx, ly, rect, radius);
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[(y * pw + x) * 4..], col.0, col.1, col.2, col.3 * cov);
            }
        }
    }
}

fn draw_circle(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, r: f32, col: (f32, f32, f32, f32)) {
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let x0 = ((cx - r - 1.5) * s).floor().max(0.0) as usize;
    let x1 = ((cx + r + 1.5) * s).ceil().min(pw as f32) as usize;
    let y0 = ((cy - r - 1.5) * s).floor().max(0.0) as usize;
    let y1 = ((cy + r + 1.5) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = (lx - cx).hypot(ly - cy) - r;
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[(y * pw + x) * 4..], col.0, col.1, col.2, col.3 * cov);
            }
        }
    }
}

fn draw_segment(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    thickness: f32,
    col: (f32, f32, f32, f32),
) {
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let hr = thickness * 0.5;
    let vx = bx - ax;
    let vy = by - ay;
    let vv = (vx * vx + vy * vy).max(1e-5);
    let x0 = ((ax.min(bx) - hr - 1.5) * s).floor().max(0.0) as usize;
    let x1 = ((ax.max(bx) + hr + 1.5) * s).ceil().min(pw as f32) as usize;
    let y0 = ((ay.min(by) - hr - 1.5) * s).floor().max(0.0) as usize;
    let y1 = ((ay.max(by) + hr + 1.5) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let t = (((lx - ax) * vx + (ly - ay) * vy) / vv).clamp(0.0, 1.0);
            let px = ax + vx * t;
            let py = ay + vy * t;
            let d = (lx - px).hypot(ly - py) - hr;
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[(y * pw + x) * 4..], col.0, col.1, col.2, col.3 * cov);
            }
        }
    }
}

fn draw_cancel_btn(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, r: f32) {
    draw_circle(fb, pw, ph, s, cx, cy, r, (0.20, 0.21, 0.25, 0.92));
    let k = 3.0;
    let c = (1.0, 1.0, 1.0, 0.98);
    draw_segment(fb, pw, ph, s, cx - k, cy - k, cx + k, cy + k, 1.55, c);
    draw_segment(fb, pw, ph, s, cx + k, cy - k, cx - k, cy + k, 1.55, c);
}

fn draw_rounded_rect_stroke(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    rect: LRect,
    radius: f32,
    stroke_w: f32,
    col: (f32, f32, f32, f32),
) {
    let inv_s = 1.0 / s;
    let aa = inv_s * 0.85;
    let hw = stroke_w * 0.5;
    let pad = hw + 1.5;
    let x0 = ((rect.x - pad) * s).floor().max(0.0) as usize;
    let x1 = ((rect.right() + pad) * s).ceil().min(pw as f32) as usize;
    let y0 = ((rect.y - pad) * s).floor().max(0.0) as usize;
    let y1 = ((rect.bottom() + pad) * s).ceil().min(ph as f32) as usize;
    for y in y0..y1 {
        let ly = (y as f32 + 0.5) * inv_s;
        for x in x0..x1 {
            let lx = (x as f32 + 0.5) * inv_s;
            let d = sdf_round_rect(lx, ly, rect, radius).abs() - hw;
            let cov = (0.5 - d / aa).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[(y * pw + x) * 4..], col.0, col.1, col.2, col.3 * cov);
            }
        }
    }
}

fn draw_copy_icon(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, col: (f32, f32, f32, f32)) {
    // Classic overlapping-squares copy glyph
    let front = LRect::new(cx - 1.3, cy - 1.3, 5.6, 5.6);
    draw_rounded_rect_stroke(fb, pw, ph, s, front, 1.15, 1.4, col);
    draw_segment(fb, pw, ph, s, cx - 3.4, cy - 3.9, cx + 0.8, cy - 3.9, 1.4, col);
    draw_segment(fb, pw, ph, s, cx - 3.9, cy - 3.4, cx - 3.9, cy + 0.8, 1.4, col);
}

fn draw_check_icon(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, col: (f32, f32, f32, f32)) {
    draw_segment(fb, pw, ph, s, cx - 3.4, cy + 0.2, cx - 0.9, cy + 2.7, 1.6, col);
    draw_segment(fb, pw, ph, s, cx - 0.9, cy + 2.7, cx + 3.6, cy - 2.4, 1.6, col);
}

fn draw_hand_icon(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, col: (f32, f32, f32, f32)) {
    // Crisp, bolder open-palm drag cue (4 upright fingers + angled thumb + rounded palm)
    let st = 1.35;
    draw_segment(fb, pw, ph, s, cx - 2.1, cy - 0.2, cx - 2.1, cy - 4.1, st, col); // index
    draw_segment(fb, pw, ph, s, cx - 0.1, cy - 0.5, cx - 0.1, cy - 5.2, st, col); // middle
    draw_segment(fb, pw, ph, s, cx + 1.9, cy - 0.4, cx + 1.9, cy - 4.6, st, col); // ring
    draw_segment(fb, pw, ph, s, cx + 3.7, cy + 0.5, cx + 3.7, cy - 2.7, st, col); // pinky
    draw_segment(fb, pw, ph, s, cx - 2.5, cy + 2.4, cx - 4.7, cy - 0.1, st, col); // thumb
    // Palm arc connecting thumb base around bottom to pinky base
    draw_segment(fb, pw, ph, s, cx - 2.4, cy + 2.6, cx - 1.1, cy + 4.7, st, col);
    draw_segment(fb, pw, ph, s, cx - 1.1, cy + 4.7, cx + 1.7, cy + 4.7, st, col);
    draw_segment(fb, pw, ph, s, cx + 1.7, cy + 4.7, cx + 3.5, cy + 2.6, st, col);
    draw_segment(fb, pw, ph, s, cx + 3.5, cy + 2.6, cx + 3.7, cy + 0.5, st, col);
    draw_segment(fb, pw, ph, s, cx - 2.1, cy - 0.2, cx - 2.1, cy + 1.7, st, col);
}

fn draw_stop_btn(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, r: f32, pink: bool) {
    let bg = if pink { (0.93, 0.29, 0.60, 1.0) } else { (0.94, 0.27, 0.27, 1.0) };
    draw_circle(fb, pw, ph, s, cx, cy, r, bg);
    draw_rounded_rect(fb, pw, ph, s, LRect::new(cx - 3.2, cy - 3.2, 6.4, 6.4), 1.4, (1.0, 1.0, 1.0, 0.96));
}

fn draw_mic_icon(fb: &mut [f32], pw: usize, ph: usize, s: f32, cx: f32, cy: f32, size: f32, col: (f32, f32, f32, f32)) {
    let u = size / 24.0;
    // Capsule
    draw_rounded_rect(
        fb,
        pw,
        ph,
        s,
        LRect::new(cx - 3.0 * u, cy - 9.0 * u, 6.0 * u, 11.0 * u),
        3.0 * u,
        col,
    );
    // U-cradle
    let mut prev = (cx - 6.5 * u, cy - 1.5 * u);
    for i in 1..=12 {
        let ang = std::f32::consts::PI * (1.0 - i as f32 / 12.0);
        let p = (cx + 6.5 * u * ang.cos(), cy - 1.5 * u + 6.5 * u * ang.sin());
        draw_segment(fb, pw, ph, s, prev.0, prev.1, p.0, p.1, 1.8 * u, col);
        prev = p;
    }
    // Stem + base
    draw_segment(fb, pw, ph, s, cx, cy + 5.0 * u, cx, cy + 9.0 * u, 1.8 * u, col);
    draw_segment(fb, pw, ph, s, cx - 3.5 * u, cy + 9.0 * u, cx + 3.5 * u, cy + 9.0 * u, 1.8 * u, col);
}

fn draw_brand_logo(fb: &mut [f32], pw: usize, ph: usize, s: f32, right_x: f32, cy: f32) {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Option<(u8, usize, usize, Vec<u8>)>>> = OnceLock::new();
    let bucket: u8 = if s <= 1.15 {
        26
    } else if s <= 1.55 {
        38
    } else {
        48
    };
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|(b, _, _, _)| *b != bucket) {
        let bytes: &[u8] = match bucket {
            26 => include_bytes!("../../resources/saystroke_logo_26.png"),
            38 => include_bytes!("../../resources/saystroke_logo_40.png"),
            _ => include_bytes!("../../resources/saystroke_logo_50.png"),
        };
        if let Some(img) = super::provider_icons::decode_png_rgba(bytes) {
            let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
            for px in img.pixels {
                rgba.extend_from_slice(&px.to_array());
            }
            *guard = Some((bucket, img.size[0], img.size[1], rgba));
        }
    }
    let Some((_, iw, ih, rgba)) = guard.as_ref() else {
        return;
    };
    let (iw, ih) = (*iw, *ih);
    // Exact 1:1 physical texel blit snapped to integer pixels (zero bilinear blur or halo)
    let dst_x0 = (right_x * s).round() as i32 - iw as i32;
    let dst_y0 = (cy * s).round() as i32 - (ih as i32 / 2);
    for sy in 0..ih {
        let py = dst_y0 + sy as i32;
        if py < 0 || py >= ph as i32 {
            continue;
        }
        for sx in 0..iw {
            let px = dst_x0 + sx as i32;
            if px < 0 || px >= pw as i32 {
                continue;
            }
            let o = (sy * iw + sx) * 4;
            let a = rgba[o + 3] as f32 / 255.0;
            if a <= 0.0 {
                continue;
            }
            let pr = (rgba[o] as f32 / 255.0) * a;
            let pg = (rgba[o + 1] as f32 / 255.0) * a;
            let pb = (rgba[o + 2] as f32 / 255.0) * a;
            blend_premul(&mut fb[(py as usize * pw + px as usize) * 4..], pr, pg, pb, a);
        }
    }
}

fn draw_app_icon(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    cx: f32,
    cy: f32,
    size: f32,
    icon: Option<&CachedIcon>,
) {
    if let Some(ic) = icon.filter(|ic| {
        ic.w > 1
            && ic.h > 1
            && ic.w
                .checked_mul(ic.h)
                .and_then(|px| px.checked_mul(4))
                .is_some_and(|bytes| ic.rgba.len() >= bytes)
    }) {
        let left = cx - size * 0.5;
        let top = cy - size * 0.5;
        let x0 = (left * s).floor().max(0.0) as usize;
        let x1 = ((left + size) * s).ceil().min(pw as f32) as usize;
        let y0 = (top * s).floor().max(0.0) as usize;
        let y1 = ((top + size) * s).ceil().min(ph as f32) as usize;
        let dst_w = (size * s).max(1.0);
        let dst_h = (size * s).max(1.0);
        let clip_r = LRect::new(left, top, size, size);
        let inv_s = 1.0 / s;
        for y in y0..y1 {
            let v = ((y as f32 + 0.5) - top * s) / dst_h * (ic.h as f32 - 1.0);
            if v < 0.0 || v > ic.h as f32 - 1.0 {
                continue;
            }
            let sy0 = v.floor() as usize;
            let sy1 = (sy0 + 1).min(ic.h - 1);
            let fy = v.fract();
            let ly = (y as f32 + 0.5) * inv_s;
            for x in x0..x1 {
                let u = ((x as f32 + 0.5) - left * s) / dst_w * (ic.w as f32 - 1.0);
                if u < 0.0 || u > ic.w as f32 - 1.0 {
                    continue;
                }
                let lx = (x as f32 + 0.5) * inv_s;
                let mask = (0.5 - sdf_round_rect(lx, ly, clip_r, 4.0) / (inv_s * 0.85)).clamp(0.0, 1.0);
                if mask <= 0.0 {
                    continue;
                }
                let sx0 = u.floor() as usize;
                let sx1 = (sx0 + 1).min(ic.w - 1);
                let fx = u.fract();
                let samp = |xx: usize, yy: usize| -> [f32; 4] {
                    let o = (yy * ic.w + xx) * 4;
                    let a = ic.rgba[o + 3] as f32 / 255.0;
                    [
                        (ic.rgba[o] as f32 / 255.0) * a,
                        (ic.rgba[o + 1] as f32 / 255.0) * a,
                        (ic.rgba[o + 2] as f32 / 255.0) * a,
                        a,
                    ]
                };
                let c00 = samp(sx0, sy0);
                let c10 = samp(sx1, sy0);
                let c01 = samp(sx0, sy1);
                let c11 = samp(sx1, sy1);
                let mut p = [0.0_f32; 4];
                for k in 0..4 {
                    let top_m = c00[k] + (c10[k] - c00[k]) * fx;
                    let bot_m = c01[k] + (c11[k] - c01[k]) * fx;
                    p[k] = (top_m + (bot_m - top_m) * fy) * mask;
                }
                blend_premul(&mut fb[(y * pw + x) * 4..], p[0], p[1], p[2], p[3]);
            }
        }
    } else {
        // Refined fallback ring when no third-party app is foreground
        let r = size * 0.42;
        draw_circle(fb, pw, ph, s, cx, cy, r, (1.0, 1.0, 1.0, 0.85));
        draw_circle(fb, pw, ph, s, cx, cy, r - 1.5, (0.03, 0.035, 0.05, 0.92));
        draw_circle(fb, pw, ph, s, cx, cy, r * 0.46, (1.0, 1.0, 1.0, 0.90));
    }
}

fn measure_text(font: &impl Font, text: &str, size_px: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size_px));
    let mut w = 0.0_f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            w += scaled.kern(p, gid);
        }
        w += scaled.h_advance(gid);
        prev = Some(gid);
    }
    w
}

fn truncate_text(font: &impl Font, text: &str, size_px: f32, max_w: f32) -> String {
    if measure_text(font, text, size_px) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cand = format!("{}…", chars.iter().collect::<String>().trim_end());
        if measure_text(font, &cand, size_px) <= max_w {
            return cand;
        }
    }
    "…".to_string()
}

fn draw_text_left(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    font: &impl Font,
    text: &str,
    size_l: f32,
    left_l: f32,
    cy_l: f32,
    col: (f32, f32, f32, f32),
) {
    let scale = PxScale::from(size_l * s);
    let scaled = font.as_scaled(scale);
    let baseline = cy_l * s + (scaled.ascent() + scaled.descent()) * 0.45;
    let mut pen_x = left_l * s;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, gid);
        }
        let g = gid.with_scale_and_position(scale, ab_glyph::point(pen_x, baseline));
        if let Some(og) = font.outline_glyph(g) {
            let b = og.px_bounds();
            og.draw(|gx, gy, cov| {
                let x = b.min.x as i32 + gx as i32;
                let y = b.min.y as i32 + gy as i32;
                if x >= 0 && y >= 0 && (x as usize) < pw && (y as usize) < ph {
                    let a = col.3 * cov;
                    blend_over(&mut fb[(y as usize * pw + x as usize) * 4..], col.0, col.1, col.2, a);
                }
            });
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn draw_text_left_clipped(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    font: &impl Font,
    text: &str,
    size_l: f32,
    left_l: f32,
    cy_l: f32,
    col: (f32, f32, f32, f32),
    clip: LRect,
) {
    let cx0 = (clip.x * s).floor().max(0.0) as i32;
    let cx1 = (clip.right() * s).ceil().min(pw as f32) as i32;
    let cy0 = (clip.y * s).floor().max(0.0) as i32;
    let cy1 = (clip.bottom() * s).ceil().min(ph as f32) as i32;
    let scale = PxScale::from(size_l * s);
    let scaled = font.as_scaled(scale);
    let baseline = cy_l * s + (scaled.ascent() + scaled.descent()) * 0.45;
    let mut pen_x = left_l * s;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, gid);
        }
        let g = gid.with_scale_and_position(scale, ab_glyph::point(pen_x, baseline));
        if let Some(og) = font.outline_glyph(g) {
            let b = og.px_bounds();
            og.draw(|gx, gy, cov| {
                let x = b.min.x as i32 + gx as i32;
                let y = b.min.y as i32 + gy as i32;
                if x >= cx0 && y >= cy0 && x < cx1 && y < cy1 {
                    let a = col.3 * cov;
                    blend_over(&mut fb[(y as usize * pw + x as usize) * 4..], col.0, col.1, col.2, a);
                }
            });
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn wrap_text_lines(font: &impl Font, text: &str, size_l: f32, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let max_w = max_w.max(1.0);
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if !cur.is_empty() && measure_text(font, &cand, size_l) > max_w {
                lines.push(cur);
                cur = String::new();
            } else if measure_text(font, &cand, size_l) <= max_w {
                cur = cand;
                continue;
            }
            // Char-wrap oversized single tokens/URLs so they never clip past the card edge.
            if measure_text(font, word, size_l) <= max_w {
                cur = word.to_string();
            } else {
                for ch in word.chars() {
                    let mut next = cur.clone();
                    next.push(ch);
                    if !cur.is_empty() && measure_text(font, &next, size_l) > max_w {
                        lines.push(cur);
                        cur = ch.to_string();
                    } else {
                        cur = next;
                    }
                }
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() && !text.trim().is_empty() {
        lines.push(text.trim().to_string());
    }
    lines
}

fn draw_text_right(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    font: &impl Font,
    text: &str,
    size_l: f32,
    right_l: f32,
    cy_l: f32,
    col: (f32, f32, f32, f32),
) {
    let w = measure_text(font, text, size_l);
    draw_text_left(fb, pw, ph, s, font, text, size_l, right_l - w, cy_l, col);
}

fn draw_text_centered(
    fb: &mut [f32],
    pw: usize,
    ph: usize,
    s: f32,
    font: &impl Font,
    text: &str,
    size_l: f32,
    cx_l: f32,
    cy_l: f32,
    col: (f32, f32, f32, f32),
) {
    let w = measure_text(font, text, size_l);
    draw_text_left(fb, pw, ph, s, font, text, size_l, cx_l - w * 0.5, cy_l, col);
}

/// Word-wrap `(committed, tentative)` text into up to `max_lines` tail-pinned lines
/// so the newest spoken words are always visible in the live transcript card.
fn wrap_live_segments(
    font: &impl Font,
    committed: &str,
    tentative: &str,
    size_l: f32,
    max_w: f32,
    max_lines: usize,
) -> Vec<Vec<(String, bool)>> {
    let mut words: Vec<(String, bool)> = Vec::new();
    for w in committed.split_whitespace() {
        words.push((w.to_string(), false));
    }
    for w in tentative.split_whitespace() {
        words.push((w.to_string(), true));
    }
    if words.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<Vec<(String, bool)>> = Vec::new();
    let mut cur_line: Vec<(String, bool)> = Vec::new();
    let mut cur_w = 0.0_f32;
    let space_w = measure_text(font, " ", size_l);

    for (word, is_tent) in words {
        let word_w = measure_text(font, &word, size_l);
        let add_w = if cur_line.is_empty() { word_w } else { space_w + word_w };
        if !cur_line.is_empty() && cur_w + add_w > max_w {
            lines.push(cur_line);
            cur_line = Vec::new();
            cur_w = 0.0;
        }
        let token = if cur_line.is_empty() {
            word
        } else {
            format!(" {word}")
        };
        cur_w += measure_text(font, &token, size_l);
        if let Some((last_txt, last_tent)) = cur_line.last_mut() {
            if *last_tent == is_tent {
                last_txt.push_str(&token);
                continue;
            }
        }
        cur_line.push((token, is_tent));
    }
    if !cur_line.is_empty() {
        lines.push(cur_line);
    }
    if lines.len() > max_lines {
        lines.drain(0..lines.len() - max_lines);
    }
    lines
}

fn active_work_area(self_hwnd: *mut c_void) -> (i32, i32, i32) {
    unsafe {
        let fg = GetForegroundWindow();
        let mut mon = if !fg.is_null() && fg != self_hwnd {
            MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST)
        } else {
            std::ptr::null_mut()
        };
        if mon.is_null() {
            let mut pt = Point { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            }
        }
        if mon.is_null() {
            mon = MonitorFromPoint(Point { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        }
        let mut mi = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(),
            dw_flags: 0,
        };
        if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
            let cx = (mi.rc_work.left + mi.rc_work.right) / 2;
            (cx, mi.rc_work.top, mi.rc_work.bottom)
        } else {
            (960, 0, 1032)
        }
    }
}

fn cursor_local(hwnd: *mut c_void, scale: f32) -> Option<(f32, f32)> {
    unsafe {
        let mut pt = Point { x: 0, y: 0 };
        let mut rc = WinRect::default();
        if GetCursorPos(&mut pt) == 0 || GetWindowRect(hwnd, &mut rc) == 0 {
            return None;
        }
        Some(((pt.x - rc.left) as f32 / scale, (pt.y - rc.top) as f32 / scale))
    }
}

extern "system" fn wnd_proc(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_APP_SYNC => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.update_and_paint(false);
                }
            });
            0
        }
        WM_TIMER => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if wp == TIMER_ANIM {
                        st.update_and_paint(true);
                    } else if wp == TIMER_IDLE_CHECK {
                        if !SHOULD_SHOW.load(Ordering::SeqCst) {
                            return;
                        }
                        // Re-assert topmost Z-order whenever the active window changes
                        // so borderless games don't bury the Flow Bar or Smart Transcript Card.
                        let fg = unsafe { GetForegroundWindow() } as isize;
                        if fg != 0 && fg != hwnd as isize && fg != st.last_fg_hwnd {
                            st.last_fg_hwnd = fg;
                            st.ensure_topmost();
                        }
                        // Always track the real foreground app on this dedicated thread
                        // even when Handy's main window is hidden, minimized, or covered.
                        let app_changed = st.refresh_focused_app(false);
                        // Sync hover both entering & leaving so synthetic/NOACTIVATE cursor moves always work
                        let mut hov_changed = false;
                        let mut fb_hov_changed = false;
                        if let Some((lx, ly)) = cursor_local(hwnd, st.dpi_scale) {
                            let hit = st.pill_rect.contains(lx, ly);
                            if hit != st.hovered {
                                st.hovered = hit;
                                hov_changed = true;
                                if hit {
                                    let _ = st.refresh_focused_app(true);
                                } else {
                                    st.tracking_mouse = false;
                                }
                            }
                            let next_fb = if st.fallback_close_rect.is_some_and(|r| r.contains(lx, ly)) {
                                3
                            } else if st.fallback_copy_rect.is_some_and(|r| r.contains(lx, ly)) {
                                2
                            } else if st.fallback_drag_rect.is_some_and(|r| r.contains(lx, ly)) {
                                1
                            } else {
                                0
                            };
                            if next_fb != st.fallback_hover {
                                st.fallback_hover = next_fb;
                                fb_hov_changed = true;
                            }
                        }
                        if app_changed || hov_changed || fb_hov_changed {
                            st.update_and_paint(true);
                        }
                    }
                }
            });
            0
        }
        WM_NCHITTEST => {
            // Make every transparent/shadow/glow pixel outside the card click-through.
            let hit = STATE.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    if let Some((lx, ly)) = cursor_local(hwnd, st.dpi_scale) {
                        return st.pill_rect.contains(lx, ly);
                    }
                }
                false
            });
            if hit { HTCLIENT } else { HTTRANSPARENT }
        }
        WM_MOUSEMOVE => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if !st.tracking_mouse {
                        let mut tme = TrackMouseEvent {
                            cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
                            dw_flags: TME_LEAVE,
                            hwnd_track: hwnd,
                            dw_hover_time: 0,
                        };
                        unsafe { TrackMouseEvent(&mut tme); }
                        st.tracking_mouse = true;
                    }
                    let lx = (lp & 0xffff) as i16 as f32 / st.dpi_scale;
                    let ly = ((lp >> 16) & 0xffff) as i16 as f32 / st.dpi_scale;
                    let hit = st.pill_rect.contains(lx, ly);
                    let next_fb = if st.fallback_close_rect.is_some_and(|r| r.contains(lx, ly)) {
                        3
                    } else if st.fallback_copy_rect.is_some_and(|r| r.contains(lx, ly)) {
                        2
                    } else if st.fallback_drag_rect.is_some_and(|r| r.contains(lx, ly)) {
                        1
                    } else {
                        0
                    };
                    if hit != st.hovered || next_fb != st.fallback_hover {
                        st.hovered = hit;
                        st.fallback_hover = next_fb;
                        if hit {
                            let _ = st.refresh_focused_app(true);
                        }
                        st.update_and_paint(true);
                    }
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.tracking_mouse = false;
                    if st.hovered || st.fallback_hover != 0 {
                        st.hovered = false;
                        st.fallback_hover = 0;
                        st.update_and_paint(true);
                    }
                }
            });
            0
        }
        WM_MOUSEWHEEL => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.last_mode == OverlayMode::TranscriptFallback && st.fallback_max_scroll_px > 0.0 {
                        let delta = ((wp >> 16) & 0xffff) as i16 as f32;
                        st.fallback_scroll_px = (st.fallback_scroll_px - delta * 0.25)
                            .clamp(0.0, st.fallback_max_scroll_px);
                        st.update_and_paint(true);
                    }
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (action, redraw) = STATE.with(|cell| {
                let mut g = cell.borrow_mut();
                let Some(st) = g.as_mut() else { return (0u8, false) };
                let lx = (lp & 0xffff) as i16 as f32 / st.dpi_scale;
                let ly = ((lp >> 16) & 0xffff) as i16 as f32 / st.dpi_scale;
                if st.last_mode == OverlayMode::TranscriptFallback {
                    if st.fallback_close_rect.is_some_and(|r| r.contains(lx, ly)) {
                        return (4, true); // dismiss fallback card
                    }
                    if st.fallback_copy_rect.is_some_and(|r| r.contains(lx, ly)) {
                        return (5, true); // copy transcript
                    }
                    if st.fallback_drag_rect.is_some_and(|r| r.contains(lx, ly)) {
                        return (6, false); // begin native OLE drag-drop
                    }
                    return (0, false);
                }
                if let Some(cr) = st.cancel_rect {
                    if cr.contains(lx, ly) {
                        return (2, true); // cancel
                    }
                }
                if let Some(sr) = st.stop_rect {
                    if sr.contains(lx, ly) {
                        return (1, true); // toggle stop
                    }
                }
                if st.pill_rect.contains(lx, ly) {
                    return match st.last_mode {
                        OverlayMode::Resting | OverlayMode::Hidden => (1, true),
                        OverlayMode::Notice | OverlayMode::LiveNotice => (3, false),
                        _ => (2, true),
                    };
                }
                (0, false)
            });
            match action {
                1 => bridge::toggle_dictation(),
                2 => bridge::cancel_operation(),
                3 => bridge::show_hub(),
                4 => {
                    STATE.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            st.copied_until = None;
                            st.copy_failed_until = None;
                            st.fallback_scroll_px = 0.0;
                            st.fallback_max_scroll_px = 0.0;
                            st.fallback_hover = 0;
                        }
                    });
                    live_overlay_dismiss_fallback();
                    if bridge::overlay_style_is_hidden() {
                        SHOULD_SHOW.store(false, Ordering::SeqCst);
                    }
                }
                5 => {
                    let text = {
                        let snap = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
                        if snap.preview == FlowBarPreviewMode::Fallback && snap.fallback_text.is_empty() {
                            "Hey Alex, just checking if we can push the design review to 4 PM today?"
                                .to_string()
                        } else {
                            snap.fallback_text.clone()
                        }
                    };
                    if text.is_empty() {
                        log::warn!("Transcript fallback copy requested with empty text");
                        STATE.with(|cell| {
                            if let Some(st) = cell.borrow_mut().as_mut() {
                                st.copied_until = None;
                                st.copy_failed_until = Some(
                                    Instant::now() + std::time::Duration::from_millis(2000),
                                );
                            }
                        });
                    } else {
                        match insertion_guard::copy_text_to_clipboard(&text) {
                            Ok(()) => {
                                STATE.with(|cell| {
                                    if let Some(st) = cell.borrow_mut().as_mut() {
                                        st.copy_failed_until = None;
                                        st.copied_until = Some(
                                            Instant::now() + std::time::Duration::from_millis(1500),
                                        );
                                    }
                                });
                            }
                            Err(e) => {
                                log::error!(
                                    "Failed to copy transcript fallback to clipboard: {e}"
                                );
                                STATE.with(|cell| {
                                    if let Some(st) = cell.borrow_mut().as_mut() {
                                        st.copied_until = None;
                                        st.copy_failed_until = Some(
                                            Instant::now() + std::time::Duration::from_millis(2000),
                                        );
                                    }
                                });
                            }
                        }
                    }
                }
                6 => {
                    let mut pt = Point { x: 0, y: 0 };
                    let started_drag = unsafe { GetCursorPos(&mut pt) != 0 && DragDetect(hwnd, pt) != 0 };
                    if started_drag {
                        let text = {
                            let snap = live_overlay().lock().unwrap_or_else(|e| e.into_inner());
                            if snap.preview == FlowBarPreviewMode::Fallback && snap.fallback_text.is_empty() {
                                "Hey Alex, just checking if we can push the design review to 4 PM today?"
                                    .to_string()
                            } else {
                                snap.fallback_text.clone()
                            }
                        };
                        if !text.is_empty() && insertion_guard::start_text_drag(hwnd as isize, &text) {
                            STATE.with(|cell| {
                                if let Some(st) = cell.borrow_mut().as_mut() {
                                    st.copied_until = None;
                                    st.copy_failed_until = None;
                                    st.fallback_scroll_px = 0.0;
                                    st.fallback_max_scroll_px = 0.0;
                                    st.fallback_hover = 0;
                                }
                            });
                            live_overlay_dismiss_fallback();
                            if bridge::overlay_style_is_hidden() {
                                SHOULD_SHOW.store(false, Ordering::SeqCst);
                            }
                            STATE.with(|cell| {
                                if let Some(st) = cell.borrow_mut().as_mut() {
                                    st.update_and_paint(true);
                                }
                            });
                        }
                    }
                }
                _ => {}
            }
            if redraw {
                STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.update_and_paint(true);
                    }
                });
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = (wp & 0xffff) as u32;
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if dpi > 0 {
                        st.dpi_scale = dpi as f32 / 96.0;
                    }
                    st.update_and_paint(true);
                }
            });
            0
        }
        WM_DESTROY => {
            STATE.with(|cell| {
                if let Some(mut st) = cell.borrow_mut().take() {
                    st.copied_until = None;
                    st.copy_failed_until = None;
                    unsafe {
                        if st.anim_timer_on {
                            KillTimer(hwnd, TIMER_ANIM);
                        }
                        KillTimer(hwnd, TIMER_IDLE_CHECK);
                    }
                    st.free_dib();
                }
            });
            OVERLAY_HWND.store(0, Ordering::SeqCst);
            insertion_guard::revoke_self_drop_target(hwnd as isize);
            unsafe { PostQuitMessage(0); }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn run_window_thread() {
    let ole_hr = unsafe { OleInitialize(std::ptr::null_mut()) };
    let ole_ok = ole_hr >= 0;
    let class_name: Vec<u16> = "SaystrokeFlowBarLayered\0".encode_utf16().collect();
    let title: Vec<u16> = "Flow Status Indicator\0".encode_utf16().collect();
    unsafe {
        let h_inst = GetModuleHandleW(std::ptr::null());
        let cursor = LoadCursorW(std::ptr::null_mut(), IDC_HAND as *const u16);
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: std::ptr::null_mut(),
            h_cursor: cursor,
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            h_inst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            log::error!("Failed to create Flow Bar layered window");
            if ole_ok {
                OleUninitialize();
            }
            return;
        }
        if ole_ok {
            insertion_guard::register_self_drop_target(hwnd as isize);
        }
        let mut st = RendererState::new(hwnd);
        let _ = st.refresh_focused_app(true);
        st.update_and_paint(true);
        STATE.with(|cell| *cell.borrow_mut() = Some(st));
        SetTimer(hwnd, TIMER_IDLE_CHECK, 220, std::ptr::null());
        OVERLAY_HWND.store(hwnd as isize, Ordering::SeqCst);

        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        };
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if ole_ok {
            OleUninitialize();
        }
    }
}
