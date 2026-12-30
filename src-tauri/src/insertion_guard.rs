//! Smart paste safety guard + native Windows drag-and-drop & clipboard helpers.
//!
//! Before sending synthetic keystrokes (`Ctrl+V` / direct typing), checks:
//! 1. Did the user switch to a different top-level window since dictation started?
//! 2. Is there no editable text control focused (Windows UIA + Win32 caret check)?
//!
//! When an app hides its text UI from UI Automation (`Undetermined`), pasting is
//! allowed normally so custom GPU/terminal/editor apps keep working seamlessly.

use crate::settings::PasteMethod;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    SwitchedApp,
    NoTextField,
    BlockedElevated,
}

impl FallbackReason {
    pub fn label(self) -> &'static str {
        match self {
            FallbackReason::SwitchedApp => "Switched app",
            FallbackReason::NoTextField => "No text field",
            FallbackReason::BlockedElevated => "Admin app blocked paste",
        }
    }
}

/// Top-level shell windows that never host an editable text input (desktop, taskbar, alt-tab).
/// `Windows.UI.Core.CoreWindow` is intentionally excluded because Windows 11 Search
/// (`SearchHost.exe`) and Start Menu (`StartMenuExperienceHost.exe`) host real `Edit` (50004)
/// inputs inside a `CoreWindow` and must be probed via UI Automation.
#[cfg(any(windows, test))]
fn is_shell_chrome_class(cls: &str) -> bool {
    matches!(
        cls,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "MultitaskingViewFrame"
            | "XamlExplorerHostIslandWindow"
    )
}

#[cfg(any(windows, test))]
fn is_terminal_class(cls: &str) -> bool {
    matches!(
        cls,
        "CASCADIA_HOSTING_WINDOW_CLASS"
            | "ConsoleWindowClass"
            | "mintty"
            | "VirtualConsoleClass"
            | "org.wezfurlong.wezterm"
            | "Alacritty"
            | "kitty"
    )
}

