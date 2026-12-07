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
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tokio::sync::broadcast::error::RecvError;

mod cli;
mod dim;
mod dropzone;
mod halo;
mod hint;
mod phone;
mod popup;
mod send_to;
mod share;
mod spotlight;
mod tray_icon;
mod updates;

pub(crate) struct AppState {
    pub(crate) engine: Arc<Engine>,
    tray_status: MenuItem<Wry>,
    tray_sharing: CheckMenuItem<Wry>,
    tray_stay: CheckMenuItem<Wry>,
    tray_broadcast: CheckMenuItem<Wry>,
    tray_switch: Submenu<Wry>,
    tray_update: MenuItem<Wry>,
    /// What the tray shows now (owner name, switch targets), to skip needless updates.
    tray_shown: std::sync::Mutex<(String, Vec<(String, String)>)>,
    tray_icons: tray_icon::Icons,
    mica: bool,
}

/// Tray item mirrors the update state: check, progress, or "Restart to update".
pub(crate) fn refresh_update_tray(app: &AppHandle, s: &updates::UpdateState) {
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    use updates::Phase::*;
    let (text, enabled) = match s.phase {
        Checking => ("Checking for updates…".to_string(), false),
        Downloading => (
            match s.total {
                Some(t) if t > 0 => format!("Downloading update… {}%", s.downloaded * 100 / t),
                _ => "Downloading update…".to_string(),
            },
            false,
        ),
        Ready => (
            format!(
                "Restart to update to {}",
                s.version.as_deref().unwrap_or("the new version")
            ),
            true,
        ),
        Installing => ("Installing update…".to_string(), false),
        Managed => (
            format!(
                "Update {} with {}",
                s.version.as_deref().unwrap_or(""),
                s.managed_by.as_deref().unwrap_or("your package manager")
            ),
            false,
        ),
        _ => ("Check for updates".to_string(), true),
    };
    let _ = st.tray_update.set_text(text);
    let _ = st.tray_update.set_enabled(enabled);
}

#[tauri::command]
fn get_update_state(u: State<'_, updates::Updates>) -> updates::UpdateState {
    u.state()
}

/// User asked: check now (and download if there is something new).
#[tauri::command]
async fn check_update(app: AppHandle) -> updates::UpdateState {
    updates::check_and_download(&app).await
}

#[tauri::command]
fn install_update(app: AppHandle) -> Res<()> {
    updates::install(&app)
}

/// "Add a PC": serve the installer on the local network while the dialog is open.
#[tauri::command]
async fn share_start(app: AppHandle) -> Res<share::ShareState> {
    share::start(&app).await
}

#[tauri::command]
fn share_stop(app: AppHandle) {
    share::stop(&app);
}

