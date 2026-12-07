//! Session control messages and clipboard loop prevention.

use crate::platform::Platform;
use flowkvm_protocol::{DisconnectReason, MonitorInfo};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Non-input messages for a session writer task.
#[derive(Debug, Clone)]
pub enum Control {
    /// Clipboard text, with its HTML formatting when there is some.
    Clipboard(String, Option<String>),
    Topology(Vec<MonitorInfo>),
    /// Client: acknowledge a heartbeat carrying this timestamp.
    Ack(u64),
    Disconnect(DisconnectReason),
    /// Ask the peer to swap host and client with this PC.
    SwapRoles,
    /// This PC's battery, Wi-Fi signal and adapters (sent to peers that understand it).
    DeviceStatus(flowkvm_protocol::DeviceStatus),
    /// This PC was locked: lock the peer too (if it understands it).
    LockScreen,
    /// Someone is using this PC: the peer turns its screen on.
    KeepAwake,
    /// What this PC can do changed (a driver was installed): tell the peer again.
    PeerInfo(flowkvm_protocol::PeerInfo),
    /// An option that works across PCs changed here (see [`crate::config::SHARED_SETTINGS`]).
    Setting(String, bool),
    /// A game controller's state, for the PC that has the pointer.
    Gamepad(flowkvm_protocol::GamepadState),
    /// Host → client: the pointer is on that client now, or has left it.
    PointerHere(bool),
    /// Host → client: show where the pointer is.
    FindPointer,
    /// Sleep, restart or shut down along with this PC.
    Power(flowkvm_protocol::PowerAction),
    /// A notification shown on this PC (or a phone connected to it), for the PC with the
    /// pointer to show.
    Notify {
        from: String,
        app: String,
        title: String,
        body: String,
    },
    /// Two-way control: the host's screens and where the client's are (host → client).
    Arrangement {
        host: Vec<MonitorInfo>,
        yours: Vec<(i32, i32, i32, i32)>,
    },
}

/// Another PC asked this one to sleep, restart or shut down with it ("power actions for all
/// PCs"), allowed unless this PC turned that off.
pub fn power_for_peer(
    hub: &crate::status::StatusHub,
    cfg: &parking_lot::RwLock<crate::config::Config>,
    platform: &std::sync::Arc<dyn Platform>,
    action: flowkvm_protocol::PowerAction,
    from: &str,
) {
    if action == flowkvm_protocol::PowerAction::ScreenOff {
        screen_off_for_peer(hub, cfg, platform, from);
        return;
    }
    if !cfg.read().input.accept_power_actions {
        tracing::info!(
            ?action,
            from,
            "power action from another PC refused (turned off)"
        );
        return;
    }
    tracing::info!(?action, from, "power action from another PC");
    hub.emit(crate::status::EngineEvent::Notice {
        message: format!("{from} asked this PC to {}", action_words(action)),
    });
    let p = platform.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        if !p.power(action) {
            tracing::warn!(?action, "power action failed");
        }
    });
}

pub fn action_words(a: flowkvm_protocol::PowerAction) -> &'static str {
    match a {
        flowkvm_protocol::PowerAction::Sleep => "sleep",
        flowkvm_protocol::PowerAction::Restart => "restart",
        flowkvm_protocol::PowerAction::ShutDown => "shut down",
        flowkvm_protocol::PowerAction::ScreenOff => "turn its screen off",
    }
}

/// A notification from another PC: shown here (by the app) if the pointer is on this PC.
pub fn notification_for_peer(
    hub: &crate::status::StatusHub,
    cfg: &parking_lot::RwLock<crate::config::Config>,
    from: String,
    app: String,
    title: String,
    body: String,
) {
    if !cfg.read().app.share_notifications {
        return;
    }
    *hub.last_peer_notification.lock() = Some((title.clone(), std::time::Instant::now()));
    hub.emit(crate::status::EngineEvent::PeerNotification {
        from,
        app,
        title,
        body,
    });
}