#[cfg(any(windows, test))]
fn should_treat_as_switched(start_root: isize, current_root: isize) -> bool {
    start_root != 0 && current_root != 0 && start_root != current_root
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditVerdict {
    Editable,
    NonEditable,
    Undetermined,
}

/// Classify a UI Automation `CONTROLTYPE_ID` combined with read-only / TextEdit
/// pattern availability. Only returns `NonEditable` when confident so apps that
/// hide their internal text fields from UIA still receive pastes cleanly.
#[cfg(any(windows, test))]
fn classify_control_type(
    control_type: i32,
    value_read_only: Option<bool>,
    has_text_edit: bool,
    has_caret: bool,
    is_explorer_or_shell: bool,
) -> EditVerdict {
    if has_caret || has_text_edit {
        return EditVerdict::Editable;
    }
    if is_explorer_or_shell {
        // Explorer rename boxes expose Edit (50004); everything else in Explorer/desktop is non-editable.
        return if control_type == 50004 && value_read_only != Some(true) {
            EditVerdict::Editable
        } else {
            EditVerdict::NonEditable
        };
    }
    match control_type {
        // Edit, ComboBox
        50004 | 50003 => {
            if value_read_only == Some(true) {
                EditVerdict::NonEditable
            } else {
                EditVerdict::Editable
            }
        }
        // Document (e.g. browsers expose entire static web pages as Document with
        // value_read_only = None). Only treat as editable when UIA confirms it is
        // writable; caret / TextEdit checks already returned Editable above.
        50030 => {
            if value_read_only == Some(false) {
                EditVerdict::Editable
            } else {
                EditVerdict::NonEditable
            }
        }
        // Clearly non-editable UI controls
        50000 // Button
        | 50002 // CheckBox
        | 50005 // Hyperlink
        | 50006 // Image
        | 50007 // ListItem
        | 50008 // List
        | 50009 // Menu
        | 50010 // MenuBar
        | 50011 // MenuItem
        | 50013 // RadioButton
        | 50014 // ScrollBar
        | 50015 // Slider
        | 50016 // Spinner
        | 50017 // StatusBar
        | 50019 // TabItem
        | 50020 // Text (static label)
        | 50021 // ToolBar
        | 50023 // Tree
        | 50024 // TreeItem
        | 50026 // Group
        | 50028 // DataGrid
        | 50029 // DataItem
        | 50034 // Header
        | 50035 // HeaderItem
        | 50036 // Table
        | 50037 // TitleBar
        | 50038 // Separator
        | 50033 // Pane (outer view/canvas when no text input is focused)
        => EditVerdict::NonEditable,
        // Window (50032) and custom/unknown controls: browsers like Firefox/Zen return the
        // outer Window element when Gecko's accessibility tree does not expose the focused
        // input, so treat 50032 as Undetermined rather than blocking valid dictation.
        _ => EditVerdict::Undetermined,
    }
}

#[cfg(windows)]
fn sends_keys(paste_method: PasteMethod) -> bool {
    matches!(
        paste_method,
        PasteMethod::Direct
            | PasteMethod::CtrlV
            | PasteMethod::CtrlShiftV
            | PasteMethod::ShiftInsert
    )
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::cell::Cell;
    use std::mem::ManuallyDrop;
    use windows::core::{implement, Ref, BOOL, HRESULT};
    use windows::Win32::Foundation::{
        DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP,
        DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC, E_INVALIDARG, E_NOTIMPL, GlobalFree,
        HGLOBAL, HWND, OLE_E_ADVISENOTSUPPORTED, POINTL, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IAdviseSink, IDataObject,
        IDataObject_Impl, IEnumFORMATETC, IEnumFORMATETC_Impl, IEnumSTATDATA,
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, DATADIR_GET, DVASPECT_CONTENT, FORMATETC,
        STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl,
        RegisterDragDrop, RevokeDragDrop, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY,
        DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_TextEditPatternId,
        UIA_ValuePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, GA_ROOT, GUITHREADINFO,
    };

    fn is_window_cloaked(hwnd: HWND) -> bool {
        const DWMWA_CLOAKED: u32 = 14;
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmGetWindowAttribute(
                hwnd: *mut std::ffi::c_void,
                dw_attribute: u32,
                pv_attribute: *mut std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        let mut cloaked: u32 = 0;
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd.0,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<std::ffi::c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        hr == 0 && cloaked != 0
    }

    fn is_window_usable_foreground(hwnd: HWND) -> bool {
        !hwnd.0.is_null()
            && unsafe { IsWindowVisible(hwnd).as_bool() }
            && unsafe { !IsIconic(hwnd).as_bool() }
            && !is_window_cloaked(hwnd)
    }

    fn read_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }

    fn root_hwnd(hwnd: HWND) -> HWND {
        if hwnd.0.is_null() {
            return hwnd;
        }
        let anc = unsafe { GetAncestor(hwnd, GA_ROOT) };
        if anc.0.is_null() {
            hwnd
        } else {
            anc
        }
    }

    pub fn capture_start_hwnd() -> isize {
        unsafe {
            let fg = GetForegroundWindow();
            if !is_window_usable_foreground(fg) {
                return 0;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                return 0;
            }
            let cls = read_class_name(fg);
            if is_shell_chrome_class(&cls) {
                return 0;
            }
            root_hwnd(fg).0 as isize
        }
    }

    fn has_win32_caret(fg_hwnd: HWND) -> bool {
        unsafe {
            let tid = GetWindowThreadProcessId(fg_hwnd, None);
            if tid == 0 {
                return false;
            }
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(tid, &mut info).is_err() {
                return false;
            }
            // Require a real caret window handle (GUI_CARETBLINKING can linger after focus loss).
            !info.hwndCaret.0.is_null()
        }
    }

    fn probe_editability(fg_hwnd: HWND) -> EditVerdict {
        let cls = read_class_name(fg_hwnd);
        if is_shell_chrome_class(&cls) {
            log::debug!("InsertionGuard probe: hwnd=0x{:x} cls={cls} -> NonEditable (shell chrome)", fg_hwnd.0 as usize);
            return EditVerdict::NonEditable;
        }
        let is_explorer = matches!(cls.as_str(), "CabinetWClass" | "ExploreWClass");
        let caret = has_win32_caret(fg_hwnd);
        if caret {
            log::debug!("InsertionGuard probe: hwnd=0x{:x} cls={cls} caret=true -> Editable", fg_hwnd.0 as usize);
            return EditVerdict::Editable;
        }

        // Run UIA probe on the calling worker thread (MTA if uninitialized).
        struct CoUninitGuard(bool);
        impl Drop for CoUninitGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let _co_guard = CoUninitGuard(hr.is_ok());
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            let v = if is_explorer {
                EditVerdict::NonEditable
            } else {
                EditVerdict::Undetermined
            };
            log::debug!("InsertionGuard probe: hwnd=0x{:x} cls={cls} CoInitializeEx err={hr:?} -> {v:?}", fg_hwnd.0 as usize);
            return v;
        }

        (|| -> EditVerdict {
            let automation: IUIAutomation =
                match unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
                    Ok(a) => a,
                    Err(e) => {
                        let v = if is_explorer {
                            EditVerdict::NonEditable
                        } else {
                            EditVerdict::Undetermined
                        };
                        log::debug!("InsertionGuard probe: hwnd=0x{:x} cls={cls} CoCreateInstance err={e:?} -> {v:?}", fg_hwnd.0 as usize);
                        return v;
                    }
                };
            let elem = match unsafe { automation.GetFocusedElement() } {
                Ok(e) => e,
                Err(e) => {
                    // No element holds keyboard focus (e.g. desktop or transition state).
                    log::debug!("InsertionGuard probe: hwnd=0x{:x} cls={cls} GetFocusedElement err={e:?} -> NonEditable", fg_hwnd.0 as usize);
                    return EditVerdict::NonEditable;
                }
            };
            let control_type = unsafe { elem.CurrentControlType() }
                .map(|c| c.0)
                .unwrap_or(0);
            let elem_cls = unsafe { elem.CurrentClassName() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            let value_read_only = unsafe { elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
                .ok()
                .and_then(|vp| unsafe { vp.CurrentIsReadOnly() }.ok())
                .map(|b| b.as_bool());
            let has_text_edit = unsafe { elem.GetCurrentPattern(UIA_TextEditPatternId) }.is_ok();
            let explorer_or_shell = is_explorer
                || matches!(
                    elem_cls.as_str(),
                    "DirectUIHWND"
                        | "SysListView32"
                        | "SHELLDLL_DefView"
                        | "MSTaskListWClass"
                        | "Taskbar.TaskbarFrame"
                        | "DesktopWindowXamlSource"
                        | "Windows.UI.Input.InputSite.WindowClass"
                );
            let v = if is_terminal_class(&cls)
                && !explorer_or_shell
                && matches!(control_type, 0 | 50025 | 50032 | 50033)
            {
                // Terminals accept pasted input directly even though UIA reports Window/Pane.
                EditVerdict::Editable
            } else {
                classify_control_type(
                    control_type,
                    value_read_only,
                    has_text_edit,
                    false,
                    explorer_or_shell,
                )
            };
            log::debug!(
                "InsertionGuard probe: cls={cls} elem_cls={elem_cls} controlType={control_type} readOnly={value_read_only:?} textEdit={has_text_edit} -> {v:?}"
            );
            v
        })()
    }

    pub fn check_before_paste(
        start_hwnd: isize,
        paste_method: PasteMethod,
    ) -> Option<FallbackReason> {
        if !sends_keys(paste_method) {
            return None;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !is_window_usable_foreground(fg) {
            let cls = if fg.0.is_null() {
                "<null>".to_string()
            } else {
                read_class_name(fg)
            };
            let visible = !fg.0.is_null() && unsafe { IsWindowVisible(fg).as_bool() };
            let iconic = !fg.0.is_null() && unsafe { IsIconic(fg).as_bool() };
            let cloaked = !fg.0.is_null() && is_window_cloaked(fg);
            log::info!(
                "InsertionGuard: foreground window unusable (hwnd=0x{:x} cls={cls} visible={visible} iconic={iconic} cloaked={cloaked}); showing transcript card",
                fg.0 as usize
            );
            return Some(FallbackReason::NoTextField);
        }
        // Check Saystroke's own native egui window directly via ctx.wants_keyboard_input().
        let mut fg_pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut fg_pid)) };
        if fg_pid != 0 && fg_pid == unsafe { GetCurrentProcessId() } {
            return if crate::ui::bridge::hub_wants_keyboard_input() {
                None
            } else {
                log::info!("InsertionGuard: Saystroke window focused without text input; showing transcript card");
                Some(FallbackReason::NoTextField)
            };
        }
        let cur_root = root_hwnd(fg).0 as isize;
        if should_treat_as_switched(start_hwnd, cur_root) {
            log::info!(
                "InsertionGuard: target window changed (start=0x{start_hwnd:x} cur=0x{cur_root:x}); showing transcript card"
            );
            return Some(FallbackReason::SwitchedApp);
        }
        match probe_editability(fg) {
            EditVerdict::NonEditable => {
                log::info!("InsertionGuard: focused element is not editable; showing transcript card");
                Some(FallbackReason::NoTextField)
            }
            EditVerdict::Editable | EditVerdict::Undetermined => None,
        }
    }

    fn alloc_unicode_hglobal(text: &str) -> windows::core::Result<HGLOBAL> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * std::mem::size_of::<u16>();
        unsafe {
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(Some(hmem));
                return Err(windows::core::Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            Ok(hmem)
        }
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        let hmem = alloc_unicode_hglobal(text).map_err(|e| format!("clipboard alloc failed: {e}"))?;
        for attempt in 0..3 {
            let opened = unsafe { OpenClipboard(None) };
            if opened.is_ok() {
                let res = unsafe {
                    if let Err(e) = EmptyClipboard() {
                        let _ = CloseClipboard();
                        Err(format!("EmptyClipboard failed: {e}"))
                    } else {
                        let set_res = SetClipboardData(
                            CF_UNICODETEXT.0 as u32,
                            Some(windows::Win32::Foundation::HANDLE(hmem.0)),
                        );
                        let _ = CloseClipboard();
                        set_res
                            .map(|_| ())
                            .map_err(|e| format!("SetClipboardData failed: {e}"))
                    }
                };
                return match res {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        unsafe { let _ = GlobalFree(Some(hmem)); }
                        Err(e)
                    }
                };
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(18));
            }
        }
        unsafe { let _ = GlobalFree(Some(hmem)); }
        Err("Clipboard is busy".to_string())
    }

    fn unicode_formatetc() -> FORMATETC {
        FORMATETC {
            cfFormat: CF_UNICODETEXT.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        }
    }

    #[implement(IEnumFORMATETC)]
    struct SingleFormatEnum {
        index: Cell<usize>,
    }

    impl IEnumFORMATETC_Impl for SingleFormatEnum_Impl {
        fn Next(
            &self,
            celt: u32,
            rgelt: *mut FORMATETC,
            pceltfetched: *mut u32,
        ) -> HRESULT {
            if rgelt.is_null() {
                return E_INVALIDARG;
            }
            if celt > 1 && pceltfetched.is_null() {
                return E_INVALIDARG;
            }
            if self.index.get() == 0 && celt >= 1 {
                unsafe {
                    *rgelt = unicode_formatetc();
                    if !pceltfetched.is_null() {
                        *pceltfetched = 1;
                    }
                }
                self.index.set(1);
                S_OK
            } else {
                if !pceltfetched.is_null() {
                    unsafe { *pceltfetched = 0 };
                }
                S_FALSE
            }
        }

        fn Skip(&self, celt: u32) -> windows::core::Result<()> {
            if celt == 0 {
                return Ok(());
            }
            if self.index.get() == 0 && celt == 1 {
                self.index.set(1);
                Ok(())
            } else {
                self.index.set(1);
                Err(S_FALSE.into())
            }
        }

        fn Reset(&self) -> windows::core::Result<()> {
            self.index.set(0);
            Ok(())
        }

        fn Clone(&self) -> windows::core::Result<IEnumFORMATETC> {
            Ok(SingleFormatEnum {
                index: Cell::new(self.index.get()),
            }
            .into())
        }
    }

    #[implement(IDataObject)]
    struct TextDataObject {
        text: String,
    }

    impl IDataObject_Impl for TextDataObject_Impl {
        fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
            if pformatetcin.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let fmt = unsafe { &*pformatetcin };
            if fmt.cfFormat != CF_UNICODETEXT.0
                || fmt.dwAspect != DVASPECT_CONTENT.0
                || fmt.lindex != -1
                || (fmt.tymed & (TYMED_HGLOBAL.0 as u32)) == 0
            {
                return Err(DV_E_FORMATETC.into());
            }
            let hmem = alloc_unicode_hglobal(&self.text)?;
            Ok(STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: hmem },
                pUnkForRelease: ManuallyDrop::new(None),
            })
        }

        fn GetDataHere(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *mut STGMEDIUM,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
            if pformatetc.is_null() {
                return E_INVALIDARG;
            }
            let fmt = unsafe { &*pformatetc };
            if fmt.cfFormat == CF_UNICODETEXT.0
                && fmt.dwAspect == DVASPECT_CONTENT.0
                && fmt.lindex == -1
                && (fmt.tymed & (TYMED_HGLOBAL.0 as u32)) != 0
            {
                S_OK
            } else {
                DV_E_FORMATETC
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            pformatectin: *const FORMATETC,
            pformatetcout: *mut FORMATETC,
        ) -> HRESULT {
            if pformatectin.is_null() || pformatetcout.is_null() {
                return E_INVALIDARG;
            }
            unsafe {
                *pformatetcout = *pformatectin;
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
            DATA_S_SAMEFORMATETC
        }

        fn SetData(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *const STGMEDIUM,
            _frelease: BOOL,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumFormatEtc(&self, dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(E_NOTIMPL.into());
            }
            Ok(SingleFormatEnum {
                index: Cell::new(0),
            }
            .into())
        }

        fn DAdvise(
            &self,
            _pformatetc: *const FORMATETC,
            _advf: u32,
            _padvsink: Ref<'_, IAdviseSink>,
        ) -> windows::core::Result<u32> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
    }

    thread_local! {
        static SELF_DRAG_ACTIVE: Cell<bool> = const { Cell::new(false) };
    }

    struct SelfDragGuard;
    impl SelfDragGuard {
        fn enter() -> Self {
            SELF_DRAG_ACTIVE.with(|c| c.set(true));
            Self
        }
    }
    impl Drop for SelfDragGuard {
        fn drop(&mut self) {
            SELF_DRAG_ACTIVE.with(|c| c.set(false));
        }
    }

    /// Minimal `IDropTarget` registered on the Transcript Card so OLE `DoDragDrop`
    /// never sees the card itself as a forbidden (`DROPEFFECT_NONE`) zone while you
    /// start dragging out of it. Releasing back onto the card returns `DROPEFFECT_NONE`
    /// in `Drop` so it cancels cleanly without dismissing the card.
    #[implement(IDropTarget)]
    struct SelfDropTarget;

    impl IDropTarget_Impl for SelfDropTarget_Impl {
        fn DragEnter(
            &self,
            _pdataobj: Ref<'_, IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            if !pdweffect.is_null() {
                let eff = if SELF_DRAG_ACTIVE.with(|c| c.get()) {
                    unsafe { DROPEFFECT((*pdweffect).0 & DROPEFFECT_COPY.0) }
                } else {
                    DROPEFFECT_NONE
                };
                unsafe { *pdweffect = eff };
            }
            Ok(())
        }

        fn DragOver(
            &self,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            if !pdweffect.is_null() {
                let eff = if SELF_DRAG_ACTIVE.with(|c| c.get()) {
                    unsafe { DROPEFFECT((*pdweffect).0 & DROPEFFECT_COPY.0) }
                } else {
                    DROPEFFECT_NONE
                };
                unsafe { *pdweffect = eff };
            }
            Ok(())
        }

        fn DragLeave(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn Drop(
            &self,
            _pdataobj: Ref<'_, IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            if !pdweffect.is_null() {
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            Ok(())
        }
    }

    pub fn register_self_drop_target(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let target: IDropTarget = SelfDropTarget.into();
        if let Err(e) = unsafe { RegisterDragDrop(HWND(hwnd as *mut _), &target) } {
            log::debug!("RegisterDragDrop on Flow Bar failed: {e}");
        }
    }

    pub fn revoke_self_drop_target(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let _ = unsafe { RevokeDragDrop(HWND(hwnd as *mut _)) };
    }

    #[implement(IDropSource)]
    struct TextDropSource;

    impl IDropSource_Impl for TextDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                return DRAGDROP_S_CANCEL;
            }
            if !grfkeystate.contains(MK_LBUTTON) {
                return DRAGDROP_S_DROP;
            }
            S_OK
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// Launches a synchronous native Windows OLE drag-and-drop operation carrying
    /// `text` as `CF_UNICODETEXT`. Requires `OleInitialize` on the calling thread.
    /// Returns `true` when the user dropped the text into a target application.
    pub fn start_text_drag(_source_hwnd: isize, text: &str) -> bool {
        let _guard = SelfDragGuard::enter();
        let data_obj: IDataObject = TextDataObject {
            text: text.to_string(),
        }
        .into();
        let drop_src: IDropSource = TextDropSource.into();
        let mut effect = DROPEFFECT_NONE;
        let hr = unsafe { DoDragDrop(&data_obj, &drop_src, DROPEFFECT_COPY, &mut effect) };
        hr == DRAGDROP_S_DROP && effect.0 != 0
    }
}

