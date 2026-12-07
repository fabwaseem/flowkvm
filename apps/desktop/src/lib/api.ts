// Typed bridge to the Rust engine. Shapes mirror the serde structs in crates/core.
import { invoke } from "@tauri-apps/api/core";

export type Role = "host" | "client";
export type ConnState =
  | "disconnected"
  | "discovering"
  | "pairing"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "error";
export type Side = "left" | "right" | "top" | "bottom";

export interface Percentiles {
  samples: number;
  total: number;
  p50_us: number;
  p95_us: number;
  p99_us: number;
  max_us: number;
  mean_us: number;
}

export interface ClientStats {
  injected: number;
  rejected_dup: number;
  rejected_session: number;
  inject_p50_us: number;
  inject_p95_us: number;
  inject_p99_us: number;
  held_keys: number;
  held_buttons: number;
}

export interface MonitorInfo {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  dpi: number;
  primary: boolean;
}

export interface SessionView {
  machine_id: string;
  name: string;
  peer_address: string;
  local_address: string;
  connected_secs: number;
  peer_version: string;
  rtt: Percentiles;
  client_stats: ClientStats;
  /** Reported by peers on 0.4+; "unknown" for older ones. */
  peer_os: PeerOs;
  /** Why the peer can't do something (e.g. a missing macOS permission). */
  peer_detail: string;
  /** Can swap host and client with this PC in one click (0.5+). */
  can_swap: boolean;
  /** Battery and Wi-Fi signal the peer reported (0.7+). */
  device: DeviceStatus | null;
}

/** Battery (0-100, null without one) and Wi-Fi signal (0-100, null when not on Wi-Fi). */
export interface DeviceStatus {
  battery: number | null;
  charging: boolean;
  wifi: number | null;
  /** Seconds since its keyboard or mouse was last used. */
  idle_s: number | null;
}

export type PeerOs = "unknown" | "windows" | "macos" | "linux";

/** Something the OS must allow (macOS privacy settings, Linux uinput). */
export interface PermissionItem {
  id: string;
  title: string;
  description: string;
  granted: boolean;
  /** Button label that opens the right settings page, if there is one. */
  action: string | null;
}

export type DeviceKind = "desktop" | "laptop";
export type InviteKind = "offer" | "request" | "decline";

/** Another FlowKVM PC on the network. */
export interface NearbyView {
  machine_id: string;
  name: string;
  address: string;
  fingerprint: string;
  role: Role;
  device: DeviceKind;
  sessions: number;
  online: boolean;
  seen_secs_ago: number;
  paired: boolean;
  connected: boolean;
  legacy: boolean;
}

/** A PC asking to connect with this one. */
export interface InviteView {
  machine_id: string;
  name: string;
  device: DeviceKind;
  kind: InviteKind;
  nonce: number;
  answers_ours: boolean;
  /** Six digits also shown on the other PC. */
  security: string;
}

export interface OutgoingView {
  machine_id: string;
  name: string;
  kind: InviteKind;
  expires_in_secs: number;
  security: string;
}

export interface PeerView {
  machine_id: string;
  name: string;
  role: Role;
  fingerprint: string;
  paired_at: number;
}

export interface PairingView {
  code: string;
  expires_in_secs: number;
}

export interface InterfaceInfo {
  name: string;
  ip: string;
  broadcast: string | null;
  prefix_len: number;
}

export interface StatusSnapshot {
  app_version: string;
  machine_name: string;
  machine_id: string;
  os: string;
  elevated: boolean;
  fingerprint: string;
  role: Role;
  state: ConnState;
  detail: string;
  last_error: string | null;
  listen_address: string;
  sharing_enabled: boolean;
  control_owner: string;
  control_is_local: boolean;
  peers: PeerView[];
  sessions: SessionView[];
  device: DeviceKind;
  nearby: NearbyView[];
  invites: InviteView[];
  outgoing: OutgoingView | null;
  pairing: PairingView | null;
  pairing_in_progress: boolean;
  uptime_secs: number;
  local_monitors: MonitorInfo[];
  interfaces: InterfaceInfo[];
  emergency_hotkey: string;
  config_dir: string;
  wifi_low_latency: string[];
  transfers: TransferView[];
  transfer_links: number;
  received_dir: string;
  /** Paired PCs whose connection was ended on purpose and that are not back yet. */
  disconnected_peers: string[];
  /** "Stay on this PC": edges don't switch PCs. */
  stay: boolean;
  /** "Type on all PCs" is on. */
  broadcast: boolean;
  /** Microphone sharing: the microphone apps here choose (null: no virtual cable installed). */
  virtual_mic: string | null;
  /** Camera sharing: the camera apps here choose (null: no virtual camera installed). */
  virtual_cam: string | null;
  /** A full-screen app keeps the pointer on this PC right now. */
  auto_stay: boolean;
  /** PCs in hotkey order (1, 2, …): ids, "" for this PC. Only on the PC that shares. */
  switch_order: string[];
  /** Paired PCs that can be woken from sleep. */
  wakeable: string[];
  /** Settings an administrator manages ("clipboard.files", …). */
  managed: string[];
  local_device: DeviceStatus;
}

