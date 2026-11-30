import { ArrowDataTransferHorizontalIcon, ArrowRight01Icon, Copy01Icon, Mouse01Icon, PlusSignIcon, Wifi01Icon } from "@hugeicons/core-free-icons";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { useAddPc } from "@/components/AddPc";
import { NearbyList } from "@/components/NearbyList";
import { PermissionsCard } from "@/components/Permissions";
import { Button, Dot, Ico, SectionTitle, SettingsCard, Stack, Toggle } from "@/components/ui/fluent";
import type { View } from "@/App";
import { api, errorText, type DeviceKind, type StatusSnapshot } from "@/lib/api";
import { availableDevices, deviceState, deviceStatusText, headline, myDevices, swapLabel, type MyDevice } from "@/lib/describe";
import { useConfig, type Push } from "@/lib/hooks";
import { cn, fmtUs } from "@/lib/utils";

export function Home({
  status,
  refresh,
  push,
  onNavigate,
}: {
  status: StatusSnapshot;
  refresh: () => void;
  push: Push;
  onNavigate: (v: View) => void;
}) {
  const devices = myDevices(status);
  const addPc = useAddPc();
  const available = availableDevices(status);
  const { cfg, update } = useConfig(push, refresh);
  const h = headline(status);
  const isHost = status.role === "host";

  const setSharing = async (on: boolean) => {
    try {
      await api.setSharing(on);
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };

  return (
    <div className="space-y-1">
      <Stage
        status={status}
        devices={devices}
        onAdd={() => (available.length ? document.getElementById("available")?.scrollIntoView({ behavior: "smooth" }) : addPc.open())}
      />

      <div className="flex items-center gap-4 px-1 pt-4 pb-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2.5 text-subtitle">
            <Dot tone={h.tone} pulse={h.tone === "warning"} className="h-2.5 w-2.5" />
            {h.title}
          </div>
          <div className="mt-0.5 text-body text-fg-2 selectable">{h.detail}</div>
        </div>
        {status.role === "client" && status.peers.length > 0 && (
          status.state === "disconnected" ? (
            <Button variant="accent" onClick={() => api.reconnect().then(refresh)}>
              Reconnect
            </Button>
          ) : (
            <Button onClick={() => api.disconnect().then(refresh)}>Disconnect</Button>
          )
        )}
      </div>

      <PermissionsCard />

      <SectionTitle>Quick settings</SectionTitle>
      <div className="grid grid-cols-2 gap-1">
        {isHost && (
          <SettingsCard icon={Mouse01Icon} title="Share keyboard and mouse" description="Move the pointer off the screen edge to control other PCs">
            <Toggle checked={status.sharing_enabled} onChange={setSharing} label="Share keyboard and mouse" />
          </SettingsCard>
        )}
        <SettingsCard icon={Copy01Icon} title="Shared clipboard" description="Copy text, pictures and files on one PC, paste on the other">
          {cfg && <Toggle checked={cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.enabled = v))} label="Shared clipboard" />}
        </SettingsCard>
        <SettingsCard
          icon={Wifi01Icon}
          title="Wi-Fi low latency"
          description={status.wifi_low_latency.length ? `Active on ${status.wifi_low_latency.join(", ")}` : "Avoids lag spikes on Wi-Fi while connected"}
        >
          {cfg && <Toggle checked={cfg.network.wifi_low_latency} onChange={(v) => update((c) => (c.network.wifi_low_latency = v))} label="Wi-Fi low latency" />}
        </SettingsCard>
        {!isHost && (
          <SettingsCard icon={Mouse01Icon} title="Screen layout" description="Where this PC sits is set on the PC that shares its keyboard" onClick={() => onNavigate("layout")}>
            <Ico icon={ArrowRight01Icon} size={16} className="text-fg-2" />
          </SettingsCard>
        )}
      </div>

      {devices.length > 0 && (
        <>
          <SectionTitle action={<Button variant="subtle" size="compact" onClick={() => onNavigate("devices")}>Manage</Button>}>Your PCs</SectionTitle>
          <Stack>
            {devices.map((d) => (
              <DeviceRow key={d.machine_id} d={d} push={push} refresh={refresh} />
            ))}
          </Stack>
        </>
      )}

      <div id="available">
        <SectionTitle>{devices.length ? "Other PCs on your network" : "Connect a PC"}</SectionTitle>
        <NearbyList status={status} devices={available} emptyHint={devices.length > 0} />
      </div>
    </div>
  );
}

