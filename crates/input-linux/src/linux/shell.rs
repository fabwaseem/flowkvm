//! Full-screen detection under Wayland, with the desktop's help.
//!
//! Wayland doesn't let one app see another's windows, so FlowKVM serves a small D-Bus object
//! (`dev.flowkvm.Shell` on the session bus) and a helper inside the desktop calls it whenever the
//! active window changes or goes in or out of full screen: a GNOME Shell extension or a KWin
//! script (`shell/`), installed from Settings. The helper sends whether the window is full screen
//! and its process ID; the app's name comes from the process, as under X11.
//!
//! Also: notifications shown on this PC, read by watching the session bus (as `dbus-monitor`
//! does) for calls to `org.freedesktop.Notifications.Notify`.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const BUS_NAME: &str = "dev.flowkvm.Shell";
const OBJECT_PATH: &str = "/dev/flowkvm/Shell";
const GNOME_UUID: &str = "flowkvm@anjumlabs.dev";
const GNOME_EXTENSION: &str = include_str!("../../shell/gnome-extension.js");
const KWIN_SCRIPT: &str = include_str!("../../shell/kwin-script.js");

#[derive(Clone, Copy)]
struct Active {
    fullscreen: bool,
    pid: u32,
    at: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static SERVICE: OnceLock<()> = OnceLock::new();

struct Shell;

#[zbus::interface(name = "dev.flowkvm.Shell1")]
impl Shell {
    /// The desktop's helper: the active window changed or went in or out of full screen.
    fn set_active(&self, fullscreen: bool, pid: u32) {
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Active {
            fullscreen,
            pid,
            at: Instant::now(),
        });
    }
}

/// Serve `dev.flowkvm.Shell` (once, on a thread of its own).
fn ensure_service() {
    SERVICE.get_or_init(|| {
        std::thread::Builder::new()
            .name("flowkvm-shell".into())
            .spawn(|| {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async {
                    let built = zbus::connection::Builder::session()
                        .name(BUS_NAME)
                        .serve_at(OBJECT_PATH, Shell)
                        .build()
                        .await;
                    match built {
                        Ok(_conn) => std::future::pending::<()>().await,
                        Err(e) => eprintln!("flowkvm: full-screen helper service: {e}"),
                    }
                });
            })
            .ok();
    });
}

fn active() -> Option<Active> {
    ensure_service();
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wayland: the desktop's helper reported a full-screen window in front.
pub fn fullscreen() -> bool {
    active().is_some_and(|a| a.fullscreen)
}

/// Wayland: the app in front, from the process the helper reported.
pub fn app() -> Option<String> {
    let a = active()?;
    if a.pid == 0 {
        return None;
    }
    let exe = std::fs::read_link(format!("/proc/{}/exe", a.pid)).ok()?;
    flowkvm_input_windows::app_name(&exe.to_string_lossy())
}

/// Which desktop's helper this session needs: "gnome", "kde" or "" (none available).
pub fn desktop() -> &'static str {
    let d = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    if d.contains("gnome") {
        "gnome"
    } else if d.contains("kde") {
        "kde"
    } else {
        ""
    }
}

/// The helper's state: (needed here, installed, heard from it in this session).
pub fn helper_state() -> (bool, bool, bool) {
    let needed = super::session() == super::Session::Wayland && !desktop().is_empty();
    let installed = match desktop() {
        "gnome" => gnome_dir().is_some_and(|d| d.join("extension.js").exists()),
        "kde" => kwin_dir().is_some_and(|d| d.join("contents/code/main.js").exists()),
        _ => false,
    };
    let heard = active().is_some_and(|a| a.at.elapsed().as_secs() < 24 * 3600);
    (needed, installed, heard)
}

fn data_home() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share")))
}

fn gnome_dir() -> Option<std::path::PathBuf> {
    Some(data_home()?.join("gnome-shell/extensions").join(GNOME_UUID))
}

fn kwin_dir() -> Option<std::path::PathBuf> {
    Some(data_home()?.join("kwin/scripts/flowkvm"))
}