/** A picture or set of files moving between PCs (crates/core/src/transfer.rs). */
export interface TransferView {
  key: string;
  direction: "send" | "receive";
  peer: string;
  kind: "image" | "files";
  label: string;
  done: number;
  total: number;
  state: "active" | "done" | "cancelled" | "failed";
  error: string | null;
  ended_secs_ago: number | null;
  /** Fetched when pasted: the data went where it was pasted. */
  on_paste: boolean;
  saved: string | null;
}

export interface HookStats {
  mouse_events: number;
  key_events: number;
  injected_ignored: number;
  reinstalls: number;
  handler_panics: number;
  max_callback_us: number;
}

export interface DiagnosticsSnapshot {
  backend: string;
  capture_to_send: Percentiles;
  route_decision: Percentiles;
  network_rtt: Percentiles;
  receive_to_inject: { p50_us: number; p95_us: number; p99_us: number };
  estimated_end_to_end_p50_us: number | null;
  estimated_end_to_end_p95_us: number | null;
  frames_sent: number;
  frames_received: number;
  bytes_sent: number;
  events_forwarded: number;
  events_per_sec: number;
  dropped_moves: number;
  overflow_aborts: number;
  switches: number;
  emergencies: number;
  stale_frames: number;
  reconnects: number;
  reconnect_ms: Percentiles;
  handshake_failures: number;
  session_timeouts: number;
  injected: number;
  rejected_duplicates: number;
  rejected_stale_session: number;
  sequence_gaps: number;
  watchdog_releases: number;
  inject_failures: number;
  held_keys: number;
  held_buttons: number;
  clipboard_sent: number;
  two_way_keys_sent: number;
  two_way_mouse_sent: number;
  two_way_keys_played: number;
  two_way_mouse_played: number;
  clipboard_received: number;
  hook: HookStats | null;
  cpu_percent: number;
  working_set_mb: number;
  private_mb: number;
  input_devices: { kind: string; name: string }[];
}

export interface Config {
  role: Role;
  machine_name: string;
  network: {
    port: number;
    discovery_port: number;
    bind_address: string;
    host_address: string;
    discovery: boolean;
    auto_reconnect: boolean;
    heartbeat_ms: number;
    session_timeout_ms: number;
    watchdog_ms: number;
    wifi_low_latency: boolean;
  };
  input: {
    sharing_enabled: boolean;
    emergency_hotkey: string;
    corner_dead_zone_px: number;
    adjacency_tolerance_px: number;
    switch_cooldown_ms: number;
    lock_while_button_held: boolean;
    mouse_mode: "absolute" | "relative";
    ctrl_cmd_swap: "auto" | "always" | "never";
    highlight_pointer: boolean;
    dim_other_screens: boolean;
    find_pointer: boolean;
    stay_apps: string[];
    broadcast_hotkey: string;
    hot_corners: { top_left: string; top_right: string; bottom_left: string; bottom_right: string };
    accept_power_actions: boolean;
    /** Use this paired PC's microphone here (machine id; empty: off). */
    mic_from: string;
    /** Use this paired PC's camera here (machine id; empty: off). */
    cam_from: string;
    edge_hint: boolean;
    switch_modifiers: string;
    stay_hotkey: string;
    stay_in_fullscreen: boolean;
    edge: EdgeConfig;
    per_pc: PcSettings[];
    lock_together: boolean;
    keep_awake_together: boolean;
    screens_off_together: boolean;
    share_gamepads: boolean;
    audio_follows_pointer: boolean;
    two_way: boolean;
  };
  clipboard: {
    enabled: boolean;
    max_bytes: number;
    debounce_ms: number;
    images: boolean;
    files: boolean;
    max_transfer_mb: number;
    save_to: string;
    rich_text: boolean;
  };
  app: {
    start_with_windows: boolean;
    minimize_to_tray: boolean;
    log_level: string;
    auto_check_updates: boolean;
    share_notifications: boolean;
    send_to_menu: boolean;
    language: string;
    phone_remote: boolean;
    phone_port: number;
    sync_shared_settings: boolean;
  };
  layout: {
    machines: { machine_id: string; x: number; y: number; monitors: MonitorInfo[] }[];
    disabled_edges: DisabledEdge[];
    cross_gaps: boolean;
  };
  profiles: { auto: boolean; list: { name: string; network: string }[] };
}

