//! TOML configuration. Read at startup and on explicit changes only — never on the input path.

use flowkvm_protocol::{MonitorInfo, MoveMode, Role};
use flowkvm_screen_layout::Side;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 47800;
pub const DEFAULT_DISCOVERY_PORT: u16 = 47801;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub role: Role,
    /// Display name; empty = computer name.
    pub machine_name: String,
    pub network: NetworkConfig,
    pub input: InputConfig,
    pub clipboard: ClipboardConfig,
    pub app: AppConfig,
    pub layout: LayoutConfig,
    /// Arrangements remembered per network ("Home desk", "Office").
    pub profiles: ProfilesConfig,
}

/// Arrangements remembered per network.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ProfilesConfig {
    /// Switch to the profile of the network this PC is on, by itself.
    pub auto: bool,
    pub list: Vec<Profile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// The network it belongs to ("Wi-Fi: Home", "Network 192.168.1.0/24").
    pub network: String,
    pub layout: LayoutConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            role: Role::Host,
            machine_name: String::new(),
            network: NetworkConfig::default(),
            input: InputConfig::default(),
            clipboard: ClipboardConfig::default(),
            app: AppConfig::default(),
            layout: LayoutConfig::default(),
            profiles: ProfilesConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NetworkConfig {
    pub port: u16,
    pub discovery_port: u16,
    /// Host: local address to listen/announce on ("0.0.0.0" = all interfaces).
    pub bind_address: String,
    /// Client: manual host address ("192.168.1.10" or "192.168.1.10:47800"); empty = discovery.
    pub host_address: String,
    /// Pre-paired fleets: PCs given the same 8-character code (usually in `policy.toml`) pair
    /// with each other by themselves: the PC that shares keeps pairing open with it, a
    /// controlled PC with no PC yet pairs with it. Empty: off.
    pub fleet_code: String,
    pub discovery: bool,
    pub auto_reconnect: bool,
    pub heartbeat_ms: u64,
    /// A session with no traffic for this long is considered dead.
    pub session_timeout_ms: u64,
    /// Client: release all injected input if nothing arrives for this long.
    pub watchdog_ms: u64,
    /// Put Wi-Fi adapters into low-latency mode while a session is connected.
    pub wifi_low_latency: bool,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            discovery_port: DEFAULT_DISCOVERY_PORT,
            bind_address: "0.0.0.0".into(),
            host_address: String::new(),
            fleet_code: String::new(),
            discovery: true,
            auto_reconnect: true,
            heartbeat_ms: 250,
            session_timeout_ms: 2000,
            watchdog_ms: 1500,
            wifi_low_latency: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InputConfig {
    pub sharing_enabled: bool,
    pub emergency_hotkey: String,
    pub corner_dead_zone_px: i32,
    pub adjacency_tolerance_px: i32,
    pub switch_cooldown_ms: u64,
    pub lock_while_button_held: bool,
    pub mouse_mode: MoveMode,
    /// Swap Ctrl and Cmd/Windows when controlling a PC with a different OS: "auto" (swap
    /// between a Mac and a non-Mac, so Ctrl+C on Windows is Cmd+C on the Mac), "always" or
    /// "never".
    pub ctrl_cmd_swap: String,
    /// Briefly ring the pointer when it arrives on this PC from another one.
    pub highlight_pointer: bool,
    /// Dim this PC's screens while the pointer is on another PC.
    pub dim_other_screens: bool,
    /// Tapping Ctrl on its own, or shaking the mouse, shows where the pointer is.
    pub find_pointer: bool,
    /// Modifiers + 1-9 jump straight to a PC (numbered left to right as arranged). Empty: off.
    pub switch_modifiers: String,
    /// Turns "Stay on this PC" on and off. Empty: no hotkey.
    pub stay_hotkey: String,
    /// Turns "Type on all PCs" on and off. Empty: no hotkey.
    pub broadcast_hotkey: String,
    /// Stay on this PC while a full-screen app (a game, a video) is in front.
    pub stay_in_fullscreen: bool,
    /// Stay on this PC while one of these apps is in front ("photoshop", "game.exe").
    pub stay_apps: Vec<String>,
    /// What pushing into each screen corner does.
    pub hot_corners: HotCorners,
    /// Other PCs may put this one to sleep, restart or shut it down ("power actions for all
    /// PCs").
    pub accept_power_actions: bool,
    /// Use this paired PC's microphone here (machine id; empty: off). Needs a virtual cable.
    pub mic_from: String,
    /// Use this paired PC's camera here (machine id; empty: off). Needs a virtual camera.
    pub cam_from: String,
    /// Near a screen edge that leads to another PC, show that PC's name there.
    pub edge_hint: bool,
    /// What it takes to cross an edge onto another PC (unless a PC has its own rule).
    pub edge: EdgeConfig,
    /// Settings for single PCs.
    pub per_pc: Vec<PcSettings>,
    /// Locking one PC locks the other connected PCs too.
    pub lock_together: bool,
    /// While you use one PC, the connected PCs don't go to sleep or turn their screens off.
    pub keep_awake_together: bool,
    /// Game controllers on this PC work on the PC that has the pointer.
    pub share_gamepads: bool,
    /// Sound follows the pointer: while this PC controls another one, what that PC plays comes
    /// out of this PC's speakers (turn it on on both).
    pub audio_follows_pointer: bool,
    /// Both PCs' keyboards and mice drive both: the controlled PC also captures its own input
    /// and sends it over when its pointer crosses to the PC that shares (turn it on on both).
    pub two_way: bool,
}

/// What it takes to cross an edge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EdgeConfig {
    /// "instant", "push" (keep pushing), "dwell" (rest against the edge) or "modifier" (hold a
    /// key).
    pub mode: String,
    /// Push: how far to keep pushing, in pixels.
    pub push_px: i32,
    /// Dwell: how long to rest against the edge.
    pub dwell_ms: u64,
    /// Modifier: "ctrl", "alt", "shift" or "win".
    pub modifier: String,
}

