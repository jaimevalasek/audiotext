//! Windows desktop chrome: tray, global hotkeys, window lifecycle.
//!
//! Every path here converges on the same coordinator, so the tray and the
//! accelerators can never open a flow the titlebar could not. That redundancy
//! is the point: when an accelerator cannot be registered the tray still
//! reaches the same gesture (AC-AAT-standalone-03).

use crate::state::{AppState, HotkeyRegistration};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Asks the window to confirm an Exit that would interrupt real work. The
/// process only terminates when the confirmation calls back into `app_exit`.
pub const EVENT_EXIT_REQUESTED: &str = "app://exit-requested";

/// The two quick flows, as reachable from the tray and the accelerators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Capture,
    Explain,
    Dictate,
}

/// Brings the existing window forward. Used by the tray, both accelerators and
/// the single-instance callback, so a second launch never creates a second
/// window (AC-AAT-standalone-04).
pub fn focus_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!(target: "desktop", "main window is not available");
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Closing the window keeps the app resident in the tray. Only the tray's Exit
/// (or a confirmed exit) terminates the process.
///
/// A file dropped on the window is taken here, from the native event, so the
/// path never has to travel back from the webview through a command.
pub fn attach_window_behaviour(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.hide();
            }
        }
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) if !paths.is_empty() => {
            tauri::async_runtime::spawn(crate::begin_file_import(handle.clone(), paths.clone()));
        }
        _ => {}
    });
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Abrir biblioteca").build(app)?;
    let capture = MenuItemBuilder::with_id("capture", "Capturar ideia").build(app)?;
    let explain = MenuItemBuilder::with_id("explain", "Explicar clipboard").build(app)?;
    let dictate = MenuItemBuilder::with_id("dictate", "Ditar no campo · Ctrl+Alt+D").build(app)?;
    let exit = MenuItemBuilder::with_id("exit", "Sair").build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&open, &capture, &dictate, &explain])
        .separator()
        .items(&[&exit])
        .build()?;

    // tauri.conf.json already creates the visible tray icon. Registering a
    // second one with the same ID leaves that original icon without a menu.
    if let Some(tray) = app.tray_by_id("audiotext-tray") {
        tray.set_menu(Some(menu))?;
        tray.set_show_menu_on_left_click(false)?;
        tray.on_menu_event(handle_tray_menu_event);
    } else {
        let mut builder = TrayIconBuilder::with_id("audiotext-tray")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .tooltip("AIOSON AudioText")
            .on_menu_event(handle_tray_menu_event);
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder.build(app)?;
    }

    Ok(())
}

fn handle_tray_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    match event.id().as_ref() {
        "open" => focus_main_window(app),
        "capture" => dispatch_gesture(app, Gesture::Capture),
        "explain" => dispatch_gesture(app, Gesture::Explain),
        "dictate" => dispatch_gesture(app, Gesture::Dictate),
        "exit" => request_exit(app),
        _ => {}
    }
}

/// Runs a gesture against the coordinator in Rust.
///
/// The window is shown first — an overlay the user cannot see is
/// indistinguishable from a silent recording — but the flow itself does not
/// depend on the webview: emitting an event and hoping the UI is mounted and
/// listening is exactly how the tray and the accelerators end up doing nothing.
pub fn dispatch_gesture(app: &AppHandle, gesture: Gesture) {
    if gesture == Gesture::Dictate {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move { toggle_dictation(handle).await });
        return;
    }
    // The foreground control must be captured before AudioText claims focus.
    // For Explain there is no insertion target and therefore no native state.
    let insertion_target = match gesture {
        Gesture::Capture => crate::text_insertion::capture_target(),
        Gesture::Explain => None,
        Gesture::Dictate => unreachable!(),
    };
    focus_main_window(app);

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match gesture {
            Gesture::Capture => {
                if let Err(error) =
                    crate::begin_capture_with_target(handle.clone(), insertion_target).await
                {
                    tracing::warn!(
                        target: "desktop",
                        code = ?error.code,
                        "capture gesture could not be started"
                    );
                    let _ = handle.emit(crate::EVENT_NOTICE, error.message);
                }
            }
            Gesture::Explain => {
                if let Err(error) = crate::begin_explain(handle.clone()).await {
                    tracing::warn!(
                        target: "desktop",
                        code = ?error.code,
                        "explain gesture could not be started"
                    );
                    // The gesture came from outside the window, so the reason
                    // has to be raised rather than returned.
                    let _ = handle.emit(crate::EVENT_NOTICE, error.message);
                }
            }
            Gesture::Dictate => unreachable!(),
        }
    });
}