export type EdgeMode = "instant" | "push" | "dwell" | "modifier";

export interface EdgeConfig {
  mode: EdgeMode;
  push_px: number;
  dwell_ms: number;
  modifier: "ctrl" | "alt" | "shift" | "win";
}

export interface PcSettings {
  machine_id: string;
  /** Its own edge rule; absent = the general one. */
  edge?: EdgeConfig | null;
  pointer_speed: number;
  scroll_speed: number;
  invert_scroll: boolean;
  /** Keys typed as other keys on that PC. */
  key_map?: { from: string; to: string }[];
}

export interface DisabledEdge {
  machine_id: string;
  monitor_id: string;
  side: Side;
}

export interface WorldRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface LayoutMachine {
  id: string;
  name: string;
  is_host: boolean;
  connected: boolean;
  /** World position of the machine's own origin. */
  x: number;
  y: number;
  monitors: MonitorInfo[];
  /** Each monitor's rectangle in the shared arrangement (same order as `monitors`). */
  world: WorldRect[];
  os: "windows" | "macos" | "linux" | null;
}

export interface ScreenPlacement {
  monitor_id: string;
  x: number;
  y: number;
}

/** "Add a PC" download server (src-tauri/src/share.rs). */
export interface ShareState {
  active: boolean;
  preparing: boolean;
  port: number;
  urls: string[];
  version: string;
  size: number;
  error: string | null;
  downloads: { ip: string; started: number; sent: number; done: boolean }[];
}

export type UpdatePhase = "idle" | "checking" | "up_to_date" | "downloading" | "ready" | "installing" | "error" | "managed";

/** Background updater state (apps/desktop/src-tauri/src/updates.rs). */
export interface UpdateState {
  phase: UpdatePhase;
  current_version: string;
  version: string | null;
  notes: string | null;
  date: string | null;
  downloaded: number;
  total: number | null;
  last_checked: number | null;
  error: string | null;
  /** Package manager that owns this install ("Scoop"): FlowKVM only reports updates. */
  managed_by: string | null;
}

export type EngineEvent =
  | { type: "status" }
  | { type: "control_changed"; owner: string; reason: string }
  | { type: "paired"; name: string }
  | { type: "invite"; name: string; kind: InviteKind }
  | { type: "declined"; name: string }
  | { type: "error"; message: string }
  | { type: "notice"; message: string }
  | { type: "config_changed" };

