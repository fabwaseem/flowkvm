//! FlowKVM desktop shell. The engine runs independently of the WebView: closing the window
//! hides it to the tray, and input keeps flowing. The UI only uses the commands below and the
//! `engine-event` event.

use flowkvm_core::config::DisabledEdge;
use flowkvm_core::engine::PlacementUpdate;
use flowkvm_core::host::LayoutMachineView;
use flowkvm_core::status::PairingView;
use flowkvm_core::{
    Config, DiagnosticsSnapshot, Engine, EngineEvent, EngineOptions, StatusSnapshot,
};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tokio::sync::broadcast::error::RecvError;

struct AppState {
    engine: Arc<Engine>,
    tray_status: MenuItem<Wry>,
    tray_sharing: CheckMenuItem<Wry>,
}

type Res<T> = Result<T, String>;

#[tauri::command]
fn get_status(s: State<'_, AppState>) -> StatusSnapshot {
    s.engine.status()
}

#[tauri::command]
fn get_diagnostics(s: State<'_, AppState>) -> DiagnosticsSnapshot {
    s.engine.diagnostics()
}

#[tauri::command]
fn get_config(s: State<'_, AppState>) -> Config {
    s.engine.config()
}

#[tauri::command]
fn save_config(app: AppHandle, s: State<'_, AppState>, config: Config) -> Res<()> {
    let autostart = config.app.start_with_windows;
    s.engine.update_config(config)?;
    let al = app.autolaunch();
    let enabled = al.is_enabled().unwrap_or(false);
    if autostart != enabled {
        if autostart { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    }
    refresh_tray(&s);
    Ok(())
}

#[tauri::command]
fn set_sharing(s: State<'_, AppState>, enabled: bool) -> Res<()> {
    s.engine.set_sharing(enabled)?;
    refresh_tray(&s);
    Ok(())
}

#[tauri::command]
fn start_pairing(s: State<'_, AppState>) -> Res<PairingView> {
    s.engine.start_pairing()
}

#[tauri::command]
fn cancel_pairing(s: State<'_, AppState>) {
    s.engine.cancel_pairing();
}

#[tauri::command]
fn pair_with(s: State<'_, AppState>, code: String, target: Option<String>) -> Res<()> {
    s.engine.pair_with(&code, target.as_deref())
}

#[tauri::command]
fn unpair(s: State<'_, AppState>, machine_id: String) -> Res<()> {
    s.engine.unpair(&machine_id)
}

#[tauri::command]
fn disconnect(s: State<'_, AppState>) {
    s.engine.disconnect();
}

#[tauri::command]
fn reconnect(s: State<'_, AppState>) {
    s.engine.reconnect();
}

#[tauri::command]
fn emergency_release(s: State<'_, AppState>) {
    s.engine.emergency_release();
}

#[derive(serde::Serialize)]
struct LayoutResponse {
    machines: Vec<LayoutMachineView>,
    disabled_edges: Vec<DisabledEdge>,
}

#[tauri::command]
fn get_layout(s: State<'_, AppState>) -> LayoutResponse {
    LayoutResponse {
        machines: s.engine.layout(),
        disabled_edges: s.engine.disabled_edges(),
    }
}

#[tauri::command]
fn save_layout(
    s: State<'_, AppState>,
    placements: Vec<PlacementUpdate>,
    disabled_edges: Vec<DisabledEdge>,
) -> Res<()> {
    s.engine.save_layout(placements, disabled_edges)
}

#[tauri::command]
fn open_config_dir(s: State<'_, AppState>) -> Res<()> {
    let dir = s.engine.status().config_dir;
    std::process::Command::new("explorer")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn refresh_tray(s: &AppState) {
    let st = s.engine.status();
    let text = format!(
        "{} · {}",
        match st.state {
            flowkvm_core::ConnState::Connected => "Connected",
            flowkvm_core::ConnState::Disconnected => "Disconnected",
            flowkvm_core::ConnState::Discovering => "Waiting",
            flowkvm_core::ConnState::Pairing => "Pairing",
            flowkvm_core::ConnState::Connecting => "Connecting",
            flowkvm_core::ConnState::Reconnecting => "Reconnecting",
            flowkvm_core::ConnState::Error => "Error",
        },
        if st.control_is_local {
            "control: this PC".to_string()
        } else {
            format!("control: {}", st.control_owner)
        }
    );
    let _ = s.tray_status.set_text(text);
    let _ = s.tray_sharing.set_checked(st.sharing_enabled);
}

pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch just focuses the running instance: never two engines/hooks.
            show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let engine = Arc::new(
                Engine::start(EngineOptions::windows(None))
                    .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?,
            );

            let open = MenuItem::with_id(app, "open", "Open FlowKVM", true, None::<&str>)?;
            let status = MenuItem::with_id(app, "status", "Starting…", false, None::<&str>)?;
            let sharing = CheckMenuItem::with_id(
                app,
                "sharing",
                "Share mouse && keyboard",
                true,
                engine.config().input.sharing_enabled,
                None::<&str>,
            )?;
            let disconnect =
                MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
            let emergency =
                MenuItem::with_id(app, "emergency", "Emergency release", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Exit FlowKVM", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open,
                    &status,
                    &sep1,
                    &sharing,
                    &disconnect,
                    &emergency,
                    &sep2,
                    &quit,
                ],
            )?;
            TrayIconBuilder::with_id("flowkvm")
                .icon(app.default_window_icon().cloned().ok_or("missing icon")?)
                .tooltip("FlowKVM")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| {
                    let s = app.state::<AppState>();
                    match ev.id.as_ref() {
                        "open" => show_main(app),
                        "sharing" => {
                            let on = !s.engine.config().input.sharing_enabled;
                            let _ = s.engine.set_sharing(on);
                            refresh_tray(&s);
                        }
                        "disconnect" => s.engine.disconnect(),
                        "emergency" => s.engine.emergency_release(),
                        "quit" => {
                            s.engine.stop();
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            // Engine events → UI and tray. A plain thread: works with or without a window.
            let handle = app.handle().clone();
            let mut rx = engine.subscribe();
            std::thread::Builder::new()
                .name("flowkvm-ui-events".into())
                .spawn(move || loop {
                    let ev = match rx.blocking_recv() {
                        Ok(ev) => ev,
                        // Slow consumer: skip ahead, the UI re-reads full status anyway.
                        Err(RecvError::Lagged(_)) => EngineEvent::Status,
                        Err(RecvError::Closed) => break,
                    };
                    let _ = handle.emit("engine-event", &ev);
                    if let Some(s) = handle.try_state::<AppState>() {
                        refresh_tray(&s);
                    }
                })?;

            app.manage(AppState {
                engine,
                tray_status: status,
                tray_sharing: sharing,
            });
            refresh_tray(&app.state::<AppState>());
            if !start_minimized {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let s = window.state::<AppState>();
                if s.engine.config().app.minimize_to_tray {
                    // Hide instead of quitting: the engine must keep running.
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    s.engine.stop();
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_diagnostics,
            get_config,
            save_config,
            set_sharing,
            start_pairing,
            cancel_pairing,
            pair_with,
            unpair,
            disconnect,
            reconnect,
            emergency_release,
            get_layout,
            save_layout,
            open_config_dir,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build FlowKVM")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(s) = app.try_state::<AppState>() {
                    s.engine.stop();
                }
            }
        });
}