/// Exit confirms when a recording or a save is still running; otherwise it
/// releases the temporary audio and terminates.
fn request_exit(app: &AppHandle) {
    let state = app.state::<AppState>();
    let busy = state
        .flow
        .try_lock()
        .map(|flow| flow.has_work_in_progress())
        .unwrap_or(true);

    if busy {
        focus_main_window(app);
        if let Err(error) = app.emit(EVENT_EXIT_REQUESTED, ()) {
            tracing::warn!(target: "desktop", error = %error, "exit confirmation could not be delivered");
        }
        return;
    }

    if let Ok(mut flow) = state.flow.try_lock() {
        flow.reset();
    }
    state.storage.purge_temp_audio();
    app.exit(0);
}

/// Registers both accelerators, reporting each outcome instead of failing
/// startup. A conflict degrades that one gesture, never the app.
pub fn register_hotkeys(
    app: &AppHandle,
    capture_accelerator: &str,
    explain_accelerator: &str,
) -> Vec<HotkeyRegistration> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let mut registrations = Vec::with_capacity(3);
    for (accelerator, gesture) in [
        (capture_accelerator, Gesture::Capture),
        (explain_accelerator, Gesture::Explain),
        (DICTATION_HOTKEY, Gesture::Dictate),
    ] {
        registrations.push(register_one(app, accelerator, gesture));
    }
    registrations
}

fn register_one(app: &AppHandle, accelerator: &str, gesture: Gesture) -> HotkeyRegistration {
    let shortcut = match Shortcut::from_str(accelerator) {
        Ok(shortcut) => shortcut,
        Err(error) => {
            tracing::warn!(target: "desktop", error = %error, "accelerator could not be parsed");
            return HotkeyRegistration {
                accelerator: accelerator.to_string(),
                registered: false,
                conflict_reason: Some(
                    "Esta combinação não é reconhecida pelo Windows. Use o tray ou escolha outra."
                        .to_string(),
                ),
            };
        }
    };

    let handle = app.clone();
    let pressed = AtomicBool::new(false);
    let result = app
        .global_shortcut()
        .on_shortcut(shortcut, move |_app, _shortcut, state| {
            // Fire once per press. Reacting to the release too would open the
            // flow twice for a single keystroke.
            if fresh_press(&pressed, state.state() == ShortcutState::Pressed) {
                dispatch_gesture(&handle, gesture);
            }
        });

    match result {
        Ok(()) => HotkeyRegistration {
            accelerator: accelerator.to_string(),
            registered: true,
            conflict_reason: None,
        },
        Err(error) => {
            tracing::warn!(target: "desktop", error = %error, "accelerator refused by the system");
            HotkeyRegistration {
                accelerator: accelerator.to_string(),
                registered: false,
                conflict_reason: Some(
                    "Outro aplicativo já usa esta combinação. O tray continua abrindo o mesmo fluxo."
                        .to_string(),
                ),
            }
        }
    }
}

pub const DICTATION_HOTKEY: &str = "Ctrl+Alt+D";
const DICTATION_WINDOW: &str = "dictation";

pub fn capture_access_error(error: crate::error::AppError) -> crate::error::AppError {
    if error.code == crate::error::ErrorCode::MicrophonePermissionDenied {
        return crate::error::AppError::with_message(error.code,
            "O acesso ao microfone foi negado. Verifique Configurações do Windows > Privacidade e segurança > Microfone e as regras do seu antivírus. No Kaspersky, permita o microfone para aioson-audiotext.exe em Prevenção de Intrusões > Gerenciar aplicativos e tente novamente.");
    }
    error
}

#[derive(Default)]
pub struct DictationState {
    pub active: AtomicBool,
    ready: AtomicBool,
    switching: AtomicBool,
    pub stopping: AtomicBool,
    error: std::sync::Mutex<Option<String>>,
}

fn fresh_press(pressed: &AtomicBool, down: bool) -> bool {
    if down {
        !pressed.swap(true, Ordering::AcqRel)
    } else {
        pressed.store(false, Ordering::Release);
        false
    }
}

pub fn is_dictating(app: &AppHandle) -> bool {
    app.state::<DictationState>().active.load(Ordering::Acquire)
}