export const api = {
  status: () => invoke<StatusSnapshot>("get_status"),
  transfers: () => invoke<TransferView[]>("get_transfers"),
  cancelTransfer: (key: string) => invoke<void>("cancel_transfer", { key }),
  diagnostics: () => invoke<DiagnosticsSnapshot>("get_diagnostics"),
  config: () => invoke<Config>("get_config"),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  setSharing: (enabled: boolean) => invoke<void>("set_sharing", { enabled }),
  startPairing: () => invoke<PairingView>("start_pairing"),
  cancelPairing: () => invoke<void>("cancel_pairing"),
  pairWith: (code: string, target: string | null) => invoke<void>("pair_with", { code, target }),
  connectDevice: (machineId: string, shareFromHere: boolean) =>
    invoke<void>("connect_device", { machineId, shareFromHere }),
  cancelConnect: () => invoke<void>("cancel_connect"),
  acceptInvite: (machineId: string) => invoke<void>("accept_invite", { machineId }),
  declineInvite: (machineId: string) => invoke<void>("decline_invite", { machineId }),
  uiInfo: () => invoke<{ mica: boolean; os: PeerOs }>("ui_info"),
  permissions: () => invoke<PermissionItem[]>("get_permissions"),
  requestPermissions: () => invoke<void>("request_permissions"),
  resetPermissions: () => invoke<void>("reset_permissions"),
  openPermissionSettings: (id: string) => invoke<boolean>("open_permission_settings", { id }),
  unpair: (machineId: string) => invoke<void>("unpair", { machineId }),
  disconnect: () => invoke<void>("disconnect"),
  reverseConnection: () => invoke<void>("reverse_connection"),
  reconnect: () => invoke<void>("reconnect"),
  emergencyRelease: () => invoke<void>("emergency_release"),
  layout: () => invoke<{ machines: LayoutMachine[]; disabled_edges: DisabledEdge[]; cross_gaps: boolean }>("get_layout"),
  saveLayout: (
    placements: { id: string; x: number; y: number; screens: ScreenPlacement[] }[],
    disabledEdges: DisabledEdge[],
    crossGaps: boolean,
  ) => invoke<void>("save_layout", { placements, disabledEdges, crossGaps }),
  openConfigDir: () => invoke<void>("open_config_dir"),
  openReceivedDir: () => invoke<void>("open_received_dir"),
  showReceived: (path: string) => invoke<void>("show_received", { path }),
  shareStart: () => invoke<ShareState>("share_start"),
  shareStop: () => invoke<void>("share_stop"),
  shareState: () => invoke<ShareState>("get_share_state"),
  updateState: () => invoke<UpdateState>("get_update_state"),
  checkUpdate: () => invoke<UpdateState>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  appVersion: () => invoke<string>("app_version"),
  setStay: (on: boolean) => invoke<void>("set_stay", { on }),
  switchTo: (machineId: string) => invoke<void>("switch_to", { machineId }),
  wakePc: (machineId: string) => invoke<void>("wake_pc", { machineId }),
  diagnosticsBundle: () => invoke<string>("diagnostics_bundle"),
  powerAll: (action: PowerAction) => invoke<void>("power_all", { action }),
  setBroadcast: (on: boolean) => invoke<void>("set_broadcast", { on }),
  clipboardHistory: () => invoke<ClipEntry[]>("clipboard_history"),
  copyFromHistory: (index: number) => invoke<boolean>("copy_from_history", { index }),
  clearClipboardHistory: () => invoke<void>("clear_clipboard_history"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  fullscreenHelperState: () => invoke<[boolean, boolean, boolean]>("fullscreen_helper_state"),
  setupFullscreenHelper: () => invoke<string>("setup_fullscreen_helper"),
  secureDesktopStatus: () => invoke<[boolean, boolean]>("secure_desktop_status"),
  setSecureDesktop: (on: boolean) => invoke<[boolean, boolean]>("set_secure_desktop", { on }),
  pickFolder: () => invoke<string | null>("pick_folder"),
  saveProfile: (name: string) => invoke<void>("save_profile", { name }),
  deleteProfile: (name: string) => invoke<void>("delete_profile", { name }),
  applyProfile: (name: string) => invoke<void>("apply_profile", { name }),
  currentNetwork: () => invoke<string>("current_network"),
  phoneInfo: () => invoke<[string[], { id: string; name: string }[]]>("phone_info"),
  phoneDecide: (id: string, accept: boolean) => invoke<void>("phone_decide", { id, accept }),
  phoneForget: (id: string) => invoke<void>("phone_forget", { id }),
  phoneDevices: () => invoke<PhoneDevice[]>("phone_devices"),
  sendFilesToPhone: (id: string) => invoke<number>("send_files_to_phone", { id }),
  qrSvg: (text: string) => invoke<string>("qr_svg", { text }),
  gamepadInfo: () => invoke<[boolean, number]>("gamepad_info"),
  setupGamepads: () => invoke<void>("setup_gamepads"),
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

export type PowerAction = "sleep" | "restart" | "shut_down";

export interface ClipEntry {
  text: string;
  /** The PC it was copied on. */
  from: string;
  secs_ago: number;
}

/** A phone allowed to connect, under Devices. */
export interface PhoneDevice {
  id: string;
  name: string;
  connected: boolean;
}