fn run(cmd: &str, args: &[&str]) -> bool {
    std::process::Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Install and turn on the helper for this desktop. Returns what the user should know.
pub fn install_helper() -> Result<String, String> {
    ensure_service();
    match desktop() {
        "gnome" => {
            let dir = gnome_dir().ok_or("no home folder")?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let metadata = format!(
                r#"{{
  "uuid": "{GNOME_UUID}",
  "name": "FlowKVM",
  "description": "Tells FlowKVM when a full-screen app or game is in front, so the pointer stays on this PC.",
  "shell-version": ["45", "46", "47", "48", "49", "50"],
  "url": "https://github.com/fabwaseem/flowkvm"
}}
"#
            );
            std::fs::write(dir.join("metadata.json"), metadata).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("extension.js"), GNOME_EXTENSION).map_err(|e| e.to_string())?;
            // Known to GNOME Shell only after it restarts (on Wayland: signing out and in).
            run("gnome-extensions", &["enable", GNOME_UUID]);
            run(
                "gdbus",
                &[
                    "call",
                    "--session",
                    "--dest",
                    "org.gnome.Shell.Extensions",
                    "--object-path",
                    "/org/gnome/Shell/Extensions",
                    "--method",
                    "org.gnome.Shell.Extensions.EnableExtension",
                    GNOME_UUID,
                ],
            );
            Ok("Installed. Sign out and back in once, then it works from then on.".into())
        }
        "kde" => {
            let dir = kwin_dir().ok_or("no home folder")?;
            let code = dir.join("contents/code");
            std::fs::create_dir_all(&code).map_err(|e| e.to_string())?;
            std::fs::write(
                dir.join("metadata.json"),
                r#"{
  "KPlugin": {
    "Id": "flowkvm",
    "Name": "FlowKVM",
    "Description": "Tells FlowKVM when a full-screen app or game is in front, so the pointer stays on this PC.",
    "Version": "1.0",
    "License": "MIT"
  },
  "X-Plasma-API": "javascript",
  "X-Plasma-MainScript": "code/main.js",
  "KPackageStructure": "KWin/Script"
}
"#,
            )
            .map_err(|e| e.to_string())?;
            std::fs::write(code.join("main.js"), KWIN_SCRIPT).map_err(|e| e.to_string())?;
            let on = [
                "--file",
                "kwinrc",
                "--group",
                "Plugins",
                "--key",
                "flowkvmEnabled",
                "true",
            ];
            let _ = run("kwriteconfig6", &on) || run("kwriteconfig5", &on);
            run(
                "gdbus",
                &[
                    "call",
                    "--session",
                    "--dest",
                    "org.kde.KWin",
                    "--object-path",
                    "/KWin",
                    "--method",
                    "org.kde.KWin.reconfigure",
                ],
            );
            Ok("Installed and turned on.".into())
        }
        _ => Err("Full-screen detection under Wayland works with GNOME and KDE Plasma.".into()),
    }
}

/// Call `cb(app, title, body)` for every notification shown on this PC from now on.
pub fn watch_notifications(cb: Box<dyn Fn(String, String, String) + Send + Sync>) -> bool {
    std::thread::Builder::new()
        .name("flowkvm-notifications".into())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                if let Err(e) = monitor_notifications(&cb).await {
                    eprintln!("flowkvm: watching notifications: {e}");
                }
            });
        })
        .is_ok()
}

async fn monitor_notifications(
    cb: &(dyn Fn(String, String, String) + Send + Sync),
) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let conn = zbus::connection::Builder::session().build().await?;
    let rule = zbus::MatchRule::try_from(
        "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
    )?;
    zbus::fdo::MonitoringProxy::new(&conn)
        .await?
        .become_monitor(&[rule], 0)
        .await?;
    type NotifyArgs = (
        String,
        u32,
        String,
        String,
        String,
        Vec<String>,
        std::collections::HashMap<String, zbus::OwnedVariant>,
        i32,
    );
    let mut stream = zbus::MessageStream::from(&conn);
    while let Some(msg) = stream.next().await {
        let Ok(msg) = msg else { continue };
        if msg.header().member().is_none_or(|m| m.as_str() != "Notify") {
            continue;
        }
        if let Ok((app, _, _, title, body, ..)) = msg.body().deserialize::<NotifyArgs>() {
            if !title.is_empty() || !body.is_empty() {
                cb(app, title, body);
            }
        }
    }
    Ok(())
}