pub fn build_dictation_window(app: &AppHandle) -> tauri::Result<()> {
    app.manage(DictationState::default());
    let window = tauri::WebviewWindowBuilder::new(
        app,
        DICTATION_WINDOW,
        tauri::WebviewUrl::App("index.html?dictation".into()),
    )
    .title("AudioText · Ditado")
    .inner_size(380.0, 164.0)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()?;
    window.on_window_event(|event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn dictation_ready(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> crate::error::AppResult<crate::quick_flow::QuickFlowSnapshot> {
    if window.label() != DICTATION_WINDOW {
        return Err(crate::error::AppError::new(
            crate::error::ErrorCode::InvalidInput,
        ));
    }
    app.state::<DictationState>()
        .ready
        .store(true, Ordering::Release);
    Ok(dictation_snapshot(
        &app,
        &app.state::<AppState>().flow.lock().await.snapshot(),
    ))
}

pub async fn prepare_dictation(app: &AppHandle) -> crate::error::AppResult<()> {
    use crate::error::{AppError, ErrorCode};
    let window = app
        .get_webview_window(DICTATION_WINDOW)
        .ok_or_else(|| AppError::new(ErrorCode::Internal))?;
    let _ = window.set_size(tauri::LogicalSize::new(380.0, 164.0));
    *app.state::<DictationState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    let show_error = |_| {
        AppError::with_message(
            ErrorCode::Internal,
            "Não foi possível abrir o indicador de ditado.",
        )
    };
    if let Ok(cursor) = app.cursor_position() {
        if let Ok(Some(monitor)) = app.monitor_from_point(cursor.x, cursor.y) {
            let size = monitor.size();
            let origin = monitor.position();
            let scale = monitor.scale_factor();
            window
                .set_position(tauri::PhysicalPosition::new(
                    origin.x + ((size.width as f64 - 380.0 * scale) / 2.0) as i32,
                    origin.y + ((size.height as f64 - 164.0 * scale) / 2.0) as i32,
                ))
                .map_err(show_error)?;
        }
    }
    window.show().map_err(show_error)?;
    // Do not open the microphone unless the visible indicator has listeners.
    for _ in 0..100 {
        if app.state::<DictationState>().ready.load(Ordering::Acquire) {
            let snapshot = app.state::<AppState>().flow.lock().await.snapshot();
            let _ = app.emit_to(DICTATION_WINDOW, "dictation://state", &snapshot);
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Err(AppError::with_message(
        ErrorCode::Internal,
        "O indicador de ditado não respondeu. Tente novamente.",
    ))
}

fn hide_dictation(app: &AppHandle) {
    *app.state::<DictationState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    app.state::<DictationState>()
        .active
        .store(false, Ordering::Release);
    app.state::<DictationState>()
        .stopping
        .store(false, Ordering::Release);
    if let Some(window) = app.get_webview_window(DICTATION_WINDOW) {
        let _ = window.hide();
    }
}

/// Keep the library's modal closed while the independent indicator owns capture.
pub fn broadcast_dictation(
    app: &AppHandle,
    snapshot: &crate::quick_flow::QuickFlowSnapshot,
) -> bool {
    if !is_dictating(app) {
        return false;
    }
    if snapshot.capture.stage == crate::quick_flow::CaptureStage::Failed {
        if let Some(window) = app.get_webview_window(DICTATION_WINDOW) {
            let _ = window.set_size(tauri::LogicalSize::new(380.0, 260.0));
        }
    }
    let _ = app.emit_to(
        DICTATION_WINDOW,
        "dictation://state",
        dictation_snapshot(app, snapshot),
    );
    if snapshot.active.is_none() {
        hide_dictation(app);
        return false;
    }
    true
}

fn dictation_snapshot(
    app: &AppHandle,
    snapshot: &crate::quick_flow::QuickFlowSnapshot,
) -> crate::quick_flow::QuickFlowSnapshot {
    let mut projection = snapshot.clone();
    if let Some(message) = app
        .state::<DictationState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        if !is_dictating(app) {
            projection.capture.result = None;
        }
        projection.capture.stage = crate::quick_flow::CaptureStage::Failed;
        projection.capture.failure = Some(crate::quick_flow::CaptureFailure {
            code: crate::error::ErrorCode::TextInsertionFailed,
            message,
            retryable: false,
        });
    }
    projection
}

async fn show_dictation_error(app: &AppHandle, message: String) {
    *app.state::<DictationState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(message);
    let snapshot = app.state::<AppState>().flow.lock().await.snapshot();
    let _ = app.emit_to(
        DICTATION_WINDOW,
        "dictation://state",
        dictation_snapshot(app, &snapshot),
    );
    if let Some(window) = app.get_webview_window(DICTATION_WINDOW) {
        let _ = window.set_size(tauri::LogicalSize::new(380.0, 260.0));
        let _ = window.show();
    }
}

async fn toggle_dictation(app: AppHandle) {
    use crate::quick_flow::CaptureStage;
    let dictation = app.state::<DictationState>();
    if dictation.switching.swap(true, Ordering::AcqRel) {
        return;
    }
    let result = if is_dictating(&app) {
        let stage = app.state::<AppState>().flow.lock().await.stage();
        if stage == CaptureStage::Recording {
            crate::finish_capture(app.clone()).await.map(|_| ())
        } else if matches!(stage, CaptureStage::Failed | CaptureStage::Result) {
            dictation_cancel(app.clone()).await
        } else {
            Ok(())
        }
    } else {
        // UI Automation can block; it must not run on the global shortcut thread.
        let target =
            tauri::async_runtime::spawn_blocking(crate::text_insertion::capture_dictation_target)
                .await
                .unwrap_or(None);
        crate::begin_capture_in_mode(app.clone(), target, true)
            .await
            .map(|_| ())
    };
    if let Err(error) = result {
        show_dictation_error(&app, error.message).await;
    }
    dictation.switching.store(false, Ordering::Release);
}

#[tauri::command]
pub async fn dictation_cancel(app: AppHandle) -> crate::error::AppResult<()> {
    if !is_dictating(&app) {
        hide_dictation(&app);
        return Ok(());
    }
    let state = app.state::<AppState>();
    let mut flow = state.flow.lock().await;
    // Transcription/insertion cannot be cancelled by a delayed click from recording.
    let stage = flow.stage();
    let failed_insertion = app
        .state::<DictationState>()
        .error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some();
    let cancellable = match stage {
        crate::quick_flow::CaptureStage::Failed => true,
        crate::quick_flow::CaptureStage::Result => failed_insertion,
        crate::quick_flow::CaptureStage::Recording => !app
            .state::<DictationState>()
            .stopping
            .load(Ordering::Acquire),
        _ => false,
    };
    if !cancellable {
        return Ok(());
    }
    state.insertion.clear();
    flow.reset();
    let snapshot = flow.snapshot();
    drop(flow);
    crate::broadcast(&app, &snapshot);
    Ok(())
}

pub async fn complete_dictation(app: &AppHandle, snapshot: &crate::quick_flow::QuickFlowSnapshot) {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    if !is_dictating(app) {
        return;
    }
    let Some(result) = &snapshot.capture.result else {
        return;
    };
    let outcome = if snapshot.capture.can_insert {
        crate::capture_insert(
            app.clone(),
            app.state::<AppState>(),
            result.final_text.clone(),
        )
        .await
    } else {
        match app.clipboard().write_text(result.final_text.clone()) {
            Ok(()) => Err(crate::error::AppError::with_message(
                crate::error::ErrorCode::TextTargetUnavailable,
                "O campo não permite inserção automática. Texto copiado; use Ctrl+V no destino.",
            )),
            Err(_) => Err(crate::error::AppError::new(
                crate::error::ErrorCode::ClipboardFailed,
            )),
        }
    };
    if let Err(error) = outcome {
        show_dictation_error(app, error.message).await;
    }
}

#[cfg(test)]
mod dictation_tests {
    use super::*;

    #[test]
    fn held_shortcut_only_fires_once_until_released() {
        let pressed = AtomicBool::new(false);
        assert!(fresh_press(&pressed, true));
        assert!(!fresh_press(&pressed, true));
        assert!(!fresh_press(&pressed, false));
        assert!(fresh_press(&pressed, true));
    }

    #[test]
    fn denied_microphone_names_system_and_antivirus_permissions_without_claiming_a_cause() {
        use crate::error::{AppError, ErrorCode};
        let denied = capture_access_error(AppError::new(ErrorCode::MicrophonePermissionDenied));
        assert_eq!(denied.code, ErrorCode::MicrophonePermissionDenied);
        assert!(denied.message.contains("Kaspersky"));
        assert!(denied.message.contains("Windows"));
        let missing = capture_access_error(AppError::new(ErrorCode::MicrophoneUnavailable));
        assert!(!missing.message.contains("Kaspersky"));
    }
}
