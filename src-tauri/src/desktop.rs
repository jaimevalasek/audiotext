//! Windows desktop chrome: tray, global hotkeys, window lifecycle.
//!
//! Every path here converges on the same coordinator, so the tray and the
//! accelerators can never open a flow the titlebar could not. That redundancy
//! is the point: when an accelerator cannot be registered the tray still
//! reaches the same gesture (AC-AAT-standalone-03).

use crate::state::{AppState, HotkeyRegistration};
use std::str::FromStr;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Asks the window to confirm an Exit that would interrupt real work. The
/// process only terminates when the confirmation calls back into `app_exit`.
pub const EVENT_EXIT_REQUESTED: &str = "app://exit-requested";

/// The two quick flows, as reachable from the tray and the accelerators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Capture,
    Explain,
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
pub fn attach_window_behaviour(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.hide();
            }
        }
    });
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Abrir biblioteca").build(app)?;
    let capture = MenuItemBuilder::with_id("capture", "Capturar ideia").build(app)?;
    let explain = MenuItemBuilder::with_id("explain", "Explicar clipboard").build(app)?;
    let exit = MenuItemBuilder::with_id("exit", "Sair").build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&open, &capture, &explain])
        .separator()
        .items(&[&exit])
        .build()?;

    TrayIconBuilder::with_id("audiotext-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("AIOSON AudioText")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => focus_main_window(app),
            "capture" => dispatch_gesture(app, Gesture::Capture),
            "explain" => dispatch_gesture(app, Gesture::Explain),
            "exit" => request_exit(app),
            _ => {}
        })
        .build(app)?;

    Ok(())
}

/// Runs a gesture against the coordinator in Rust.
///
/// The window is shown first — an overlay the user cannot see is
/// indistinguishable from a silent recording — but the flow itself does not
/// depend on the webview: emitting an event and hoping the UI is mounted and
/// listening is exactly how the tray and the accelerators end up doing nothing.
pub fn dispatch_gesture(app: &AppHandle, gesture: Gesture) {
    // The foreground control must be captured before AudioText claims focus.
    // For Explain there is no insertion target and therefore no native state.
    let insertion_target = match gesture {
        Gesture::Capture => crate::text_insertion::capture_target(),
        Gesture::Explain => None,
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

    let mut registrations = Vec::with_capacity(2);
    for (accelerator, gesture) in [
        (capture_accelerator, Gesture::Capture),
        (explain_accelerator, Gesture::Explain),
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
    let result = app
        .global_shortcut()
        .on_shortcut(shortcut, move |_app, _shortcut, state| {
            // Fire once per press. Reacting to the release too would open the
            // flow twice for a single keystroke.
            if state.state() == ShortcutState::Pressed {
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