#[tauri::command]
fn get_share_state(s: State<'_, share::Share>) -> share::ShareState {
    s.state()
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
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
    let send_to = config.app.send_to_menu;
    let send_to_changed = s.engine.config().app.send_to_menu != send_to;
    let phone_changed = {
        let old = s.engine.config().app;
        old.phone_remote != config.app.phone_remote || old.phone_port != config.app.phone_port
    };
    s.engine.update_config(config)?;
    if send_to_changed {
        send_to::sync(send_to);
    }
    if phone_changed {
        phone::sync(&app);
    }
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
fn connect_device(s: State<'_, AppState>, machine_id: String, share_from_here: bool) -> Res<()> {
    s.engine.connect_device(&machine_id, share_from_here)
}

#[tauri::command]
fn cancel_connect(s: State<'_, AppState>) {
    s.engine.cancel_connect();
}

#[tauri::command]
fn accept_invite(s: State<'_, AppState>, machine_id: String) -> Res<()> {
    s.engine.accept_invite(&machine_id)
}

#[tauri::command]
fn decline_invite(s: State<'_, AppState>, machine_id: String) {
    s.engine.decline_invite(&machine_id);
}

#[derive(serde::Serialize)]
struct UiInfo {
    /// The window has the Mica backdrop (Windows 11); otherwise the UI paints its own.
    mica: bool,
    /// "windows", "macos" or "linux".
    os: flowkvm_protocol::Os,
}

#[tauri::command]
fn ui_info(s: State<'_, AppState>) -> UiInfo {
    UiInfo {
        mica: s.mica,
        os: flowkvm_protocol::Os::current(),
    }
}

/// OS permissions FlowKVM needs on this PC (macOS privacy settings, Linux uinput).
#[tauri::command]
fn get_permissions() -> Vec<flowkvm_core::permissions::PermissionItem> {
    flowkvm_core::permissions::status()
}

#[tauri::command]
fn request_permissions() {
    flowkvm_core::permissions::request();
}

/// Clear this app's stale privacy entries (macOS) and ask again.
#[tauri::command]
fn reset_permissions() {
    flowkvm_core::permissions::reset();
}

#[tauri::command]
fn open_permission_settings(id: String) -> bool {
    flowkvm_core::permissions::open_settings(&id)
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
async fn gamepad_info(s: State<'_, AppState>) -> Res<(bool, usize)> {
    let engine = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine.gamepad_info())
        .await
        .map_err(|e| e.to_string())
}

/// Install what playing controllers from other PCs needs (may ask for permission).
#[tauri::command]
async fn setup_gamepads(s: State<'_, AppState>) -> Res<()> {
    let engine = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine.setup_gamepads())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn qr_svg(text: String) -> Res<String> {
    if !text.starts_with("http://") || text.len() > 200 {
        return Err("Not an address.".into());
    }
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(180, 180)
        .quiet_zone(true)
        .build())
}

/// Phone remote: the addresses to open, and the phones allowed to connect.
#[tauri::command]
fn phone_info(s: State<'_, AppState>) -> (Vec<String>, Vec<phone::Phone>) {
    let st = s.engine.status();
    let dir = std::path::PathBuf::from(&st.config_dir);
    let port = s.engine.config().app.phone_port;
    let urls = st
        .interfaces
        .iter()
        .map(|i| format!("http://{}:{port}", i.ip))
        .collect();
    (urls, phone::phones(&dir))
}

/// Phones under Devices: every allowed phone, and whether it is connected.
#[tauri::command]
fn phone_devices(s: State<'_, AppState>) -> Vec<phone::PhoneView> {
    phone::phone_views(std::path::Path::new(&s.engine.status().config_dir))
}

/// Send files to a connected phone: pick them, then the phone downloads them.
#[tauri::command]
async fn send_files_to_phone(id: String) -> Res<usize> {
    let picked = tauri::async_runtime::spawn_blocking(pick_files_blocking)
        .await
        .map_err(|e| e.to_string())?;
    if picked.is_empty() {
        return Ok(0);
    }
    match phone::send_files(&id, &picked) {
        0 => Err("The phone isn't connected. Open FlowKVM Remote on it.".into()),
        n => Ok(n),
    }
}