pub fn capture_start_hwnd() -> isize {
    #[cfg(windows)]
    {
        win::capture_start_hwnd()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub fn check_before_paste(start_hwnd: isize, paste_method: PasteMethod) -> Option<FallbackReason> {
    #[cfg(windows)]
    {
        win::check_before_paste(start_hwnd, paste_method)
    }
    #[cfg(not(windows))]
    {
        let _ = (start_hwnd, paste_method);
        None
    }
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::copy_text_to_clipboard(text)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Clipboard copy unavailable on this platform".to_string())
    }
}

#[cfg(windows)]
pub fn start_text_drag(source_hwnd: isize, text: &str) -> bool {
    win::start_text_drag(source_hwnd, text)
}

#[cfg(windows)]
pub fn register_self_drop_target(hwnd: isize) {
    win::register_self_drop_target(hwnd)
}

#[cfg(windows)]
pub fn revoke_self_drop_target(hwnd: isize) {
    win::revoke_self_drop_target(hwnd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switched_window_detection() {
        assert!(!should_treat_as_switched(0, 123));
        assert!(!should_treat_as_switched(123, 0));
        assert!(!should_treat_as_switched(123, 123));
        assert!(should_treat_as_switched(123, 456));
    }

    #[test]
    fn shell_chrome_classes_are_detected() {
        assert!(is_shell_chrome_class("Shell_TrayWnd"));
        assert!(is_shell_chrome_class("Progman"));
        assert!(!is_shell_chrome_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn control_type_classification_handles_readonly_and_unknown() {
        assert_eq!(
            classify_control_type(50004, Some(false), false, false, false),
            EditVerdict::Editable
        );
        assert_eq!(
            classify_control_type(50004, Some(true), false, false, false),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50000, None, false, false, false),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50000, None, false, true, false),
            EditVerdict::Editable
        );
        // Window (50032) stays Undetermined so browsers like Firefox/Zen whose UIA tree
        // returns the outer container still receive pasted text.
        assert_eq!(
            classify_control_type(50032, None, false, false, false),
            EditVerdict::Undetermined
        );
        assert_eq!(
            classify_control_type(50033, None, false, false, false),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50033, None, false, true, false),
            EditVerdict::Editable
        );
        assert!(is_terminal_class("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(is_terminal_class("ConsoleWindowClass"));
        assert!(!is_terminal_class("Chrome_WidgetWin_1"));
        assert!(!is_terminal_class("MozillaWindowClass"));
        assert_eq!(
            classify_control_type(50033, None, false, false, true),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50004, Some(false), false, false, true),
            EditVerdict::Editable
        );
        // Document requires confirmed writability or TextEdit/caret to avoid pasting into static web pages.
        assert_eq!(
            classify_control_type(50030, None, false, false, false),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50030, Some(true), false, false, false),
            EditVerdict::NonEditable
        );
        assert_eq!(
            classify_control_type(50030, Some(false), false, false, false),
            EditVerdict::Editable
        );
        assert_eq!(
            classify_control_type(50030, None, true, false, false),
            EditVerdict::Editable
        );
        assert!(is_shell_chrome_class("XamlExplorerHostIslandWindow"));
        assert!(is_shell_chrome_class("WorkerW"));
        // CoreWindow / XAML islands host Windows Search & Start input boxes and must be probed via UIA.
        assert!(!is_shell_chrome_class("Windows.UI.Core.CoreWindow"));
        assert!(!is_shell_chrome_class("DesktopWindowXamlSource"));
        assert!(!is_shell_chrome_class("Windows.UI.Input.InputSite.WindowClass"));
    }
}