impl Default for EdgeConfig {
    fn default() -> Self {
        Self {
            mode: "instant".into(),
            push_px: 150,
            dwell_ms: 300,
            modifier: "ctrl".into(),
        }
    }
}

impl EdgeConfig {
    pub fn rule(&self) -> crate::router::EdgeRule {
        use crate::router::EdgeRule;
        match self.mode.as_str() {
            "push" => EdgeRule::Push(self.push_px.clamp(10, 2000)),
            "dwell" => EdgeRule::Dwell(std::time::Duration::from_millis(
                self.dwell_ms.clamp(50, 3000),
            )),
            "modifier" => crate::hotkey::ModKey::parse(&self.modifier)
                .map(EdgeRule::Modifier)
                .unwrap_or(EdgeRule::Instant),
            _ => EdgeRule::Instant,
        }
    }
}

/// Settings for one PC (by machine id).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PcSettings {
    pub machine_id: String,
    /// Its own edge rule; `None` uses the general one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeConfig>,
    /// Pointer speed on that PC (1 = unchanged).
    pub pointer_speed: f32,
    /// Scroll speed on that PC (1 = unchanged).
    pub scroll_speed: f32,
    pub invert_scroll: bool,
    /// Keys that type as other keys on that PC ("CapsLock" → "Ctrl").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub key_map: Vec<KeyMapping>,
}

/// One key mapping: pressing `from` types `to` on that PC (key names: "CapsLock", "RightAlt",
/// "Win", "F5", "A"…).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeyMapping {
    pub from: String,
    pub to: String,
}

impl Default for PcSettings {
    fn default() -> Self {
        Self {
            machine_id: String::new(),
            edge: None,
            pointer_speed: 1.0,
            scroll_speed: 1.0,
            invert_scroll: false,
            key_map: Vec::new(),
        }
    }
}

