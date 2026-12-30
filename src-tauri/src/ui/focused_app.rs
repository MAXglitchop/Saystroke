//! Lightweight Win32 foreground target-app detector for the floating Flow Bar.
//!
//! Remembers the last non-Handy foreground application (ignoring taskbar/desktop
//! helper windows), reads its friendly `FileDescription` (or exe stem), and
//! converts its real OS icon into a cached `egui::TextureHandle`.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(450);

#[derive(Clone, Debug, Default)]
pub struct FocusedAppInfo {
    pub name: String,
    pub exe_path: String,
    pub icon_key: String,
}

pub struct FocusedAppTracker {
    last_poll: Option<Instant>,
    current: Option<FocusedAppInfo>,
    icons: HashMap<String, Option<TextureHandle>>,
}

impl Default for FocusedAppTracker {
    fn default() -> Self {
        Self {
            last_poll: None,
            current: None,
            icons: HashMap::new(),
        }
    }
}

impl FocusedAppTracker {
    /// Poll Windows at most every `450ms` and return the current target app + cached icon.
    pub fn update(&mut self, ctx: &egui::Context) -> (Option<&FocusedAppInfo>, Option<&TextureHandle>) {
        let should_poll = self
            .last_poll
            .is_none_or(|t| t.elapsed() >= POLL_INTERVAL);
        if should_poll {
            self.last_poll = Some(Instant::now());
            if let Some(info) = query_foreground_app() {
                let changed = self
                    .current
                    .as_ref()
                    .is_none_or(|cur| cur.exe_path != info.exe_path || cur.name != info.name);
                if changed {
                    if !self.icons.contains_key(&info.icon_key) {
                        let tex = extract_icon_rgba(&info.exe_path).map(|(rgba, w, h)| {
                            let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                            ctx.load_texture(
                                format!("focused_app_icon_{}", info.icon_key),
                                img,
                                TextureOptions::LINEAR,
                            )
                        });
                        self.icons.insert(info.icon_key.clone(), tex);
                    }
                    self.current = Some(info);
                }
            }
        }
        let tex = self
            .current
            .as_ref()
            .and_then(|info| self.icons.get(&info.icon_key))
            .and_then(|opt| opt.as_ref());
        (self.current.as_ref(), tex)
    }
}

#[cfg(windows)]
pub(crate) fn query_foreground_app() -> Option<FocusedAppInfo> {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn GetClassNameW(hwnd: *mut c_void, buf: *mut u16, max_count: i32) -> i32;
        fn GetWindowTextW(hwnd: *mut c_void, buf: *mut u16, max_count: i32) -> i32;
        fn EnumChildWindows(
            hwnd_parent: *mut c_void,
            lp_enum_func: extern "system" fn(*mut c_void, isize) -> i32,
            l_param: isize,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn QueryFullProcessImageNameW(
            proc_handle: *mut c_void,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    fn read_class_name(hwnd: *mut c_void) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }

    fn read_window_title(hwnd: *mut c_void) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
        } else {
            String::new()
        }
    }

    fn query_exe_path(pid: u32) -> Option<String> {
        unsafe {
            let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc_h.is_null() {
                return None;
            }
            let mut path_buf = vec![0u16; 1024];
            let mut len = path_buf.len() as u32;
            let ok = QueryFullProcessImageNameW(proc_h, 0, path_buf.as_mut_ptr(), &mut len);
            CloseHandle(proc_h);
            if ok == 0 || len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&path_buf[..len as usize]))
        }
    }

    // Matches Spokenly's `EnumChildWindows` approach for UWP/Store apps hosted by
    // ApplicationFrameHost.exe: locate the first child window owned by a different PID.
    struct ChildSearch {
        host_pid: u32,
        found_pid: u32,
    }
    extern "system" fn find_child_pid(child: *mut c_void, lparam: isize) -> i32 {
        unsafe {
            let st = &mut *(lparam as *mut ChildSearch);
            let mut cpid = 0u32;
            GetWindowThreadProcessId(child, &mut cpid);
            if cpid != 0 && cpid != st.host_pid {
                st.found_pid = cpid;
                return 0; // stop enumerating
            }
            1
        }
    }

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return None;
        }
        {
            const DWMWA_CLOAKED: u32 = 14;
            #[link(name = "dwmapi")]
            extern "system" {
                fn DwmGetWindowAttribute(
                    hwnd: *mut c_void,
                    dw_attribute: u32,
                    pv_attribute: *mut c_void,
                    cb_attribute: u32,
                ) -> i32;
            }
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            ) == 0
                && cloaked != 0
            {
                return None;
            }
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }

        // Skip Windows shell chrome (taskbar, desktop, task switcher overlays)
        let cls = read_class_name(hwnd);
        if matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Windows.UI.Core.CoreWindow"
                | "MultitaskingViewFrame"
                | "XamlExplorerHostIslandWindow"
                | "DesktopWindowXamlSource"
                | "Windows.UI.Input.InputSite.WindowClass"
        ) {
            return None;
        }

        let mut exe_path = query_exe_path(pid)?;
        let mut stem = std::path::Path::new(&exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let mut stem_low = stem.to_ascii_lowercase();

        // Unwrap UWP / Microsoft Store apps hosted inside ApplicationFrameHost.exe
        if stem_low == "applicationframehost" || cls == "ApplicationFrameWindow" {
            let mut search = ChildSearch {
                host_pid: pid,
                found_pid: 0,
            };
            EnumChildWindows(hwnd, find_child_pid, (&mut search as *mut ChildSearch) as isize);
            if search.found_pid != 0 && search.found_pid != GetCurrentProcessId() {
                if let Some(child_exe) = query_exe_path(search.found_pid) {
                    exe_path = child_exe;
                    stem = std::path::Path::new(&exe_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    stem_low = stem.to_ascii_lowercase();
                }
            } else {
                // Rare fallback when the host hasn't attached a separate child PID yet
                let title = read_window_title(hwnd);
                if !title.is_empty() {
                    return Some(FocusedAppInfo {
                        name: title,
                        icon_key: exe_path.to_ascii_lowercase(),
                        exe_path,
                    });
                }
                return None;
            }
        }

        // Allow real File Explorer windows (`CabinetWClass` / `ExploreWClass`),
        // while still ignoring Explorer's taskbar/desktop/menu helper processes.
        if stem.is_empty()
            || matches!(
                stem_low.as_str(),
                "searchhost" | "startmenuexperiencehost" | "shellexperiencehost"
            )
            || (stem_low == "explorer" && !is_explorer_window_class(&cls))
        {
            return None;
        }

        let name = if stem_low == "explorer" {
            "File Explorer".to_string()
        } else {
            read_file_description(&exe_path)
                .map(|d| prettify_description(&d))
                .or_else(|| {
                    let title = read_window_title(hwnd);
                    (!title.is_empty() && !is_generic_stem(&stem_low)).then_some(title)
                })
                .unwrap_or_else(|| prettify_stem(&stem))
        };
        Some(FocusedAppInfo {
            name,
            icon_key: exe_path.to_ascii_lowercase(),
            exe_path,
        })
    }
}

