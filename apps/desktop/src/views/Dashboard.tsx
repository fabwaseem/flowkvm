import { ComputerIcon, LaptopIcon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { stateLabel } from "@/components/status";
import { Button } from "@/components/ui/button";
import { Badge, Card, CardBody, CardHeader, Metric, Row } from "@/components/ui/primitives";
import { api, type DiagnosticsSnapshot, type StatusSnapshot } from "@/lib/api";
import { usePoll } from "@/lib/hooks";
import { cn, fmtCount, fmtDuration, fmtUs } from "@/lib/utils";

type Nav = (v: "devices" | "arrangement" | "diagnostics") => void;

function ControlCard({ status }: { status: StatusSnapshot }) {
  const isHost = status.role === "host";
  const remote = status.sessions[0];
  const local = status.control_is_local;
  const machines = isHost
    ? [
        { name: status.machine_name, icon: ComputerIcon, active: local, you: true },
        ...status.sessions.map((s) => ({
          name: s.name,
          icon: LaptopIcon,
          active: !local && s.name === status.control_owner,
          you: false,
        })),
      ]
    : [
        { name: remote?.name ?? "Host", icon: ComputerIcon, active: false, you: false },
        { name: status.machine_name, icon: LaptopIcon, active: !!remote, you: true },
      ];
  return (
    <Card className="col-span-2">
      <CardHeader
        title="Control"
        description={
          isHost
            ? "Move the pointer across a linked screen edge to switch machines."
            : "This laptop receives input from the host while the pointer is on its screens."
        }
        action={
          <Badge tone={status.sharing_enabled || !isHost ? "lime" : "warn"}>
            {isHost ? (status.sharing_enabled ? "Sharing on" : "Sharing paused") : "Receiver"}
          </Badge>
        }
      />
      <CardBody>
        <div className="flex items-stretch gap-3">
          {machines.map((m, i) => (
            <div
              key={i}
              className={cn(
                "flex min-w-0 flex-1 items-center gap-3 rounded-md border px-3.5 py-3 transition-colors",
                m.active ? "border-lime/60 bg-lime/[0.06]" : "border-border-strong bg-background",
              )}
            >
              <HugeiconsIcon
                icon={m.icon}
                size={26}
                strokeWidth={1.4}
                className={m.active ? "text-lime" : "text-muted-foreground"}
              />
              <div className="min-w-0">
                <div className="truncate font-medium">{m.name}</div>
                <div className="text-xs text-muted-foreground">
                  {m.you ? "This PC" : "Remote"} · {m.active ? "has control" : "idle"}
                </div>
              </div>
            </div>
          ))}
          {isHost && status.sessions.length === 0 && (
            <div className="flex flex-1 items-center justify-center rounded-md border border-dashed border-border-strong px-3 text-xs text-muted-foreground">
              No client connected
            </div>
          )}
        </div>
        <p className="mt-3 text-xs text-muted-foreground">
          Emergency: press <span className="font-mono text-foreground">{status.emergency_hotkey}</span> at any
          time to take back local control and release every remote key.
        </p>
      </CardBody>
    </Card>
  );
}

function LatencyCard({ d }: { d: DiagnosticsSnapshot | null }) {
  return (
    <Card>
      <CardHeader title="Latency" description="Rolling window, live sessions only" />
      <CardBody className="grid grid-cols-2 gap-x-4 gap-y-4">
        <Metric
          label="Network RTT p50"
          value={d && d.network_rtt.samples ? fmtUs(d.network_rtt.p50_us) : "—"}
          hint={d && d.network_rtt.samples ? `p95 ${fmtUs(d.network_rtt.p95_us)}` : "no session"}
          accent
        />
        <Metric
          label="Est. input p50"
          value={fmtUs(d?.estimated_end_to_end_p50_us)}
          hint={d?.estimated_end_to_end_p95_us != null ? `p95 ${fmtUs(d.estimated_end_to_end_p95_us)}` : "estimate"}
        />
        <Metric
          label="Capture → send"
          value={d && d.capture_to_send.samples ? fmtUs(d.capture_to_send.p50_us) : "—"}
          hint={d && d.capture_to_send.samples ? `p99 ${fmtUs(d.capture_to_send.p99_us)}` : "host only"}
        />
        <Metric
          label="Receive → inject"
          value={d && d.receive_to_inject.p50_us ? fmtUs(d.receive_to_inject.p50_us) : "—"}
          hint={d && d.receive_to_inject.p50_us ? `p99 ${fmtUs(d.receive_to_inject.p99_us)}` : "client side"}
        />
      </CardBody>
    </Card>
  );
}

export function Dashboard({ status, onNavigate }: { status: StatusSnapshot; onNavigate: Nav }) {
  const diag = usePoll<DiagnosticsSnapshot>(api.diagnostics, 1000);
  const d = diag.data;
  const s = status.sessions[0];
  const isHost = status.role === "host";
  const paired = status.peers.length;
  const iface = s?.local_address || status.listen_address || "—";

  return (
    <div className="mx-auto grid max-w-[1180px] grid-cols-3 gap-4">
      <ControlCard status={status} />
      <LatencyCard d={d} />

      <Card>
        <CardHeader title="Connection" action={<Badge tone={status.state === "connected" ? "lime" : status.state === "error" ? "danger" : "neutral"}>{stateLabel(status.state)}</Badge>} />
        <CardBody>
          <p className="mb-2 min-h-[2.5em] text-xs text-muted-foreground selectable">{status.detail || "—"}</p>
          <Row label="Peer">{s ? `${s.name} · ${s.peer_address}` : "—"}</Row>
          <Row label="Local endpoint">{iface}</Row>
          <Row label="Session uptime">{s ? fmtDuration(s.connected_secs) : "—"}</Row>
          <Row label="Encryption">TLS 1.3 · mutual</Row>
          {status.last_error && status.state !== "connected" && (
            <p className="mt-2 rounded-md border border-destructive/30 bg-destructive/5 p-2 text-xs text-destructive selectable">
              {status.last_error}
            </p>
          )}
          {!isHost && status.state !== "connected" && (
            <Button className="mt-3 w-full" variant="secondary" onClick={() => api.reconnect()}>
              Reconnect now
            </Button>
          )}
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Events" description="Input forwarded through the engine" />
        <CardBody className="grid grid-cols-2 gap-x-4 gap-y-4">
          <Metric label="Events / s" value={d ? Math.round(d.events_per_sec).toLocaleString() : "—"} />
          <Metric label={isHost ? "Forwarded" : "Injected"} value={d ? fmtCount(isHost ? d.events_forwarded : d.injected) : "—"} />
          <Metric label="Frames sent" value={d ? fmtCount(d.frames_sent) : "—"} hint={d ? `${fmtCount(d.frames_received)} received` : undefined} />
          <Metric
            label="Dropped / rejected"
            value={d ? `${fmtCount(d.dropped_moves)} / ${fmtCount(d.rejected_duplicates + d.rejected_stale_session)}` : "—"}
            hint="moves coalesced / stale frames"
          />
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="This machine" />
        <CardBody>
          <Row label="Name">{status.machine_name}</Row>
          <Row label="Role">{isHost ? "Host (director)" : "Client (receiver)"}</Row>
          <Row label="System">{status.os}</Row>
          <Row label="Monitors">
            {status.local_monitors.length} · {status.local_monitors.map((m) => `${m.width}×${m.height}`).join(", ")}
          </Row>
          <Row label="Fingerprint">
            <span className="font-mono text-xs">{status.fingerprint}</span>
          </Row>
          <Row label="Wi-Fi low-latency">
            {status.wifi_low_latency.length ? <span className="text-lime">on</span> : "off / not on Wi-Fi"}
          </Row>
          <Row label="Engine uptime">{fmtDuration(status.uptime_secs)}</Row>
          {!status.elevated && !isHost && (
            <p className="mt-2 text-xs text-muted-foreground">
              Not elevated: Windows blocks input into elevated windows (UAC, admin apps). Run FlowKVM as
              administrator to control those.
            </p>
          )}
        </CardBody>
      </Card>

      <Card className="col-span-3">
        <CardHeader
          title="Paired devices"
          description={paired ? `${paired} paired` : "No devices paired yet"}
          action={
            <div className="flex gap-2">
              {isHost && (
                <Button size="sm" variant="secondary" onClick={() => onNavigate("arrangement")}>
                  Arrange screens
                </Button>
              )}
              <Button size="sm" variant="secondary" onClick={() => onNavigate("devices")}>
                {paired ? "Manage" : "Pair a device"}
              </Button>
            </div>
          }
        />
        <CardBody>
          {paired === 0 ? (
            <p className="text-xs text-muted-foreground">
              {isHost
                ? "Open Devices → Pair new device, then enter the code on the laptop."
                : "Open Devices and enter the code shown on the host."}
            </p>
          ) : (
            <div className="divide-y">
              {status.peers.map((p) => {
                const live = status.sessions.find((x) => x.machine_id === p.machine_id);
                return (
                  <div key={p.machine_id} className="flex items-center gap-3 py-2">
                    <HugeiconsIcon
                      icon={p.role === "client" ? LaptopIcon : ComputerIcon}
                      size={18}
                      strokeWidth={1.5}
                      className={live ? "text-lime" : "text-muted-foreground"}
                    />
                    <span className="font-medium">{p.name}</span>
                    <span className="font-mono text-xs text-subtle">{p.fingerprint}</span>
                    <span className="ml-auto text-xs text-muted-foreground tabular">
                      {live ? `online · RTT ${fmtUs(live.rtt.p50_us)}` : "offline"}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </CardBody>
      </Card>
    </div>
  );
}