fn pick_files_blocking() -> Vec<std::path::PathBuf> {
    let out = if cfg!(windows) {
        let ps = "Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.OpenFileDialog;$d.Multiselect=$true;$d.Title='Send files to the phone';if($d.ShowDialog() -eq 'OK'){$d.FileNames -join \"`n\"}";
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-STA", "-Command", ps]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c.output().ok()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("osascript")
            .args([
                "-e",
                "set fs to choose file with prompt \"Send files to the phone\" with multiple selections allowed",
                "-e",
                "set out to \"\"",
                "-e",
                "repeat with f in fs",
                "-e",
                "set out to out & POSIX path of f & linefeed",
                "-e",
                "end repeat",
                "-e",
                "out",
            ])
            .output()
            .ok()
    } else {
        std::process::Command::new("zenity")
            .args(["--file-selection", "--multiple", "--separator=\n"])
            .output()
            .ok()
    };
    out.filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(std::path::PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Accept or decline a phone that asks to connect.
#[tauri::command]
fn phone_decide(id: String, accept: bool) {
    phone::decide(&id, accept);
}

/// Stop allowing a phone.
#[tauri::command]
fn phone_forget(s: State<'_, AppState>, id: String) {
    phone::forget(std::path::Path::new(&s.engine.status().config_dir), &id);
}

#[tauri::command]
fn save_profile(s: State<'_, AppState>, name: String) -> Res<()> {
    s.engine.save_profile(&name)
}

#[tauri::command]
fn delete_profile(s: State<'_, AppState>, name: String) -> Res<()> {
    s.engine.delete_profile(&name)
}

#[tauri::command]
fn apply_profile(s: State<'_, AppState>, name: String) -> Res<()> {
    s.engine.apply_profile(&name)
}

#[tauri::command]
async fn current_network(app: AppHandle) -> String {
    let e = app.state::<AppState>().engine.clone();
    tauri::async_runtime::spawn_blocking(move || e.network())
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn set_stay(s: State<'_, AppState>, on: bool) {
    s.engine.set_stay(on);
    refresh_tray(&s);
}

#[tauri::command]
fn set_broadcast(s: State<'_, AppState>, on: bool) -> Res<()> {
    s.engine.set_broadcast(on)?;
    refresh_tray(&s);
    Ok(())
}

#[tauri::command]
fn switch_to(s: State<'_, AppState>, machine_id: String) -> Res<()> {
    s.engine.switch_to(&machine_id)
}

/// Open a download page in the browser (only the few pages the app links to).
#[tauri::command]
fn open_url(url: String) -> Res<()> {
    const ALLOWED: [&str; 2] = ["https://vb-audio.com/", "https://obsproject.com/"];
    if !ALLOWED.iter().any(|a| url.starts_with(a)) {
        return Err("not a page FlowKVM opens".into());
    }
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .arg(&url)
            .creation_flags(0x0800_0000)
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct ClipView {
    text: String,
    from: String,
    secs_ago: u64,
}

/// Text copied lately on any PC, newest first.
#[tauri::command]
fn clipboard_history(s: State<'_, AppState>) -> Vec<ClipView> {
    s.engine
        .clipboard_history()
        .into_iter()
        .map(|(text, from, secs_ago)| ClipView {
            text,
            from,
            secs_ago,
        })
        .collect()
}

#[tauri::command]
fn copy_from_history(s: State<'_, AppState>, index: usize) -> bool {
    s.engine.copy_from_history(index)
}

#[tauri::command]
fn clear_clipboard_history(s: State<'_, AppState>) {
    s.engine.clear_clipboard_history();
}

/// "UAC prompts and the sign-in screen": (set up, running) on this PC.
#[tauri::command]
fn secure_desktop_status() -> (bool, bool) {
    #[cfg(windows)]
    return flowkvm_core::platform::backend::secure::service_state();
    #[cfg(not(windows))]
    (false, false)
}

/// Full-screen detection under Wayland: (needed here, helper installed, heard from it).
#[tauri::command]
fn fullscreen_helper_state() -> (bool, bool, bool) {
    #[cfg(target_os = "linux")]
    return flowkvm_core::platform::backend::shell::helper_state();
    #[cfg(not(target_os = "linux"))]
    (false, false, false)
}

/// Install the GNOME extension or KWin script that reports full-screen windows under Wayland.
#[tauri::command]
async fn setup_fullscreen_helper() -> Res<String> {
    #[cfg(target_os = "linux")]
    return tauri::async_runtime::spawn_blocking(
        flowkvm_core::platform::backend::shell::install_helper,
    )
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "linux"))]
    Err("Only needed on Linux under Wayland".to_string())
}

/// Set up or remove the secure desktop helper (one administrator prompt).
#[tauri::command]
async fn set_secure_desktop(on: bool) -> Res<(bool, bool)> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let arg = if on {
            "--install-secure-service"
        } else {
            "--uninstall-secure-service"
        };
        let ps = format!(
            "try {{ $p = Start-Process -FilePath '{}' -ArgumentList '{arg}' -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode }} catch {{ exit 1223 }}",
            exe.display().to_string().replace('\'', "''")
        );
        let status = tauri::async_runtime::spawn_blocking(move || {
            std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                .creation_flags(0x0800_0000)
                .status()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        if status.code() == Some(1223) {
            return Err("The administrator prompt was cancelled.".into());
        }
        if !status.success() {
            return Err(if on {
                "Couldn't set it up. See the log for details.".into()
            } else {
                "Couldn't remove it.".into()
            });
        }
        Ok(flowkvm_core::platform::backend::secure::service_state())
    }
    #[cfg(not(windows))]
    {
        let _ = on;
        Err("Only on Windows.".into())
    }
}

/// Sleep, restart or shut down every connected PC, then this one.
#[tauri::command]
fn power_all(s: State<'_, AppState>, action: String) -> Res<()> {
    use flowkvm_protocol::PowerAction;
    let a = match action.as_str() {
        "sleep" => PowerAction::Sleep,
        "restart" => PowerAction::Restart,
        "shut_down" => PowerAction::ShutDown,
        _ => return Err(format!("unknown power action {action}")),
    };
    s.engine.power_all(a);
    Ok(())
}

#[tauri::command]
fn wake_pc(s: State<'_, AppState>, machine_id: String) -> Res<()> {
    s.engine.wake_pc(&machine_id)
}

#[tauri::command]
fn emergency_release(s: State<'_, AppState>) {
    s.engine.emergency_release();
}

/// Recent picture/file transfers, for the progress panel.
#[tauri::command]
fn get_transfers(s: State<'_, AppState>) -> Vec<flowkvm_core::transfer::TransferView> {
    s.engine.transfer_views()
}

/// Stop a transfer.
#[tauri::command]
fn cancel_transfer(s: State<'_, AppState>, key: String) {
    s.engine.cancel_transfer(&key);
}

/// Swap host and client with the connected PC.
#[tauri::command]
fn reverse_connection(s: State<'_, AppState>) -> Res<()> {
    s.engine.reverse_connection()
}

#[derive(serde::Serialize)]
struct LayoutResponse {
    machines: Vec<LayoutMachineView>,
    disabled_edges: Vec<DisabledEdge>,
    cross_gaps: bool,
}

#[tauri::command]
fn get_layout(s: State<'_, AppState>) -> LayoutResponse {
    LayoutResponse {
        machines: s.engine.layout(),
        disabled_edges: s.engine.disabled_edges(),
        cross_gaps: s.engine.cross_gaps(),
    }
}

#[tauri::command]
fn save_layout(
    s: State<'_, AppState>,
    placements: Vec<PlacementUpdate>,
    disabled_edges: Vec<DisabledEdge>,
    cross_gaps: Option<bool>,
) -> Res<()> {
    s.engine.save_layout(placements, disabled_edges, cross_gaps)
}

/// Open the folder holding files received from other PCs.
/// Show a folder, or a file selected in its folder, in the system file manager.
fn reveal(path: &std::path::Path, select: bool) -> Res<()> {
    let mut c;
    if cfg!(windows) {
        c = std::process::Command::new("explorer");
        if select {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(path);
        }
    } else if cfg!(target_os = "macos") {
        c = std::process::Command::new("open");
        if select {
            c.arg("-R");
        }
        c.arg(path);
    } else {
        c = std::process::Command::new("xdg-open");
        c.arg(if select {
            path.parent().unwrap_or(path)
        } else {
            path
        });
    }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Show a received file selected in its folder (where it was really saved).
#[tauri::command]
fn show_received(s: State<'_, AppState>, path: String) -> Res<()> {
    let p = std::path::PathBuf::from(&path);
    // Only files FlowKVM received: in the inbox, Downloads, or the chosen folder.
    let c = s.engine.config();
    let mut roots = vec![std::path::PathBuf::from(s.engine.status().received_dir)];
    if let Some(d) = flowkvm_core::transfer::downloads_dir() {
        roots.push(d);
    }
    if !c.clipboard.save_to.trim().is_empty() {
        roots.push(c.clipboard.save_to.trim().into());
    }
    if !roots.iter().any(|r| p.starts_with(r)) {
        return Err("Not a received file.".into());
    }
    if p.exists() {
        reveal(&p, true)
    } else {
        reveal(p.parent().unwrap_or(&p), false)
    }
}

#[tauri::command]
fn open_received_dir(s: State<'_, AppState>) -> Res<()> {
    let c = s.engine.config();
    let dir = if c.clipboard.save_to.trim().is_empty() {
        s.engine.status().received_dir
    } else {
        c.clipboard.save_to
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    reveal(std::path::Path::new(&dir), false)
}

#[tauri::command]
fn open_config_dir(s: State<'_, AppState>) -> Res<()> {
    reveal(std::path::Path::new(&s.engine.status().config_dir), false)
}

/// Make a diagnostics zip in Downloads (or the data folder) and show it.
#[tauri::command]
async fn diagnostics_bundle(app: AppHandle) -> Res<String> {
    let engine = app.state::<AppState>().engine.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = flowkvm_core::transfer::downloads_dir()
            .unwrap_or_else(|| std::path::PathBuf::from(engine.status().config_dir));
        let p = engine.diagnostics_bundle(&dir)?;
        let _ = reveal(&p, true);
        Ok(p.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ask for a folder (where received files are saved).
#[tauri::command]
async fn pick_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(pick_folder_blocking)
        .await
        .ok()
        .flatten()
}

fn pick_folder_blocking() -> Option<String> {
    let out = if cfg!(windows) {
        let ps = "Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.FolderBrowserDialog;$d.Description='Where to save files received from other PCs';if($d.ShowDialog() -eq 'OK'){$d.SelectedPath}";
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-STA", "-Command", ps]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c.output().ok()?
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose folder with prompt \"Where to save files received from other PCs\")"])
            .output()
            .ok()?
    } else {
        std::process::Command::new("zenity")
            .args(["--file-selection", "--directory"])
            .output()
            .ok()?
    };
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

/// Mica backdrop on Windows 11 (build 22000+). Older Windows keeps an opaque window and the
/// UI paints its own background.
fn apply_backdrop(app: &AppHandle) -> bool {
    let Some(w) = app.get_webview_window("main") else {
        return false;
    };
    let build = flowkvm_core::engine::windows_build();
    if build >= 22000 {
        use tauri::window::{Effect, EffectsBuilder};
        w.set_effects(EffectsBuilder::new().effect(Effect::Mica).build())
            .is_ok()
    } else {
        false
    }
}

/// The engine could not start: show why, then quit.
fn startup_failed(app: &AppHandle, error: &str) {
    let message = format!(
        "{error}\n\nData folder: {}",
        flowkvm_core::config::default_home().display()
    );
    eprintln!("FlowKVM could not start: {message}");
    let app = app.clone();
    // The system's own alert, shown from a helper process so the event loop keeps running;
    // the message travels as an argument or environment variable, never inside a script.
    std::thread::spawn(move || {
        native_alert("FlowKVM could not start", &message);
        app.exit(1);
    });
}

fn native_alert(title: &str, message: &str) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let _ = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display alert (item 1 of argv) message (item 2 of argv) as critical",
            "-e",
            "end run",
            title,
            message,
        ])
        .status();
    #[cfg(target_os = "linux")]
    {
        let zenity = Command::new("zenity")
            .args([
                "--error",
                "--no-markup",
                "--title",
                title,
                "--text",
                message,
            ])
            .status();
        if zenity.is_err() {
            let _ = Command::new("kdialog")
                .args(["--title", title, "--error", message])
                .status();
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName PresentationFramework; \
                 [System.Windows.MessageBox]::Show($env:FLOWKVM_MSG, $env:FLOWKVM_TITLE, 'OK', 'Error') | Out-Null",
            ])
            .env("FLOWKVM_MSG", message)
            .env("FLOWKVM_TITLE", title)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if let Some(u) = app.try_state::<updates::Updates>() {
        u.on_window_shown();
    }
}

