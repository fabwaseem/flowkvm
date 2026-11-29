// Plain-language descriptions of engine state, shared by the shell, Home and Devices.
import type { DeviceKind, NearbyView, StatusSnapshot } from "./api";

export type Tone = "success" | "warning" | "danger" | "neutral";

export interface MyDevice {
  machine_id: string;
  name: string;
  device: DeviceKind;
  /** "controls": that PC's keyboard and mouse drive this one; "controlled": the reverse. */
  relation: "controls" | "controlled";
  connected: boolean;
  online: boolean;
  rtt_us: number | null;
  address: string | null;
  version: string | null;
  connected_secs: number | null;
  fingerprint: string;
  paired_at: number;
  nearby: NearbyView | null;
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
        rtt_us: sess && sess.rtt.samples > 0 ? sess.rtt.p50_us : null,
        address: sess?.peer_address.replace(/:\d+$/, "") ?? n?.address ?? null,
        version: sess?.peer_version ?? null,
        connected_secs: sess?.connected_secs ?? null,
        fingerprint: p.fingerprint,
        paired_at: p.paired_at,
        nearby: n,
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
