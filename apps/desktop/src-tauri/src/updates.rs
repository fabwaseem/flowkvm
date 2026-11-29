//! Automatic updates, the way desktop apps are expected to do them:
//!
//! * check in the background shortly after start, every few hours, and when the window is
//!   opened after a while; retry sooner after a network failure;
//! * download and verify (minisign) the new version in the background as soon as it is found;
//! * then offer a one-click "Restart to update" (window, tray, Windows notification).
//!
//! The UI reads [`UpdateState`] through `get_update_state` and the `update-state` event.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

/// A check that takes longer than this is treated as a network failure.
const CHECK_TIMEOUT: Duration = Duration::from_secs(25);
/// Downloads are allowed to be slow, but not to hang forever.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(8);
const CHECK_EVERY: Duration = Duration::from_secs(2 * 3600);
const RETRY_AFTER: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];
/// Opening the window re-checks if the last check is older than this.
const RECHECK_ON_OPEN_AFTER: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Downloading,
    /// Downloaded and verified; installing only needs a restart.
    Ready,
    Installing,
    Error,
    /// A newer version exists, but a package manager owns this install (see `managed_by`).
    Managed,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UpdateState {
    pub phase: Phase,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub downloaded: u64,
    pub total: Option<u64>,
    /// Unix seconds of the last completed check (successful or not).
    pub last_checked: Option<u64>,
    pub error: Option<String>,
    /// Package manager that updates this copy ("Scoop"); FlowKVM then only reports updates.
    pub managed_by: Option<String>,
}

/// A package manager that owns this install. Scoop unpacks FlowKVM into its own folder; running
/// the regular installer from there would create a second copy, so updates are left to Scoop.
/// (winget and Chocolatey run the regular installer, so in-app updates are fine for them.)
pub fn managed_by() -> Option<&'static str> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.to_string_lossy().to_lowercase();
    p.contains("\\scoop\\apps\\").then_some("Scoop")
}

pub struct Updates {
    state: Mutex<UpdateState>,
    ready: Mutex<Option<(Update, Vec<u8>)>>,
    running: AtomicBool,
    last_attempt: Mutex<Option<Instant>>,
    wake: Notify,
}

impl Updates {
    pub fn new(current_version: String) -> Self {
        Self {
            state: Mutex::new(UpdateState {
                current_version,
                managed_by: managed_by().map(String::from),
                ..Default::default()
            }),
            ready: Mutex::new(None),
            running: AtomicBool::new(false),
            last_attempt: Mutex::new(None),
            wake: Notify::new(),
        }
    }