pub(crate) fn refresh_tray(s: &AppState) {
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
    let _ = s.tray_stay.set_checked(st.stay);
    let _ = s.tray_broadcast.set_checked(st.broadcast);

    // Icon and tooltip show which PC has the pointer; "Switch to" lists the PCs.
    let owner = if st.control_is_local {
        String::new()
    } else {
        st.control_owner.clone()
    };
    let names: std::collections::HashMap<&str, &str> = st
        .sessions
        .iter()
        .map(|x| (x.machine_id.as_str(), x.name.as_str()))
        .collect();
    let targets: Vec<(String, String)> = st
        .switch_order
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let name = if id.is_empty() {
                "This PC".to_string()
            } else {
                names.get(id.as_str()).unwrap_or(&"PC").to_string()
            };
            (id.clone(), format!("{}  {name}", n + 1))
        })
        .collect();
    let Ok(mut shown) = s.tray_shown.lock() else {
        return;
    };
    let key = format!("{owner}|{}", st.stay);
    if shown.0 != key {
        tray_icon::show_owner(s, &owner, st.stay);
    }
    if shown.1 != targets {
        if let Ok(items) = s.tray_switch.items() {
            for it in items {
                let _ = s.tray_switch.remove(&it);
            }
        }
        let app = s.tray_switch.app_handle();
        for (id, label) in &targets {
            if let Ok(item) =
                MenuItem::with_id(app, format!("switch:{id}"), label, true, None::<&str>)
            {
                let _ = s.tray_switch.append(&item);
            }
        }
        let _ = s.tray_switch.set_enabled(targets.len() > 1);
    }
    *shown = (key, targets);
}