#[cfg(any(windows, test))]
fn is_explorer_window_class(cls: &str) -> bool {
    matches!(cls, "CabinetWClass" | "ExploreWClass")
}

#[cfg(windows)]
fn is_generic_stem(stem_low: &str) -> bool {
    matches!(
        stem_low,
        "code" | "chrome" | "msedge" | "firefox" | "brave" | "notepad" | "windowsterminal" | "discord" | "slack" | "zen"
    )
}

#[cfg(windows)]
fn read_file_description(path: &str) -> Option<String> {
    use std::ffi::c_void;

    #[link(name = "version")]
    extern "system" {
        fn GetFileVersionInfoSizeW(file_name: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            file_name: *const u16,
            handle: u32,
            len: u32,
            data: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            block: *const c_void,
            sub_block: *const u16,
            buffer: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }

    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut dummy = 0u32;
        let sz = GetFileVersionInfoSizeW(wide.as_ptr(), &mut dummy);
        if sz == 0 {
            return None;
        }
        let mut buf = vec![0u8; sz as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, sz, buf.as_mut_ptr().cast::<c_void>()) == 0 {
            return None;
        }

        let tr_key: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut tr_ptr: *mut c_void = std::ptr::null_mut();
        let mut tr_len = 0u32;
        let (lang, cp) = if VerQueryValueW(
            buf.as_ptr().cast::<c_void>(),
            tr_key.as_ptr(),
            &mut tr_ptr,
            &mut tr_len,
        ) != 0
            && tr_len >= 4
            && !tr_ptr.is_null()
        {
            let pair = std::slice::from_raw_parts(tr_ptr.cast::<u16>(), 2);
            (pair[0], pair[1])
        } else {
            (0x0409, 0x04B0)
        };

        for field in ["FileDescription", "ProductName"] {
            let sub = format!("\\StringFileInfo\\{lang:04X}{cp:04X}\\{field}\0");
            let sub_w: Vec<u16> = sub.encode_utf16().collect();
            let mut val_ptr: *mut c_void = std::ptr::null_mut();
            let mut val_len = 0u32;
            if VerQueryValueW(
                buf.as_ptr().cast::<c_void>(),
                sub_w.as_ptr(),
                &mut val_ptr,
                &mut val_len,
            ) != 0
                && val_len > 1
                && !val_ptr.is_null()
            {
                let units = std::slice::from_raw_parts(val_ptr.cast::<u16>(), val_len as usize);
                let s = String::from_utf16_lossy(units)
                    .trim_matches('\0')
                    .trim()
                    .to_string();
                if !s.is_empty() && !s.to_ascii_lowercase().ends_with(".exe") {
                    return Some(s);
                }
            }
        }
        None
    }
}

