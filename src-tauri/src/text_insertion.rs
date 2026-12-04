//! Safe, explicit insertion into the external Windows field that owned focus
//! before the capture overlay opened (AC-AAT-capture-07/08).
//!
//! The module stores only ephemeral native identifiers. Text, window titles,
//! executable paths and control names never enter this state or the logs.

use crate::error::{AppError, AppResult, ErrorCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertionTarget {
    window: usize,
    process_id: u32,
    process_started_at: u64,
    runtime_id: Vec<i32>,
    dictation: bool,
    focus_window: usize,
}

#[derive(Debug, Default)]
struct InsertionState {
    target: Option<TargetRecord>,
    pending: bool,
}

#[derive(Debug, Clone)]
struct TargetRecord {
    target: InsertionTarget,
    cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub struct InsertionLease {
    target: InsertionTarget,
    cancelled: Arc<AtomicBool>,
}

impl InsertionLease {
    fn target(&self) -> &InsertionTarget {
        &self.target
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// Serialises insertion and owns the target only for the current capture.
/// Repeated commands cannot obtain a second lease while the first is pending.
#[derive(Debug, Default)]
pub struct InsertionCoordinator {
    state: Mutex<InsertionState>,
}

impl InsertionCoordinator {
    pub fn replace(&self, target: Option<InsertionTarget>) -> bool {
        let available = target.is_some();
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = state.target.take() {
            previous.cancelled.store(true, Ordering::Release);
        }
        state.target = target.map(|target| TargetRecord {
            target,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        state.pending = false;
        available
    }

    pub fn clear(&self) {
        self.replace(None);
    }

    pub fn begin(&self) -> AppResult<InsertionLease> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.pending {
            return Err(AppError::with_message(
                ErrorCode::InvalidTransition,
                "A inserção já está em andamento.",
            ));
        }
        let record = state.target.clone().ok_or_else(|| {
            AppError::with_message(
                ErrorCode::TextTargetUnavailable,
                "O campo anterior não está mais disponível. Copie e cole o texto manualmente.",
            )
        })?;
        state.pending = true;
        Ok(InsertionLease {
            target: record.target,
            cancelled: record.cancelled,
        })
    }

    /// Finishes a lease. Clipboard failure keeps a still-valid target for one
    /// retry; every target/focus/input failure revokes it fail-closed.
    pub fn finish(&self, keep_target: bool) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.pending = false;
        if !keep_target {
            if let Some(target) = state.target.take() {
                target.cancelled.store(true, Ordering::Release);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertionFailure {
    TargetGone,
    TargetChanged,
    NotEditable,
    Password,
    HigherIntegrity,
    FocusDenied,
    InputDenied,
    Unsupported,
}

impl InsertionFailure {
    pub fn user_message(self) -> &'static str {
        match self {
            Self::TargetGone | Self::TargetChanged => {
                "O campo anterior mudou ou foi fechado. O texto continua copiado para você colar manualmente."
            }
            Self::NotEditable => {
                "O campo anterior não aceita mais edição. O texto continua copiado para você colar manualmente."
            }
            Self::Password => {
                "Por segurança, o AudioText não insere texto em campos de senha. O texto continua copiado."
            }
            Self::HigherIntegrity => {
                "O Windows não permite inserir em um aplicativo executado como administrador. O texto continua copiado."
            }
            Self::FocusDenied | Self::InputDenied | Self::Unsupported => {
                "O Windows não permitiu inserir no campo anterior. O texto continua copiado para você colar manualmente."
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{InsertionFailure, InsertionLease, InsertionTarget};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::thread;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, RPC_E_CHANGED_MODE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
        TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Ole::{
        SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
        IUIAutomationValuePattern, UIA_TextPatternId, UIA_ValuePatternId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild,
        IsWindow, SetForegroundWindow, GUITHREADINFO,
    };

    struct ComScope {
        should_uninitialize: bool,
    }

    impl ComScope {
        fn enter() -> Result<Self, InsertionFailure> {
            let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if result.is_ok() {
                return Ok(Self {
                    should_uninitialize: true,
                });
            }
            if result == RPC_E_CHANGED_MODE {
                return Ok(Self {
                    should_uninitialize: false,
                });
            }
            Err(InsertionFailure::Unsupported)
        }
    }

    impl Drop for ComScope {
        fn drop(&mut self) {
            if self.should_uninitialize {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct SafeArrayOwner(*mut windows::Win32::System::Com::SAFEARRAY);

    impl Drop for SafeArrayOwner {
        fn drop(&mut self) {
            if !self.0.is_null() {
                let _ = unsafe { SafeArrayDestroy(self.0) };
            }
        }
    }

    struct OwnedHandle(HANDLE);

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                let _ = unsafe { CloseHandle(self.0) };
            }
        }
    }

    fn create_automation() -> Result<IUIAutomation, InsertionFailure> {
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
            .map_err(|_| InsertionFailure::Unsupported)
    }

    fn runtime_id(element: &IUIAutomationElement) -> Result<Vec<i32>, InsertionFailure> {
        let array = SafeArrayOwner(
            unsafe { element.GetRuntimeId() }.map_err(|_| InsertionFailure::Unsupported)?,
        );
        if array.0.is_null() {
            return Err(InsertionFailure::Unsupported);
        }
        let lower =
            unsafe { SafeArrayGetLBound(array.0, 1) }.map_err(|_| InsertionFailure::Unsupported)?;
        let upper =
            unsafe { SafeArrayGetUBound(array.0, 1) }.map_err(|_| InsertionFailure::Unsupported)?;
        if upper < lower || upper - lower > 128 {
            return Err(InsertionFailure::Unsupported);
        }

        let mut id = Vec::with_capacity((upper - lower + 1) as usize);
        for index in lower..=upper {
            let mut value = 0i32;
            unsafe {
                SafeArrayGetElement(array.0, &index, (&mut value as *mut i32).cast::<c_void>())
            }
            .map_err(|_| InsertionFailure::Unsupported)?;
            id.push(value);
        }
        if id.is_empty() {
            return Err(InsertionFailure::Unsupported);
        }
        Ok(id)
    }

    fn inspect_editable_element(
        element: &IUIAutomationElement,
        process_id: u32,
        terminal: bool,
    ) -> Result<Vec<i32>, InsertionFailure> {
        let element_process =
            unsafe { element.CurrentProcessId() }.map_err(|_| InsertionFailure::TargetChanged)?;
        if element_process < 0 || element_process as u32 != process_id {
            return Err(InsertionFailure::TargetChanged);
        }
        if !unsafe { element.CurrentIsEnabled() }
            .map_err(|_| InsertionFailure::NotEditable)?
            .as_bool()
            || !unsafe { element.CurrentIsKeyboardFocusable() }
                .map_err(|_| InsertionFailure::NotEditable)?
                .as_bool()
        {
            return Err(InsertionFailure::NotEditable);
        }
        if unsafe { element.CurrentIsPassword() }
            .map_err(|_| InsertionFailure::Password)?
            .as_bool()
        {
            return Err(InsertionFailure::Password);
        }

        match unsafe {
            element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        } {
            Ok(value_pattern) => {
                if unsafe { value_pattern.CurrentIsReadOnly() }
                    .map_err(|_| InsertionFailure::NotEditable)?
                    .as_bool()
                {
                    return Err(InsertionFailure::NotEditable);
                }
            }
            Err(_) if terminal => {
                // Windows Terminal and Console Host expose TextPattern instead
                // of ValuePattern. Never extend this to arbitrary read-only documents.
                let _: IUIAutomationTextPattern =
                    unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) }
                        .map_err(|_| InsertionFailure::NotEditable)?;
            }
            Err(_) => return Err(InsertionFailure::NotEditable),
        }
        runtime_id(element)
    }

    fn is_terminal_window(window: HWND, dictation: bool) -> bool {
        let mut class = [0u16; 256];
        let length = unsafe { GetClassNameW(window, &mut class) };
        length > 0
            && super::allows_terminal_pattern(
                dictation,
                &String::from_utf16_lossy(&class[..length as usize]),
            )
    }

    fn process_integrity_level(process_id: u32) -> Option<u32> {
        unsafe {
            let process = if process_id == std::process::id() {
                None
            } else {
                Some(OwnedHandle(
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?,
                ))
            };
            let process_handle = match process.as_ref() {
                Some(handle) => handle.0,
                None => GetCurrentProcess(),
            };

            let mut token = HANDLE::default();
            OpenProcessToken(process_handle, TOKEN_QUERY, &mut token).ok()?;
            let token = OwnedHandle(token);

            let mut required = 0u32;
            let _ = GetTokenInformation(token.0, TokenIntegrityLevel, None, 0, &mut required);
            if required == 0 {
                return None;
            }
            let words = (required as usize).div_ceil(size_of::<usize>());
            let mut buffer = vec![0usize; words];
            GetTokenInformation(
                token.0,
                TokenIntegrityLevel,
                Some(buffer.as_mut_ptr().cast::<c_void>()),
                required,
                &mut required,
            )
            .ok()?;

            let label = &*(buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
            let sid = label.Label.Sid;
            let count = GetSidSubAuthorityCount(sid);
            if count.is_null() || *count == 0 {
                return None;
            }
            let level = GetSidSubAuthority(sid, (*count - 1) as u32);
            (!level.is_null()).then_some(*level)
        }
    }

    fn target_is_not_higher_integrity(process_id: u32) -> bool {
        match (
            process_integrity_level(std::process::id()),
            process_integrity_level(process_id),
        ) {
            (Some(current), Some(target)) => target <= current,
            _ => false,
        }
    }

    fn process_started_at(process_id: u32) -> Option<u64> {
        unsafe {
            let process = OwnedHandle(
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?,
            );
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
            Some(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
        }
    }

    pub fn capture_target() -> Option<InsertionTarget> {
        capture_target_in_mode(false)
    }

    pub fn capture_dictation_target() -> Option<InsertionTarget> {
        // Global dictation pastes into the user's keyboard destination. WebView,
        // Electron and terminal controls need not expose UIA ValuePattern, and
        // their accessibility provider may belong to a separate renderer PID.
        let window = unsafe { GetForegroundWindow() };
        let mut process_id = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
        if process_id == 0
            || process_id == std::process::id()
            || !target_is_not_higher_integrity(process_id)
        {
            return None;
        }
        let focus_window = native_focus(window).ok()?;
        let _com = ComScope::enter().ok();
        let automation = create_automation().ok();
        let runtime_id = settled_dictation_element_id(automation.as_ref(), window).ok()?;
        if unsafe { GetForegroundWindow() } != window {
            return None;
        }
        Some(InsertionTarget {
            window: window.0 as usize,
            process_id,
            process_started_at: process_started_at(process_id)?,
            runtime_id,
            dictation: true,
            focus_window,
        })
    }

    fn native_focus(window: HWND) -> Result<usize, InsertionFailure> {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetGUIThreadInfo(0, &mut info) }.map_err(|_| InsertionFailure::FocusDenied)?;
        if info.hwndFocus.0.is_null()
            || (info.hwndFocus != window && !unsafe { IsChild(window, info.hwndFocus) }.as_bool())
        {
            return Err(InsertionFailure::TargetChanged);
        }
        Ok(info.hwndFocus.0 as usize)
    }

    fn dictation_element_id(
        automation: Option<&IUIAutomation>,
    ) -> Result<Vec<i32>, InsertionFailure> {
        let Some(element) = automation.and_then(|a| unsafe { a.GetFocusedElement() }.ok()) else {
            return Ok(Vec::new());
        };
        if unsafe { element.CurrentIsPassword() }.is_ok_and(|value| value.as_bool()) {
            return Err(InsertionFailure::Password);
        }
        if unsafe { element.CurrentIsEnabled() }.is_ok_and(|value| !value.as_bool()) {
            return Err(InsertionFailure::NotEditable);
        }
        if let Ok(value) =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        {
            if unsafe { value.CurrentIsReadOnly() }.is_ok_and(|value| value.as_bool()) {
                return Err(InsertionFailure::NotEditable);
            }
        }
        // UIA is an additional identity guard, not a prerequisite for typing.
        Ok(runtime_id(&element).unwrap_or_default())
    }

    fn settled_dictation_element_id(
        automation: Option<&IUIAutomation>,
        window: HWND,
    ) -> Result<Vec<i32>, InsertionFailure> {
        // Chromium activates accessibility lazily: its first focused element
        // can be a generic pane, replaced shortly afterwards by the editor.
        // Capture that settled identity so insertion does not mistake provider
        // initialization for the user moving to another field.
        let mut previous = dictation_element_id(automation)?;
        for attempt in 1..=8 {
            thread::sleep(Duration::from_millis(100));
            if unsafe { GetForegroundWindow() } != window {
                return Err(InsertionFailure::TargetChanged);
            }
            let current = dictation_element_id(automation)?;
            if attempt >= 3 && current == previous {
                return Ok(current);
            }
            previous = current;
        }
        Err(InsertionFailure::TargetChanged)
    }

    fn capture_target_in_mode(dictation: bool) -> Option<InsertionTarget> {
        let _com = ComScope::enter().ok()?;
        let window = unsafe { GetForegroundWindow() };
        if window.0.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
        if process_id == 0
            || process_id == std::process::id()
            || !target_is_not_higher_integrity(process_id)
        {
            return None;
        }

        let automation = create_automation().ok()?;
        let element = unsafe { automation.GetFocusedElement() }.ok()?;
        let runtime_id =
            inspect_editable_element(&element, process_id, is_terminal_window(window, dictation))
                .ok()?;
        Some(InsertionTarget {
            window: window.0 as usize,
            process_id,
            process_started_at: process_started_at(process_id)?,
            runtime_id,
            dictation,
            focus_window: 0,
        })
    }

    fn target_window(target: &InsertionTarget) -> HWND {
        HWND(target.window as *mut c_void)
    }

    fn validate_window(target: &InsertionTarget) -> Result<HWND, InsertionFailure> {
        let window = target_window(target);
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            return Err(InsertionFailure::TargetGone);
        }
        let mut process_id = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
        if process_id != target.process_id {
            return Err(InsertionFailure::TargetChanged);
        }
        if process_started_at(process_id) != Some(target.process_started_at) {
            return Err(InsertionFailure::TargetChanged);
        }
        if !target_is_not_higher_integrity(process_id) {
            return Err(InsertionFailure::HigherIntegrity);
        }
        Ok(window)
    }

    fn keyboard_input(
        key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY,
        key_up: bool,
    ) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: 0,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_paste_once() -> Result<(), InsertionFailure> {
        let input = [
            keyboard_input(VK_CONTROL, false),
            keyboard_input(VK_V, false),
            keyboard_input(VK_V, true),
            keyboard_input(VK_CONTROL, true),
        ];
        let inserted = unsafe { SendInput(&input, size_of::<INPUT>() as i32) };
        if inserted == input.len() as u32 {
            return Ok(());
        }

        // Best-effort cleanup only releases modifiers; it never sends another
        // character or shortcut after a partial/denied SendInput.
        let cleanup = [keyboard_input(VK_V, true), keyboard_input(VK_CONTROL, true)];
        let _ = unsafe { SendInput(&cleanup, size_of::<INPUT>() as i32) };
        Err(InsertionFailure::InputDenied)
    }

    pub fn insert_into_target(lease: &InsertionLease) -> Result<(), InsertionFailure> {
        if lease.is_cancelled() {
            return Err(InsertionFailure::TargetChanged);
        }
        let target = lease.target();
        let _com = ComScope::enter().ok();
        let automation = create_automation().ok();
        let window = validate_window(target)?;
        // A quick transcription may finish while Ctrl+Alt+D is still held.
        // Wait for physical modifiers; never release keys owned by the user.
        let modifiers = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];
        let mut released = false;
        for _ in 0..80 {
            if lease.is_cancelled() {
                return Err(InsertionFailure::TargetChanged);
            }
            if modifiers
                .iter()
                .all(|key| unsafe { GetAsyncKeyState(key.0 as i32) } >= 0)
            {
                released = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        if !released {
            return Err(InsertionFailure::InputDenied);
        }
        validate_window(target)?;
        if target.dictation && unsafe { GetForegroundWindow() } != window {
            return Err(InsertionFailure::TargetChanged);
        }
        if target.dictation {
            let focus = native_focus(window)?;
            let current_id = dictation_element_id(automation.as_ref())?;
            if !super::dictation_focus_matches(
                target.focus_window,
                focus,
                &target.runtime_id,
                &current_id,
            ) || lease.is_cancelled()
                || unsafe { GetForegroundWindow() } != window
            {
                return Err(InsertionFailure::TargetChanged);
            }
            return send_paste_once();
        }
        let automation = automation.ok_or(InsertionFailure::Unsupported)?;
        if !target.dictation && !unsafe { SetForegroundWindow(window) }.as_bool() {
            return Err(InsertionFailure::FocusDenied);
        }

        let mut saw_foreground = false;
        for _ in 0..20 {
            if unsafe { GetForegroundWindow() } == window {
                saw_foreground = true;
                if let Ok(element) = unsafe { automation.GetFocusedElement() } {
                    match inspect_editable_element(
                        &element,
                        target.process_id,
                        is_terminal_window(window, target.dictation),
                    ) {
                        Ok(runtime_id) if runtime_id == target.runtime_id => {
                            if lease.is_cancelled() || unsafe { GetForegroundWindow() } != window {
                                return Err(InsertionFailure::TargetChanged);
                            }
                            return send_paste_once();
                        }
                        Err(InsertionFailure::Password) => return Err(InsertionFailure::Password),
                        Err(InsertionFailure::NotEditable) => {
                            return Err(InsertionFailure::NotEditable)
                        }
                        _ => {}
                    }
                }
            }
            thread::sleep(Duration::from_millis(25));
        }

        if saw_foreground {
            Err(InsertionFailure::TargetChanged)
        } else {
            Err(InsertionFailure::FocusDenied)
        }
    }
}

#[cfg(target_os = "windows")]
pub use platform::{capture_dictation_target, capture_target, insert_into_target};

#[cfg(any(target_os = "windows", test))]
fn dictation_focus_matches(
    expected_window: usize,
    actual_window: usize,
    expected_id: &[i32],
    actual_id: &[i32],
) -> bool {
    expected_window != 0
        && expected_window == actual_window
        && (expected_id.is_empty() || expected_id == actual_id)
}

#[cfg(any(target_os = "windows", test))]
fn allows_terminal_pattern(dictation: bool, class: &str) -> bool {
    dictation
        && matches!(
            class,
            "CASCADIA_HOSTING_WINDOW_CLASS" | "ConsoleWindowClass"
        )
}

#[cfg(not(target_os = "windows"))]
pub fn capture_dictation_target() -> Option<InsertionTarget> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn capture_target() -> Option<InsertionTarget> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn insert_into_target(_: &InsertionLease) -> Result<(), InsertionFailure> {
    Err(InsertionFailure::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: i32) -> InsertionTarget {
        InsertionTarget {
            window: 10,
            process_id: 20,
            process_started_at: 30,
            runtime_id: vec![id],
            dictation: false,
            focus_window: 0,
        }
    }

    #[test]
    fn missing_target_is_refused_before_any_side_effect() {
        let coordinator = InsertionCoordinator::default();
        assert_eq!(
            coordinator.begin().unwrap_err().code,
            ErrorCode::TextTargetUnavailable
        );
    }

    #[test]
    fn repeated_activation_cannot_obtain_a_second_pending_lease() {
        let coordinator = InsertionCoordinator::default();
        assert!(coordinator.replace(Some(target(1))));
        assert_eq!(coordinator.begin().unwrap().target, target(1));
        assert_eq!(
            coordinator.begin().unwrap_err().code,
            ErrorCode::InvalidTransition
        );
    }

    #[test]
    fn clipboard_failure_can_release_and_retry_the_same_valid_target() {
        let coordinator = InsertionCoordinator::default();
        coordinator.replace(Some(target(2)));
        coordinator.begin().unwrap();
        coordinator.finish(true);
        assert_eq!(coordinator.begin().unwrap().target, target(2));
    }

    #[test]
    fn completed_or_failed_target_is_revoked() {
        let coordinator = InsertionCoordinator::default();
        coordinator.replace(Some(target(3)));
        coordinator.begin().unwrap();
        coordinator.finish(false);
        assert_eq!(
            coordinator.begin().unwrap_err().code,
            ErrorCode::TextTargetUnavailable
        );
    }

    #[test]
    fn dictation_terminal_fallback_does_not_accept_arbitrary_readonly_documents() {
        assert!(allows_terminal_pattern(
            true,
            "CASCADIA_HOSTING_WINDOW_CLASS"
        ));
        assert!(allows_terminal_pattern(true, "ConsoleWindowClass"));
        assert!(!allows_terminal_pattern(false, "ConsoleWindowClass"));
        assert!(!allows_terminal_pattern(true, "Chrome_WidgetWin_1"));
        assert!(!allows_terminal_pattern(true, ""));
    }

    #[test]
    fn cancelling_or_replacing_target_revokes_an_inflight_insertion() {
        let coordinator = InsertionCoordinator::default();
        coordinator.replace(Some(target(1)));
        let lease = coordinator.begin().unwrap();
        coordinator.clear();
        assert!(lease.is_cancelled());
        coordinator.replace(Some(target(2)));
        let lease = coordinator.begin().unwrap();
        coordinator.replace(Some(target(3)));
        assert!(lease.is_cancelled());
    }

    #[test]
    fn native_keyboard_focus_supports_controls_without_uia_value_pattern() {
        assert!(dictation_focus_matches(42, 42, &[], &[]));
        assert!(dictation_focus_matches(42, 42, &[], &[1, 2]));
        assert!(dictation_focus_matches(42, 42, &[1, 2], &[1, 2]));
        assert!(!dictation_focus_matches(42, 43, &[], &[]));
        assert!(!dictation_focus_matches(42, 42, &[1, 2], &[1, 3]));
        assert!(!dictation_focus_matches(42, 42, &[1, 2], &[]));
        assert!(!dictation_focus_matches(0, 0, &[], &[]));
    }
}
