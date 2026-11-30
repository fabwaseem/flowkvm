// Plain-language descriptions of engine state, shared by the shell, Home and Devices.
import type { DeviceKind, DeviceStatus, NearbyView, StatusSnapshot } from "./api";

export type Tone = "success" | "warning" | "danger" | "neutral";

export interface MyDevice {
  machine_id: string;
  name: string;
  device: DeviceKind;
  /** "controls": that PC's keyboard and mouse drive this one; "controlled": the reverse. */
  relation: "controls" | "controlled";
  connected: boolean;
  online: boolean;
  /** The connection was ended on purpose (on either PC); it won't reconnect by itself. */
  disconnected: boolean;
  /** Can swap who controls whom in one click. */
  can_swap: boolean;
  rtt_us: number | null;
  address: string | null;
  version: string | null;
  connected_secs: number | null;
  fingerprint: string;
  paired_at: number;
  nearby: NearbyView | null;
  /** Battery and Wi-Fi signal it reported (0.7+). */
  status: DeviceStatus | null;
  /** Its number for the PC-switch shortcuts (1-based), when it can be switched to. */
  switch_number: number | null;
  /** Can be woken from sleep (Wake-on-LAN). */
  wakeable: boolean;
}

/** "Battery 76% · charging", "Wi-Fi 80%": what a PC reported about itself. */
export function deviceStatusText(d: DeviceStatus | null): string[] {
  if (!d) return [];
  const out: string[] = [];
  if (d.battery !== null) out.push(`Battery ${d.battery}%${d.charging ? " · charging" : ""}`);
  if (d.wifi !== null) out.push(`Wi-Fi signal ${d.wifi}%`);
  return out;
}

/** Paired PCs merged with what discovery and live sessions know about them. */
export function myDevices(s: StatusSnapshot): MyDevice[] {
  return s.peers
    .map((p) => {
      const n = s.nearby.find((x) => x.machine_id === p.machine_id) ?? null;
      const sess = s.sessions.find((x) => x.machine_id === p.machine_id) ?? null;
      return {
        machine_id: p.machine_id,
        name: sess?.name || n?.name || p.name,
        device: n?.device ?? "desktop",
        relation: p.role === "host" ? "controls" : "controlled",
        connected: !!sess,
        online: !!sess || !!n?.online,
        disconnected: !sess && s.disconnected_peers.includes(p.machine_id),
        can_swap: !!sess?.can_swap && s.sessions.length === 1,
        rtt_us: sess && sess.rtt.samples > 0 ? sess.rtt.p50_us : null,
        address: sess?.peer_address.replace(/:\d+$/, "") ?? n?.address ?? null,
        version: sess?.peer_version ?? null,
        connected_secs: sess?.connected_secs ?? null,
        fingerprint: p.fingerprint,
        paired_at: p.paired_at,
        nearby: n,
        status: sess?.device ?? null,
        switch_number: s.switch_order.indexOf(p.machine_id) >= 0 ? s.switch_order.indexOf(p.machine_id) + 1 : null,
        wakeable: !sess && !n?.online && s.wakeable.includes(p.machine_id),
      } satisfies MyDevice;
    })
    .sort((a, b) => Number(b.connected) - Number(a.connected) || a.name.localeCompare(b.name));
}

/** PCs on the network that are not paired with this one. */
export function availableDevices(s: StatusSnapshot): NearbyView[] {
  return s.nearby.filter((n) => !n.paired && n.online);
}

export function headline(s: StatusSnapshot): { title: string; detail: string; tone: Tone } {
  const names = s.sessions.map((x) => x.name);
  const list = names.length > 2 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names.join(" and ");
  if (s.role === "client") {
    if (s.state === "connected" && names.length)
      return { title: `Controlled by ${names[0]}`, detail: `${names[0]}'s keyboard and mouse work on this PC.`, tone: "success" };
    if (s.state === "reconnecting") return { title: "Reconnecting…", detail: s.last_error ?? s.detail, tone: "warning" };
    if (s.state === "pairing") return { title: "Connecting…", detail: "Checking the code.", tone: "warning" };
    if (s.state === "error") return { title: "Connection problem", detail: s.last_error ?? s.detail, tone: "danger" };
    if (s.state === "disconnected" && s.peers.length) return { title: "Disconnected", detail: "Reconnect to use the other PC's keyboard and mouse.", tone: "neutral" };
    if (s.peers.length) return { title: "Looking for your PC…", detail: "Waiting for the paired PC to come online.", tone: "warning" };
    return { title: "Not connected", detail: "Connect another PC to share a keyboard and mouse.", tone: "neutral" };
  }
  if (names.length) {
    if (!s.sharing_enabled) return { title: "Sharing paused", detail: `Connected to ${list}. Turn sharing on to move the pointer across.`, tone: "warning" };
    if (!s.control_is_local) return { title: `Controlling ${s.control_owner}`, detail: `Move the pointer back across the edge to return to this PC.`, tone: "success" };
    return { title: `Sharing with ${list}`, detail: "Move the pointer off the screen edge to cross over.", tone: "success" };
  }
  if (s.peers.length) return { title: "Waiting for your PCs", detail: "They connect automatically when FlowKVM is open on them.", tone: "warning" };
  return { title: "Not connected", detail: "Connect another PC to share this keyboard and mouse.", tone: "neutral" };
}

export function deviceLabel(d: DeviceKind) {
  return d === "laptop" ? "Laptop" : "Desktop";
}

export function relationText(d: MyDevice) {
  return d.relation === "controlled" ? "Uses this PC's keyboard and mouse" : "Its keyboard and mouse control this PC";
}

/** Short connection state for a paired PC. */
export function deviceState(d: MyDevice): { text: string; tone: Tone; pulse: boolean } {
  if (d.connected) return { text: "Connected", tone: "success", pulse: false };
  if (d.disconnected) return { text: "Disconnected", tone: "neutral", pulse: false };
  if (d.online) return { text: "Connecting…", tone: "warning", pulse: true };
  return { text: "Offline", tone: "neutral", pulse: false };
}

/** Label of the one-click reverse action for a connected PC. */
export function swapLabel(d: MyDevice) {
  return d.relation === "controlled" ? `Use ${d.name}'s keyboard and mouse instead` : "Use this PC's keyboard and mouse instead";
}
