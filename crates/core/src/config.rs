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
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_bytes: 256 * 1024,
            debounce_ms: 150,
            images: true,
            files: true,
            max_transfer_mb: 1024,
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
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            minimize_to_tray: true,
            log_level: "info".into(),
            auto_check_updates: true,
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
        Ok(())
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