impl PcSettings {
    pub fn rule(&self, general: &EdgeConfig) -> crate::router::PcRule {
        crate::router::PcRule {
            edge: self.edge.as_ref().unwrap_or(general).rule(),
            pointer_speed: self.pointer_speed.clamp(0.2, 5.0),
            scroll_speed: self.scroll_speed.clamp(0.2, 10.0),
            invert_scroll: self.invert_scroll,
            key_map: crate::router::KeyMap::from_pairs(self.key_map.iter().filter_map(|m| {
                Some((
                    crate::hotkey::key_by_name(&m.from)?,
                    crate::hotkey::key_by_name(&m.to)?,
                ))
            })),
        }
    }
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            sharing_enabled: true,
            emergency_hotkey: "Ctrl+Alt+Shift+F12".into(),
            corner_dead_zone_px: 0,
            adjacency_tolerance_px: 8,
            switch_cooldown_ms: 50,
            lock_while_button_held: true,
            mouse_mode: MoveMode::Absolute,
            ctrl_cmd_swap: "auto".into(),
            highlight_pointer: true,
            dim_other_screens: false,
            find_pointer: true,
            switch_modifiers: "Ctrl+Alt".into(),
            stay_hotkey: "Ctrl+Alt+Shift+S".into(),
            broadcast_hotkey: "Ctrl+Alt+Shift+A".into(),
            stay_in_fullscreen: false,
            stay_apps: Vec::new(),
            hot_corners: HotCorners::default(),
            accept_power_actions: true,
            mic_from: String::new(),
            cam_from: String::new(),
            edge_hint: true,
            edge: EdgeConfig::default(),
            per_pc: Vec::new(),
            lock_together: false,
            keep_awake_together: false,
            share_gamepads: false,
            audio_follows_pointer: false,
            two_way: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ClipboardConfig {
    pub enabled: bool,
    /// Largest text shared, in bytes.
    pub max_bytes: usize,
    pub debounce_ms: u64,
    /// Share pictures (screenshots, copied images). Needs FlowKVM 0.3+ on both PCs.
    pub images: bool,
    /// Share copied files and folders. Needs FlowKVM 0.3+ on both PCs.
    pub files: bool,
    /// Largest picture or set of files sent or accepted, in megabytes.
    pub max_transfer_mb: u64,
    /// Folder for received files; empty: kept aside for pasting (files sent with "Send to
    /// PC" then go to Downloads).
    pub save_to: String,
    /// Keep formatting (HTML, rich text) when text is shared.
    pub rich_text: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_bytes: 256 * 1024,
            debounce_ms: 40,
            images: true,
            files: true,
            max_transfer_mb: 1024,
            save_to: String::new(),
            rich_text: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub log_level: String,
    /// Check GitHub Releases for signed updates in the background.
    pub auto_check_updates: bool,
    /// "FlowKVM (other PC)" in Explorer's Send to menu.
    pub send_to_menu: bool,
    /// Language of the app ("de", "es", …); empty: the system's.
    pub language: String,
    /// Serve the phone remote (touchpad and keyboard in a phone's browser) on the network.
    pub phone_remote: bool,
    pub phone_port: u16,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            minimize_to_tray: true,
            log_level: "info".into(),
            auto_check_updates: true,
            send_to_menu: true,
            language: String::new(),
            phone_remote: false,
            phone_port: 47812,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct LayoutConfig {
    pub machines: Vec<MachinePlacement>,
    pub disabled_edges: Vec<DisabledEdge>,
    /// Cross to a screen that lines up across a gap, not only where edges touch.
    pub cross_gaps: bool,
}

/// Saved world offset and last known monitors for a remote machine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MachinePlacement {
    pub machine_id: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub monitors: Vec<MonitorInfo>,
    /// Operating system ("windows", "macos", "linux"), for its coordinate units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// Screens placed one by one (world position of each monitor's top-left corner). Screens
    /// not listed keep their place relative to the machine (`x`, `y`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<ScreenPlacement>,
}

/// World position of one monitor of a remote machine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenPlacement {
    pub monitor_id: String,
    pub x: i32,
    pub y: i32,
}

/// Name stored in the config for an OS.
pub fn os_name(os: flowkvm_protocol::Os) -> Option<&'static str> {
    use flowkvm_protocol::Os;
    match os {
        Os::Windows => Some("windows"),
        Os::Macos => Some("macos"),
        Os::Linux => Some("linux"),
        _ => None,
    }
}