function DeviceRow({ d, push, refresh }: { d: MyDevice; push: Push; refresh: () => void }) {
  const st = deviceState(d);
  const swap = async () => {
    try {
      await api.reverseConnection();
      push("info", "Swapping… both PCs reconnect in a moment.");
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  return (
    <SettingsCard
      icon={<DeviceGlyph kind={d.device} size={22} active={d.connected} offline={!d.online} />}
      title={d.name}
      description={
        d.connected
          ? d.relation === "controlled"
            ? "Connected · uses this PC's keyboard and mouse"
            : "Connected · its keyboard and mouse control this PC"
          : d.disconnected
            ? "Disconnected · reconnect from either PC's Devices page"
            : d.online
              ? "Online · connecting…"
              : "Offline · connects automatically when FlowKVM opens there"
      }
    >
      {d.connected && d.can_swap && (
        <Button size="compact" onClick={swap} title={swapLabel(d)}>
          <Ico icon={ArrowDataTransferHorizontalIcon} size={16} /> Swap
        </Button>
      )}
      {d.wakeable && (
        <Button
          size="compact"
          onClick={() =>
            api
              .wakePc(d.machine_id)
              .then(() => push("info", `Wake-up sent to ${d.name}.`))
              .catch((e) => push("error", errorText(e)))
          }
        >
          Wake
        </Button>
      )}
      {d.status?.battery != null && (
        <span className="text-caption text-fg-2 tabular" title={deviceStatusText(d.status).join(" · ")}>
          Battery {d.status.battery}%{d.status.charging ? " ↑" : ""}
        </span>
      )}
      {d.status?.wifi != null && (
        <span className="text-caption text-fg-2 tabular" title="Wi-Fi signal">
          Wi-Fi {d.status.wifi}%
        </span>
      )}
      {d.connected && d.rtt_us !== null && (
        <span className="text-caption text-fg-2 tabular" title="Network round trip (median)">
          {fmtUs(d.rtt_us)}
        </span>
      )}
      <Dot tone={st.tone} pulse={st.pulse} />
    </SettingsCard>
  );
}

/* ───────────────────────────── Stage ───────────────────────────── */

interface Node {
  key: string;
  name: string;
  kind: DeviceKind;
  you: boolean;
  active: boolean;
  online: boolean;
}

/** Live picture of the setup: which PC's keyboard drives which, and where the pointer is. */
function Stage({ status, devices, onAdd }: { status: StatusSnapshot; devices: MyDevice[]; onAdd: () => void }) {
  const me: Node = {
    key: "me",
    name: status.machine_name,
    kind: status.device,
    you: true,
    active: status.role === "host" ? status.control_is_local : false,
    online: true,
  };
  const others: (Node & { d: MyDevice })[] = devices.slice(0, 3).map((d) => ({
    key: d.machine_id,
    name: d.name,
    kind: d.device,
    you: false,
    active: status.role === "host" ? !status.control_is_local && status.control_owner === d.name : d.connected,
    online: d.online,
    d,
  }));
  // Input flows left → right: the PC with the keyboard first.
  const sources = others.filter((o) => o.d.relation === "controls");
  const targets = others.filter((o) => o.d.relation === "controlled");
  const left = sources.length ? sources : [me];
  const right = sources.length ? [me, ...targets] : targets;

  return (
    <div
      className="surface-card relative flex min-h-[248px] items-center justify-center gap-2 overflow-hidden px-8 py-8"
      style={{
        backgroundImage: "radial-gradient(circle at 50% 120%, var(--accent-soft), transparent 60%), radial-gradient(var(--canvas-dot) 1px, transparent 1px)",
        backgroundSize: "100% 100%, 18px 18px",
      }}
    >
      <Column nodes={left} />
      {right.length > 0 ? (
        <>
          <Link connected={others.some((o) => o.d.connected)} rtt={others.find((o) => o.d.connected)?.d.rtt_us ?? null} />
          <Column nodes={right} />
        </>
      ) : (
        <>
          <Link connected={false} rtt={null} ghost />
          <button
            onClick={onAdd}
            className="group flex w-[180px] flex-col items-center gap-2 rounded-[var(--radius-card)] py-2 text-fg-2 transition-colors hover:text-fg"
          >
            <div className="flex h-[103px] w-[120px] items-center justify-center rounded-[var(--radius-card)] border-2 border-dashed border-control-strong/60 transition-colors group-hover:border-accent-text">
              <Ico icon={PlusSignIcon} size={28} />
            </div>
            <span className="text-body-strong">Connect a PC</span>
          </button>
        </>
      )}
    </div>
  );
}

function Column({ nodes }: { nodes: Node[] }) {
  return (
    <div className="flex flex-col gap-4">
      {nodes.map((n) => (
        <div key={n.key} className="flex w-[180px] flex-col items-center gap-1.5">
          <DeviceGlyph kind={n.kind} size={nodes.length > 1 ? 88 : 120} active={n.active} offline={!n.online} />
          <div className="max-w-full truncate text-body-strong">{n.name}</div>
          <div className="-mt-1.5 text-caption text-fg-3">{n.you ? "This PC" : n.online ? (n.kind === "laptop" ? "Laptop" : "Desktop") : "Offline"}</div>
        </div>
      ))}
    </div>
  );
}

function Link({ connected, rtt, ghost }: { connected: boolean; rtt: number | null; ghost?: boolean }) {
  return (
    <div className={cn("mb-10 flex w-[150px] flex-col items-center gap-1.5", connected ? "text-accent-text" : "text-fg-3")}>
      <span className="h-4 text-caption font-semibold tabular">{connected && rtt !== null ? fmtUs(rtt) : ""}</span>
      <svg width="150" height="12" viewBox="0 0 150 12" className="overflow-visible">
        <line
          x1="4"
          y1="6"
          x2="140"
          y2="6"
          stroke="currentColor"
          strokeWidth={connected ? 2.5 : 2}
          strokeLinecap="round"
          strokeDasharray={connected ? "12 12" : "3 7"}
          opacity={ghost ? 0.5 : 1}
          style={connected ? { animation: "fk-dash 0.6s linear infinite" } : undefined}
        />
        {!ghost && <path d="M138 1.5 L145 6 L138 10.5" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />}
      </svg>
      <span className="h-4 text-caption">{connected ? "Connected" : ghost ? "" : "Waiting"}</span>
    </div>
  );
}