    pub fn state(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    /// The window was opened: check again if the last check is old.
    pub fn on_window_shown(&self) {
        let stale = self
            .last_attempt
            .lock()
            .unwrap()
            .is_none_or(|t| t.elapsed() > RECHECK_ON_OPEN_AFTER);
        if stale {
            self.wake.notify_one();
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn set(app: &AppHandle, f: impl FnOnce(&mut UpdateState)) {
    let u = app.state::<Updates>();
    let snapshot = {
        let mut s = u.state.lock().unwrap();
        f(&mut s);
        s.clone()
    };
    crate::refresh_update_tray(app, &snapshot);
    let _ = app.emit("update-state", &snapshot);
}

fn friendly_error(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("timed out") || l.contains("timeout") {
        "GitHub didn't respond in time. FlowKVM will try again shortly.".into()
    } else if l.contains("error sending request") || l.contains("dns") || l.contains("connect") {
        "Couldn't reach GitHub. Check the internet connection; FlowKVM will try again shortly."
            .into()
    } else if l.contains("signature") {
        "The downloaded update failed its signature check and was discarded.".into()
    } else {
        e.to_string()
    }
}

/// Check for an update and, if there is one, download and verify it. Single-flight: a check
/// already in progress is not started twice. Returns the resulting state.
pub async fn check_and_download(app: &AppHandle) -> UpdateState {
    let u = app.state::<Updates>();
    if u.running.swap(true, Ordering::AcqRel) {
        return u.state();
    }
    *u.last_attempt.lock().unwrap() = Some(Instant::now());
    let result = run(app).await;
    u.running.store(false, Ordering::Release);
    if let Err(e) = result {
        tracing::info!(error = %e, "update check failed");
        set(app, |s| {
            s.phase = Phase::Error;
            s.error = Some(friendly_error(&e));
            s.last_checked = Some(now_secs());
        });
    }
    u.state()
}

async fn run(app: &AppHandle) -> Result<(), String> {
    let u = app.state::<Updates>();
    if u.state().phase == Phase::Ready {
        // Already downloaded; a newer one is picked up after this one is installed.
        return Ok(());
    }
    set(app, |s| {
        s.phase = Phase::Checking;
        s.error = None;
    });
    let updater = app.updater().map_err(|e| e.to_string())?;
    let found = tokio::time::timeout(CHECK_TIMEOUT, updater.check())
        .await
        .map_err(|_| "timed out".to_string())?
        .map_err(|e| e.to_string())?;
    let Some(update) = found else {
        set(app, |s| {
            s.phase = Phase::UpToDate;
            s.version = None;
            s.notes = None;
            s.last_checked = Some(now_secs());
        });
        return Ok(());
    };
    if let Some(pm) = managed_by() {
        tracing::info!(version = %update.version, manager = pm, "update available via package manager");
        set(app, |s| {
            s.phase = Phase::Managed;
            s.version = Some(update.version.clone());
            s.notes = update.body.clone();
            s.last_checked = Some(now_secs());
        });
        return Ok(());
    }
    tracing::info!(version = %update.version, "update found; downloading");
    set(app, |s| {
        s.phase = Phase::Downloading;
        s.version = Some(update.version.clone());
        s.notes = update.body.clone();
        s.date = update.date.map(|d| d.to_string());
        s.downloaded = 0;
        s.total = None;
        s.last_checked = Some(now_secs());
    });
    let mut done: u64 = 0;
    let mut last_emit = Instant::now();
    let bytes = tokio::time::timeout(
        DOWNLOAD_TIMEOUT,
        update.download(
            |chunk, total| {
                done += chunk as u64;
                // Throttle UI events to ~5 per second.
                if last_emit.elapsed() > Duration::from_millis(200) {
                    last_emit = Instant::now();
                    let d = done;
                    set(app, |s| {
                        s.downloaded = d;
                        s.total = total;
                    });
                }
            },
            || {},
        ),
    )
    .await
    .map_err(|_| "download timed out".to_string())?
    .map_err(|e| e.to_string())?;
    let version = update.version.clone();
    let size = bytes.len() as u64;
    *u.ready.lock().unwrap() = Some((update, bytes));
    set(app, |s| {
        s.phase = Phase::Ready;
        s.downloaded = size;
        s.total = Some(size);
    });
    tracing::info!(%version, "update downloaded and verified");
    let _ = app
        .notification()
        .builder()
        .title(format!("FlowKVM {version} is ready"))
        .body("Restart FlowKVM to finish updating. It takes a few seconds.")
        .show();
    Ok(())
}

/// Install the downloaded update and restart. Releases all remote input first.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let u = app.state::<Updates>();
    let Some((update, bytes)) = u.ready.lock().unwrap().take() else {
        return Err("no update is ready to install".into());
    };
    set(app, |s| s.phase = Phase::Installing);
    // Release every remote key and stop the hooks before the installer takes over.
    app.state::<crate::AppState>().engine.stop();
    if let Err(e) = update.install(bytes) {
        set(app, |s| {
            s.phase = Phase::Error;
            s.error = Some(format!("Installing failed: {e}"));
        });
        return Err(e.to_string());
    }
    app.restart();
}

/// Background schedule. Runs for the life of the app.
pub fn spawn_scheduler(app: AppHandle, enabled: impl Fn(&AppHandle) -> bool + Send + 'static) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_AFTER).await;
        let mut failures = 0usize;
        loop {
            let mut wait = CHECK_EVERY;
            if enabled(&app) {
                let s = check_and_download(&app).await;
                if s.phase == Phase::Error {
                    wait = RETRY_AFTER[failures.min(RETRY_AFTER.len() - 1)];
                    failures += 1;
                } else {
                    failures = 0;
                }
            }
            let u = app.state::<Updates>();
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = u.wake.notified() => {}
            }
        }
    });
}