/// OS from its config name.
pub fn os_from_name(s: &str) -> Option<flowkvm_protocol::Os> {
    use flowkvm_protocol::Os;
    match s {
        "windows" => Some(Os::Windows),
        "macos" => Some(Os::Macos),
        "linux" => Some(Os::Linux),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct DisabledEdge {
    pub machine_id: String,
    pub monitor_id: String,
    pub side: Side,
}

impl Config {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(s) => toml::from_str(&s)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let s = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        write_atomic(path, s.as_bytes())
    }

    /// Validate values that would make the engine misbehave.
    pub fn validate(&self) -> Result<(), String> {
        if self.network.port == 0 || self.network.discovery_port == 0 {
            return Err("ports must be non-zero".into());
        }
        if self.network.port == self.network.discovery_port {
            return Err("TCP and discovery ports must differ".into());
        }
        if self.network.heartbeat_ms < 50 || self.network.heartbeat_ms > 5000 {
            return Err("heartbeat must be 50..5000 ms".into());
        }
        if self.network.session_timeout_ms < self.network.heartbeat_ms * 3 {
            return Err("session timeout must be at least 3 heartbeats".into());
        }
        if self.network.watchdog_ms < self.network.heartbeat_ms * 2 {
            return Err("watchdog must be at least 2 heartbeats".into());
        }
        if self.clipboard.max_transfer_mb == 0 || self.clipboard.max_transfer_mb > 64 * 1024 {
            return Err("file sharing limit must be between 1 MB and 64 GB".into());
        }
        if self.clipboard.max_bytes > flowkvm_protocol::MAX_CLIPBOARD_BYTES {
            return Err("clipboard limit too large".into());
        }
        if !self.network.bind_address.is_empty()
            && self
                .network
                .bind_address
                .parse::<std::net::Ipv4Addr>()
                .is_err()
        {
            return Err("bind address must be an IPv4 address".into());
        }
        crate::hotkey::Hotkey::parse(&self.input.emergency_hotkey)?;
        if !self.input.switch_modifiers.trim().is_empty() {
            crate::hotkey::parse_modifiers(&self.input.switch_modifiers)
                .map_err(|e| format!("PC switch keys: {e}"))?;
        }
        if !self.input.stay_hotkey.trim().is_empty() {
            crate::hotkey::Hotkey::parse(&self.input.stay_hotkey)
                .map_err(|e| format!("Stay on this PC key: {e}"))?;
        }
        Ok(())
    }
}

/* ───────────────────────────── Managed settings ───────────────────────────── */

/// Where an administrator puts `policy.toml` (deployed with Group Policy, Intune, MDM or a
/// configuration tool). It has the same sections as config.toml; every value in it is forced
/// and can't be changed in the app. A `[policy]` section adds rules of its own:
/// `allow_new_pairings = false` stops connecting new PCs.
pub fn policy_path() -> PathBuf {
    if cfg!(windows) {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("FlowKVM").join("policy.toml")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Library/Application Support/FlowKVM/policy.toml")
    } else {
        PathBuf::from("/etc/flowkvm/policy.toml")
    }
}

/// Managed settings (empty when there is no policy file).
#[derive(Debug, Clone, Default)]
pub struct Policy {
    forced: toml::Table,
    /// `[policy] allow_new_pairings`.
    pub allow_new_pairings: bool,
}

impl Policy {
    pub fn load() -> Self {
        Self::from_path(&policy_path())
    }

    pub fn from_path(path: &Path) -> Self {
        let mut forced: toml::Table = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| match toml::from_str(&s) {
                Ok(t) => Some(t),
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "ignoring an unreadable policy file");
                    None
                }
            })
            .unwrap_or_default();
        let rules = forced.remove("policy");
        let allow_new_pairings = rules
            .as_ref()
            .and_then(|r| r.get("allow_new_pairings"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !forced.is_empty() || rules.is_some() {
            tracing::info!(path = %path.display(), "managed settings in effect");
        }
        Self {
            forced,
            allow_new_pairings,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.forced.is_empty() && self.allow_new_pairings
    }

    /// `cfg` with every managed value forced.
    pub fn apply(&self, cfg: &Config) -> Config {
        if self.forced.is_empty() {
            return cfg.clone();
        }
        let Ok(toml::Value::Table(mut t)) = toml::Value::try_from(cfg) else {
            return cfg.clone();
        };
        fn merge(dst: &mut toml::Table, src: &toml::Table) {
            for (k, v) in src {
                match (dst.get_mut(k), v) {
                    (Some(toml::Value::Table(d)), toml::Value::Table(s)) => merge(d, s),
                    _ => {
                        dst.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        merge(&mut t, &self.forced);
        match toml::Value::Table(t).try_into::<Config>() {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(error = %e, "policy values don't fit the settings; ignored");
                cfg.clone()
            }
        }
    }

    /// Managed settings as dotted names ("clipboard.files"), for the app to show as locked.
    pub fn locked(&self) -> Vec<String> {
        fn walk(prefix: &str, t: &toml::Table, out: &mut Vec<String>) {
            for (k, v) in t {
                let name = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                match v {
                    toml::Value::Table(s) => walk(&name, s, out),
                    _ => out.push(name),
                }
            }
        }
        let mut out = Vec::new();
        walk("", &self.forced, &mut out);
        if !self.allow_new_pairings {
            out.push("policy.allow_new_pairings".into());
        }
        out
    }
}

/// Write via temp file + rename so a crash never leaves a truncated file.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

/// Application data directory (config, identity, pairings, logs):
///
/// * `$FLOWKVM_HOME` if set (tests, side-by-side development copies);
/// * Windows: `%APPDATA%\FlowKVM`;
/// * macOS: `~/Library/Application Support/FlowKVM`;
/// * Linux: `$XDG_CONFIG_HOME/flowkvm`, or `~/.config/flowkvm`.
///
/// Never relative to the working directory: apps started from Finder or a desktop launcher run
/// in `/`, which is read-only.
pub fn default_home() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(h) = env("FLOWKVM_HOME") {
        return h;
    }
    home_for(&env)
}

fn home_for(env: &dyn Fn(&str) -> Option<PathBuf>) -> PathBuf {
    #[cfg(windows)]
    if let Some(a) = env("APPDATA") {
        return a.join("FlowKVM");
    }
    #[cfg(target_os = "macos")]
    if let Some(h) = env("HOME") {
        return h
            .join("Library")
            .join("Application Support")
            .join("FlowKVM");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(x) = env("XDG_CONFIG_HOME").filter(|p| p.is_absolute()) {
            return x.join("flowkvm");
        }
        if let Some(h) = env("HOME") {
            return h.join(".config").join("flowkvm");
        }
    }
    // No usable environment: a folder in the temp directory still beats a relative path.
    let _ = env;
    std::env::temp_dir().join("FlowKVM")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_absolute_and_per_os() {
        let env = |k: &str| match k {
            "APPDATA" => Some(PathBuf::from("C:/Users/u/AppData/Roaming")),
            "HOME" => Some(PathBuf::from("/home/u")),
            _ => None,
        };
        let h = home_for(&env);
        #[cfg(windows)]
        assert_eq!(
            h,
            PathBuf::from("C:/Users/u/AppData/Roaming").join("FlowKVM")
        );
        #[cfg(target_os = "macos")]
        assert_eq!(
            h,
            PathBuf::from("/home/u/Library/Application Support/FlowKVM")
        );
        #[cfg(all(unix, not(target_os = "macos")))]
        assert_eq!(h, PathBuf::from("/home/u/.config/flowkvm"));
        assert!(home_for(&|_| None).is_absolute());
    }

    #[test]
    fn default_roundtrips_and_validates() {
        let c = Config::default();
        c.validate().unwrap();
        let s = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let c: Config =
            toml::from_str("role = \"client\"\n[network]\nhost_address = \"10.0.0.2\"\n").unwrap();
        assert_eq!(c.role, Role::Client);
        assert_eq!(c.network.host_address, "10.0.0.2");
        assert_eq!(c.network.port, DEFAULT_PORT);
    }

    #[test]
    fn validation_rejects_bad_values() {
        let mut c = Config::default();
        c.network.discovery_port = c.network.port;
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.input.emergency_hotkey = "Ctrl+Nope".into();
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.network.bind_address = "not-an-ip".into();
        assert!(c.validate().is_err());
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    #[test]
    fn policy_forces_values_and_reports_them() {
        let dir = std::env::temp_dir().join(format!("flowkvm-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("policy.toml");
        std::fs::write(
            &p,
            "[clipboard]
files = false
[app]
auto_check_updates = false
[policy]
allow_new_pairings = false
",
        )
        .unwrap();
        let pol = Policy::from_path(&p);
        let mut c = Config::default();
        c.clipboard.images = false;
        let forced = pol.apply(&c);
        assert!(!forced.clipboard.files);
        assert!(!forced.app.auto_check_updates);
        assert!(!forced.clipboard.images, "other values stay");
        assert!(!pol.allow_new_pairings);
        let mut l = pol.locked();
        l.sort();
        assert_eq!(
            l,
            [
                "app.auto_check_updates",
                "clipboard.files",
                "policy.allow_new_pairings"
            ]
        );
        assert!(Policy::from_path(&dir.join("none.toml")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Options that work across PCs, with their names in Settings. They are set on the PC that
/// shares its keyboard and mouse; the PCs it controls follow its values.
pub const SHARED_SETTINGS: [(&str, &str); 5] = [
    ("two_way", "Both keyboards and mice work both ways"),
    ("audio_follows_pointer", "Sound follows the pointer"),
    ("lock_together", "Lock together"),
    ("keep_awake_together", "Keep awake together"),
    ("rich_text", "Keep text formatting"),
];

/// Options each PC has for itself that a connected PC starts from the sharing PC's values:
/// sent when it connects and whenever they change there. Unlike [`SHARED_SETTINGS`], the
/// connected PC can still change them afterwards (until the sharing PC changes them again).
/// Network options aren't here: changing them restarts the connection.
pub const SYNCED_SETTINGS: [&str; 13] = [
    "lock_while_button_held",
    "highlight_pointer",
    "dim_other_screens",
    "find_pointer",
    "edge_hint",
    "stay_in_fullscreen",
    "accept_power_actions",
    "share_gamepads",
    "clipboard",
    "clipboard_images",
    "clipboard_files",
    "auto_check_updates",
    "minimize_to_tray",
];

impl Config {
    /// A shared or synced option's value (see [`SHARED_SETTINGS`], [`SYNCED_SETTINGS`]).
    pub fn shared_setting(&self, name: &str) -> Option<bool> {
        Some(match name {
            "two_way" => self.input.two_way,
            "audio_follows_pointer" => self.input.audio_follows_pointer,
            "lock_together" => self.input.lock_together,
            "keep_awake_together" => self.input.keep_awake_together,
            "rich_text" => self.clipboard.rich_text,
            "lock_while_button_held" => self.input.lock_while_button_held,
            "highlight_pointer" => self.input.highlight_pointer,
            "dim_other_screens" => self.input.dim_other_screens,
            "find_pointer" => self.input.find_pointer,
            "edge_hint" => self.input.edge_hint,
            "stay_in_fullscreen" => self.input.stay_in_fullscreen,
            "accept_power_actions" => self.input.accept_power_actions,
            "share_gamepads" => self.input.share_gamepads,
            "clipboard" => self.clipboard.enabled,
            "clipboard_images" => self.clipboard.images,
            "clipboard_files" => self.clipboard.files,
            "auto_check_updates" => self.app.auto_check_updates,
            "minimize_to_tray" => self.app.minimize_to_tray,
            _ => return None,
        })
    }

    /// Set a shared option; false for an unknown name.
    pub fn set_shared_setting(&mut self, name: &str, on: bool) -> bool {
        let slot = match name {
            "two_way" => &mut self.input.two_way,
            "audio_follows_pointer" => &mut self.input.audio_follows_pointer,
            "lock_together" => &mut self.input.lock_together,
            "keep_awake_together" => &mut self.input.keep_awake_together,
            "rich_text" => &mut self.clipboard.rich_text,
            "lock_while_button_held" => &mut self.input.lock_while_button_held,
            "highlight_pointer" => &mut self.input.highlight_pointer,
            "dim_other_screens" => &mut self.input.dim_other_screens,
            "find_pointer" => &mut self.input.find_pointer,
            "edge_hint" => &mut self.input.edge_hint,
            "stay_in_fullscreen" => &mut self.input.stay_in_fullscreen,
            "accept_power_actions" => &mut self.input.accept_power_actions,
            "share_gamepads" => &mut self.input.share_gamepads,
            "clipboard" => &mut self.clipboard.enabled,
            "clipboard_images" => &mut self.clipboard.images,
            "clipboard_files" => &mut self.clipboard.files,
            "auto_check_updates" => &mut self.app.auto_check_updates,
            "minimize_to_tray" => &mut self.app.minimize_to_tray,
            _ => return false,
        };
        *slot = on;
        true
    }
}

/// What pushing into each screen corner does: "" (nothing), "next_pc", "stay" or "lock".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotCorners {
    pub top_left: String,
    pub top_right: String,
    pub bottom_left: String,
    pub bottom_right: String,
}