/// Someone using this PC within this long keeps its screen on whatever the others do.
pub const SCREEN_OFF_IDLE_MS: u64 = 30_000;

/// The PC in use started its screensaver or turned its screen off ("Screens off together"):
/// turn this one's off too, unless someone is using it.
pub fn screen_off_for_peer(
    hub: &crate::status::StatusHub,
    cfg: &parking_lot::RwLock<crate::config::Config>,
    platform: &std::sync::Arc<dyn Platform>,
    from: &str,
) {
    if !cfg.read().input.screens_off_together {
        return;
    }
    // Unknown idle time (Linux): assume nobody is using it.
    if platform.idle_ms().unwrap_or(u64::MAX) < SCREEN_OFF_IDLE_MS {
        tracing::debug!(from, "screen stays on: this PC is in use");
        return;
    }
    tracing::info!(from, "screens off together");
    *hub.screen_off_by_peer.lock() = Some(std::time::Instant::now());
    if !platform.screen_off() {
        tracing::warn!("couldn't turn the screen off");
    }
}

/// Another PC was locked: lock this one too, when "Lock together" is on. The lock that
/// follows isn't passed back on.
pub fn lock_for_peer(
    hub: &crate::status::StatusHub,
    cfg: &parking_lot::RwLock<crate::config::Config>,
    platform: &std::sync::Arc<dyn Platform>,
) {
    if !cfg.read().input.lock_together {
        return;
    }
    *hub.locked_by_peer.lock() = Some(std::time::Instant::now());
    let p = platform.clone();
    std::thread::spawn(move || {
        if !p.lock_screen() {
            tracing::warn!("couldn't lock the screen");
        }
    });
}

/// Prevents clipboard ping-pong: text we just received from the peer (or just sent) is not
/// sent again when Windows reports the resulting clipboard change.
#[derive(Default)]
pub struct ClipboardSync {
    last_hash: AtomicU64,
    pub debounce_generation: AtomicU64,
}

fn hash(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish() | 1
}

impl ClipboardSync {
    pub fn apply_remote(&self, platform: &dyn Platform, text: String, html: Option<String>) {
        let h = hash(&text);
        if self.last_hash.swap(h, Relaxed) == h {
            return;
        }
        match html {
            Some(html) => {
                platform.clipboard_write_content(flowkvm_input_windows::ClipboardContent::Html {
                    text,
                    html,
                })
            }
            None => platform.clipboard_write(text),
        }
    }

    /// Read the local clipboard after a change; returns text to send if it is new.
    pub fn local_changed(&self, platform: &dyn Platform, max_bytes: usize) -> Option<String> {
        self.accept_local_text(platform.clipboard_read(max_bytes)?)
    }

    /// Text just read from the local clipboard: returns it if it should be sent (not empty,
    /// not what we last sent or received).
    pub fn accept_local_text(&self, text: String) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let h = hash(&text);
        if self.last_hash.swap(h, Relaxed) == h {
            return None;
        }
        Some(text)
    }
}

/// Another PC is being used and asked this one to keep its screen on.
pub fn keep_awake_for_peer(
    hub: &crate::status::StatusHub,
    platform: &std::sync::Arc<dyn Platform>,
) {
    *hub.woken_by_peer.lock() = Some(std::time::Instant::now());
    platform.wake_display();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::FakePlatform;

    #[test]
    fn no_echo_loops() {
        let p = FakePlatform::new(vec![]);
        let s = ClipboardSync::default();
        *p.clipboard.lock() = Some("hello".into());
        assert_eq!(s.local_changed(&p, 100).as_deref(), Some("hello"));
        assert!(s.local_changed(&p, 100).is_none(), "same text not resent");
        s.apply_remote(&p, "from peer".into(), None);
        assert_eq!(p.clipboard.lock().as_deref(), Some("from peer"));
        // Windows then reports a clipboard change for the text we wrote: must not echo back.
        assert!(s.local_changed(&p, 100).is_none());
        *p.clipboard.lock() = Some("new local".into());
        assert!(s.local_changed(&p, 100).is_some());
    }
}