pub fn run() {
    // The secure desktop helper (UAC prompts and the sign-in screen): service modes of this
    // same program, run by Windows, and its install / remove (run as administrator).
    #[cfg(windows)]
    {
        use flowkvm_core::platform::backend::secure;
        let arg = std::env::args().nth(1).unwrap_or_default();
        let done = |r: Result<(), String>| -> ! {
            if let Err(e) = &r {
                eprintln!("{e}");
            }
            std::process::exit(if r.is_ok() { 0 } else { 1 })
        };
        match arg.as_str() {
            "--secure-service" => done(secure::run_service()),
            "--secure-helper" => done(secure::run_helper()),
            "--install-secure-service" => done(
                std::env::current_exe()
                    .map_err(|e| e.to_string())
                    .and_then(|exe| secure::install(&exe)),
            ),
            "--uninstall-secure-service" => done(secure::uninstall()),
            _ => {}
        }
    }
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A second launch focuses the running instance (never two engines/hooks), or runs
            // a command line action in it (FlowKVM --switch 2, --stay toggle, --send file...).
            if !cli::run(app, &args) {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let engine = match Engine::start(EngineOptions::native(None)) {
                Ok(e) => Arc::new(e),
                Err(e) => {
                    // Tell the user and quit cleanly. Returning the error would make Tauri
                    // abort with a crash report and no explanation.
                    startup_failed(app.handle(), &e);
                    return Ok(());
                }
            };

            let mica = apply_backdrop(app.handle());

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
            let stay =
                CheckMenuItem::with_id(app, "stay", "Stay on this PC", true, false, None::<&str>)?;
            let broadcast = CheckMenuItem::with_id(
                app,
                "broadcast",
                "Type on all PCs",
                true,
                false,
                None::<&str>,
            )?;
            let switch = Submenu::with_id(app, "switch", "Switch to", false)?;
            let disconnect =
                MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
            let emergency =
                MenuItem::with_id(app, "emergency", "Emergency release", true, None::<&str>)?;
            let power = Submenu::with_items(
                app,
                "All PCs",
                true,
                &[
                    &MenuItem::with_id(app, "power:sleep", "Sleep…", true, None::<&str>)?,
                    &MenuItem::with_id(app, "power:restart", "Restart…", true, None::<&str>)?,
                    &MenuItem::with_id(app, "power:shut_down", "Shut down…", true, None::<&str>)?,
                ],
            )?;
            let update_item =
                MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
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
                    &stay,
                    &broadcast,
                    &switch,
                    &disconnect,
                    &emergency,
                    &power,
                    &sep2,
                    &update_item,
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
                        "stay" => {
                            let on = !s.engine.status().stay;
                            s.engine.set_stay(on);
                            refresh_tray(&s);
                        }
                        "broadcast" => {
                            let on = !s.engine.status().broadcast;
                            let _ = s.engine.set_broadcast(on);
                            refresh_tray(&s);
                        }
                        id if id.starts_with("switch:") => {
                            let _ = s.engine.switch_to(&id["switch:".len()..]);
                        }
                        // Asked in the window first: "Sleep all PCs?".
                        id if id.starts_with("power:") => {
                            show_main(app);
                            let _ = app.emit("power-confirm", &id["power:".len()..]);
                        }
                        "disconnect" => s.engine.disconnect(),
                        "emergency" => s.engine.emergency_release(),
                        "update" => {
                            let app = app.clone();
                            let ready = app.state::<updates::Updates>().state().phase
                                == updates::Phase::Ready;
                            if ready {
                                if let Err(e) = updates::install(&app) {
                                    let _ = app.emit(
                                        "engine-event",
                                        EngineEvent::Error {
                                            message: format!("Update failed: {e}"),
                                        },
                                    );
                                }
                            } else {
                                show_main(&app);
                                tauri::async_runtime::spawn(async move {
                                    updates::check_and_download(&app).await;
                                });
                            }
                        }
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
                    if let Some(s) = handle.try_state::<AppState>() {
                        let dim =
                            s.engine.config().input.dim_other_screens && !s.engine.pointer_here();
                        // Development aid: FLOWKVM_DIM_TEST=1 dims as if the pointer were away.
                        #[cfg(debug_assertions)]
                        let dim = dim || std::env::var_os("FLOWKVM_DIM_TEST").is_some();
                        dim::set(&handle, dim);
                    }
                    if let EngineEvent::PointerArrived { x, y } = ev {
                        let on = handle
                            .try_state::<AppState>()
                            .is_some_and(|s| s.engine.config().input.highlight_pointer);
                        if on {
                            halo::flash(&handle, x, y);
                        }
                        continue;
                    }
                    if let EngineEvent::EdgeHint { name, side, x, y } = &ev {
                        hint::show(&handle, name.as_deref(), side, *x, *y);
                        continue;
                    }
                    if let EngineEvent::FindPointer { .. } = ev {
                        spotlight::show(&handle);
                        continue;
                    }
                    if let EngineEvent::PeerNotification {
                        from,
                        app,
                        title,
                        body,
                    } = &ev
                    {
                        // Shown on the PC you're using: the one with the pointer.
                        let here = handle
                            .try_state::<AppState>()
                            .is_some_and(|s| s.engine.pointer_here());
                        if here {
                            use tauri_plugin_notification::NotificationExt;
                            let source = if app.is_empty() {
                                from.clone()
                            } else {
                                format!("{app} on {from}")
                            };
                            let title = if title.is_empty() { app } else { title };
                            let body = if body.is_empty() {
                                source
                            } else {
                                format!(
                                    "{body}
{source}"
                                )
                            };
                            let _ = handle
                                .notification()
                                .builder()
                                .title(title)
                                .body(body)
                                .show();
                        }
                        continue;
                    }
                    if let EngineEvent::DragAtEdge {
                        machine_id,
                        name,
                        x,
                        y,
                    } = &ev
                    {
                        dropzone::show(&handle, machine_id, name, *x, *y);
                        continue;
                    }
                    if matches!(ev, EngineEvent::SwapRequested { .. }) {
                        continue; // handled by the engine
                    }
                    if matches!(ev, EngineEvent::Status) {
                        if let Some(st) = handle.try_state::<AppState>() {
                            popup::update(&handle, &st.engine.transfer_views());
                        }
                    }
                    if matches!(ev, EngineEvent::Invite { .. }) {
                        // Another PC wants to connect: bring the prompt to the front.
                        show_main(&handle);
                    }
                    let _ = handle.emit("engine-event", &ev);
                    if let Some(s) = handle.try_state::<AppState>() {
                        refresh_tray(&s);
                    }
                })?;

            let tray_icons = tray_icon::Icons::new(app.default_window_icon());
            app.manage(AppState {
                engine,
                tray_status: status,
                tray_sharing: sharing,
                tray_stay: stay,
                tray_broadcast: broadcast,
                tray_switch: switch,
                tray_update: update_item,
                tray_shown: Default::default(),
                tray_icons,
                mica,
            });
            send_to::sync(app.state::<AppState>().engine.config().app.send_to_menu);
            {
                let st = app.state::<AppState>().engine.status();
                let dir = std::path::PathBuf::from(st.config_dir);
                let version = app.package_info().version.to_string();
                std::thread::spawn(move || flowkvm_core::permissions::after_update(&dir, &version));
            }
            phone::sync(app.handle());
            // Started with a command line action and no window wanted (e.g. --send).
            let args: Vec<String> = std::env::args().collect();
            let ran_cli = cli::run(app.handle(), &args);

            // Updates: checked and downloaded in the background (see updates.rs).
            app.manage(share::Share::default());
            // Development aid: FLOWKVM_SHARE_ON_START=1 opens the Add a PC server at launch, so it
            // can be tested with a browser or curl without clicking through the UI.
            #[cfg(debug_assertions)]
            if std::env::var_os("FLOWKVM_SHARE_ON_START").is_some() {
                let h = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    match share::start(&h).await {
                        Ok(s) => {
                            tracing::info!(urls = ?s.urls, "share started (FLOWKVM_SHARE_ON_START)")
                        }
                        Err(e) => tracing::warn!(error = %e, "share failed to start"),
                    }
                });
            }
            app.manage(updates::Updates::new(
                app.package_info().version.to_string(),
            ));
            updates::spawn_scheduler(app.handle().clone(), |app| {
                app.state::<AppState>()
                    .engine
                    .config()
                    .app
                    .auto_check_updates
            });
            refresh_tray(&app.state::<AppState>());
            if app
                .state::<AppState>()
                .engine
                .config()
                .input
                .highlight_pointer
            {
                halo::create(app.handle());
            }
            if app.state::<AppState>().engine.config().input.edge_hint {
                hint::create(app.handle());
            }
            if app.state::<AppState>().engine.config().input.find_pointer {
                spotlight::create(app.handle());
            }
            // Development aid: FLOWKVM_SPOT_TEST=1 shows the spotlight every 4 s.
            #[cfg(debug_assertions)]
            if std::env::var_os("FLOWKVM_SPOT_TEST").is_some() {
                let h = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    spotlight::show(&h);
                });
            }
            // Development aid: FLOWKVM_HALO_TEST=x,y flashes the pointer highlight there every 2 s.
            #[cfg(debug_assertions)]
            if let Some((x, y)) = std::env::var("FLOWKVM_HALO_TEST")
                .ok()
                .and_then(|v| {
                    v.split_once(',')
                        .map(|(a, b)| (a.parse().ok(), b.parse().ok()))
                })
                .and_then(|(a, b)| Some((a?, b?)))
            {
                let h = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    halo::flash(&h, x, y);
                });
            }
            if !start_minimized && !ran_cli {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let Some(s) = window.try_state::<AppState>() else {
                    return; // the engine never started: let the window close
                };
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
            open_received_dir,
            show_received,
            connect_device,
            cancel_connect,
            accept_invite,
            decline_invite,
            ui_info,
            check_update,
            install_update,
            get_update_state,
            share_start,
            share_stop,
            get_share_state,
            app_version,
            get_permissions,
            reverse_connection,
            get_transfers,
            cancel_transfer,
            set_stay,
            set_broadcast,
            switch_to,
            wake_pc,
            power_all,
            secure_desktop_status,
            fullscreen_helper_state,
            setup_fullscreen_helper,
            open_url,
            phone_devices,
            send_files_to_phone,
            clipboard_history,
            copy_from_history,
            clear_clipboard_history,
            set_secure_desktop,
            diagnostics_bundle,
            pick_folder,
            save_profile,
            delete_profile,
            apply_profile,
            current_network,
            phone_info,
            phone_decide,
            phone_forget,
            qr_svg,
            gamepad_info,
            setup_gamepads,
            request_permissions,
            reset_permissions,
            open_permission_settings,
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