fn prettify_description(desc: &str) -> String {
    let trimmed = desc.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "windows explorer" => "File Explorer".to_string(),
        "windows terminal host" | "windows terminal" => "Terminal".to_string(),
        "visual studio code" => "VS Code".to_string(),
        "google chrome" => "Chrome".to_string(),
        "microsoft edge" => "Edge".to_string(),
        "windows notepad" => "Notepad".to_string(),
        _ => trimmed.to_string(),
    }
}

fn prettify_stem(stem: &str) -> String {
    match stem.to_ascii_lowercase().as_str() {
        "code" => "VS Code".to_string(),
        "chrome" => "Chrome".to_string(),
        "msedge" => "Edge".to_string(),
        "firefox" => "Firefox".to_string(),
        "brave" => "Brave".to_string(),
        "notepad" => "Notepad".to_string(),
        "windowsterminal" => "Terminal".to_string(),
        "discord" => "Discord".to_string(),
        "slack" => "Slack".to_string(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "App".to_string(),
            }
        }
    }
}

#[cfg(windows)]
pub(crate) fn extract_icon_rgba(exe_path: &str) -> Option<(Vec<u8>, usize, usize)> {
    use std::ffi::c_void;

    #[repr(C)]
    struct ShFileInfoW {
        h_icon: *mut c_void,
        i_icon: i32,
        dw_attributes: u32,
        sz_display_name: [u16; 260],
        sz_type_name: [u16; 80],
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

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            file_attrs: u32,
            psfi: *mut ShFileInfoW,
            cb_file_info: u32,
            flags: u32,
        ) -> usize;
    }
    #[link(name = "user32")]
    extern "system" {
        fn DestroyIcon(h_icon: *mut c_void) -> i32;
        fn DrawIconEx(
            hdc: *mut c_void,
            x_left: i32,
            y_top: i32,
            h_icon: *mut c_void,
            cx_width: i32,
            cy_width: i32,
            step_if_ani_cur: u32,
            flicker_free_brush: *mut c_void,
            di_flags: u32,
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

    const SHGFI_ICON: u32 = 0x100;
    const SHGFI_LARGEICON: u32 = 0x0;
    const DI_NORMAL: u32 = 0x0003;
    const SZ: usize = 32;

    let wide: Vec<u16> = exe_path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut sfi = std::mem::zeroed::<ShFileInfoW>();
        let ret = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ret == 0 || sfi.h_icon.is_null() {
            return None;
        }
        let h_icon = sfi.h_icon;

        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        if hdc.is_null() {
            DestroyIcon(h_icon);
            return None;
        }

        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: SZ as i32,
                bi_height: -(SZ as i32), // top-down
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0, // BI_RGB
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(hdc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
        if hbmp.is_null() || bits.is_null() {
            DeleteDC(hdc);
            DestroyIcon(h_icon);
            return None;
        }

        let old = SelectObject(hdc, hbmp);
        std::ptr::write_bytes(bits.cast::<u8>(), 0, SZ * SZ * 4);
        let drew = DrawIconEx(
            hdc,
            0,
            0,
            h_icon,
            SZ as i32,
            SZ as i32,
            0,
            std::ptr::null_mut(),
            DI_NORMAL,
        );

        let mut rgba = vec![0u8; SZ * SZ * 4];
        if drew != 0 {
            let src = std::slice::from_raw_parts(bits.cast::<u8>(), SZ * SZ * 4);
            let mut any_alpha = false;
            for px in src.chunks_exact(4) {
                if px[3] != 0 {
                    any_alpha = true;
                    break;
                }
            }
            for (dst, px) in rgba.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                let (b, g, r, mut a) = (px[0], px[1], px[2], px[3]);
                if !any_alpha && (r != 0 || g != 0 || b != 0) {
                    a = 255;
                }
                dst[0] = r;
                dst[1] = g;
                dst[2] = b;
                dst[3] = a;
            }
        }

        SelectObject(hdc, old);
        DeleteObject(hbmp);
        DeleteDC(hdc);
        DestroyIcon(h_icon);

        if drew == 0 || rgba.iter().skip(3).step_by(4).all(|&a| a == 0) {
            None
        } else {
            Some((rgba, SZ, SZ))
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn query_foreground_app() -> Option<FocusedAppInfo> {
    None
}

#[cfg(not(windows))]
pub(crate) fn extract_icon_rgba(_exe_path: &str) -> Option<(Vec<u8>, usize, usize)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_file_explorer_windows_from_shell_chrome() {
        assert!(is_explorer_window_class("CabinetWClass"));
        assert!(is_explorer_window_class("ExploreWClass"));
        assert!(!is_explorer_window_class("Shell_TrayWnd"));
        assert!(!is_explorer_window_class("Progman"));
        assert!(!is_explorer_window_class("WorkerW"));
        assert_eq!(prettify_description("Windows Explorer"), "File Explorer");
        assert_eq!(prettify_description("Visual Studio Code"), "VS Code");
    }
}
