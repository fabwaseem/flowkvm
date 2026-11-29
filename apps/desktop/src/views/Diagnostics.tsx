import { useEffect, useRef, useState } from "react";
import { Card, CardBody, CardHeader, Metric, Row } from "@/components/ui/primitives";
import { api, type DiagnosticsSnapshot, type Percentiles, type StatusSnapshot } from "@/lib/api";
import { usePoll } from "@/lib/hooks";
import { fmtBytes, fmtCount, fmtUs } from "@/lib/utils";

const HISTORY = 90;

function Sparkline({ values, label }: { values: number[]; label: string }) {
  const w = 260;
  const h = 46;
  const max = Math.max(1, ...values);
  const pts = values.map((v, i) => `${(i / (HISTORY - 1)) * w},${h - 2 - (v / max) * (h - 6)}`).join(" ");
  return (
    <div>
      <div className="mb-1 flex justify-between text-[11px] text-subtle">
        <span>{label}</span>
        <span className="tabular">max {fmtUs(max)}</span>
      </div>
      <svg width={w} height={h} className="block rounded border bg-background">
        <polyline points={pts} fill="none" stroke="#CFFF1A" strokeWidth={1.5} />
      </svg>
    </div>
  );
}

/** `percentilesOnly`: the source reports p50/p95/p99 only (no max, no sample count). */
function LatRow({
  name,
  p,
  note,
  percentilesOnly = false,
}: {
  name: string;
  p: Percentiles | null;
  note: string;
  percentilesOnly?: boolean;
}) {
  const has = p && p.samples > 0;
  return (
    <tr className="border-t">
      <td className="py-2 pr-4">
        <div className="font-medium">{name}</div>
        <div className="text-[11px] text-subtle">{note}</div>
      </td>
      {(["p50_us", "p95_us", "p99_us", "max_us"] as const).map((k) => (
        <td key={k} className="py-2 pr-4 text-right tabular">
          {has && !(percentilesOnly && k === "max_us") ? fmtUs(p[k]) : "—"}
        </td>
      ))}
      <td className="py-2 text-right tabular text-muted-foreground">
        {percentilesOnly ? "—" : has ? fmtCount(p.samples) : "0"}
      </td>
    </tr>
  );
}

export function Diagnostics({ status }: { status: StatusSnapshot }) {
  const { data: d } = usePoll<DiagnosticsSnapshot>(api.diagnostics, 500);
  const [rttHist, setRttHist] = useState<number[]>(Array(HISTORY).fill(0));
  const [c2sHist, setC2sHist] = useState<number[]>(Array(HISTORY).fill(0));
  const last = useRef<DiagnosticsSnapshot | null>(null);
  useEffect(() => {
    if (!d || d === last.current) return;
    last.current = d;
    setRttHist((h) => [...h.slice(1), d.network_rtt.p50_us]);
    setC2sHist((h) => [...h.slice(1), d.capture_to_send.p50_us]);
  }, [d]);

  // The client reports only p50/p95/p99 in heartbeat acks; max and sample count are unknown.
  const inj = d
    ? ({
        samples: d.receive_to_inject.p50_us ? 1 : 0,
        total: 0,
        p50_us: d.receive_to_inject.p50_us,
        p95_us: d.receive_to_inject.p95_us,
        p99_us: d.receive_to_inject.p99_us,
        max_us: 0,
        mean_us: 0,
      } as Percentiles)
    : null;
  const isHost = status.role === "host";

  return (
    <div className="mx-auto grid max-w-[1180px] grid-cols-3 gap-4">
      <Card className="col-span-3">
        <CardHeader
          title="Latency breakdown"
          description="Rolling percentiles over recent samples. Network RTT is not input latency; the end-to-end figure is an estimate composed from the parts."
        />
        <CardBody>
          <table className="w-full text-[13px]">
            <thead>
              <tr className="text-left text-[11px] uppercase tracking-wider text-subtle">
                <th className="pb-2 font-medium">Stage</th>
                <th className="pb-2 pr-4 text-right font-medium">p50</th>
                <th className="pb-2 pr-4 text-right font-medium">p95</th>
                <th className="pb-2 pr-4 text-right font-medium">p99</th>
                <th className="pb-2 pr-4 text-right font-medium">max</th>
                <th className="pb-2 text-right font-medium">samples</th>
              </tr>
            </thead>
            <tbody>
              <LatRow name="Hook routing decision" p={d?.route_decision ?? null} note="Host: work done inside the low-level hook callback" />
              <LatRow name="Capture → send" p={d?.capture_to_send ?? null} note="Host: hook timestamp → frame written to the TLS socket" />
              <LatRow name="Network round trip" p={d?.network_rtt ?? null} note="Heartbeat RTT incl. TLS and both TCP stacks (one way ≈ half)" />
              <LatRow name="Receive → inject" p={inj} percentilesOnly note={isHost ? "Reported by the client in heartbeat acks" : "Client: frame decoded → SendInput returned"} />
              <tr className="border-t">
                <td className="py-2 pr-4">
                  <div className="font-medium text-lime">Estimated end-to-end</div>
                  <div className="text-[11px] text-subtle">capture→send + RTT/2 + receive→inject</div>
                </td>
                <td className="py-2 pr-4 text-right tabular text-lime">{fmtUs(d?.estimated_end_to_end_p50_us)}</td>
                <td className="py-2 pr-4 text-right tabular text-lime">{fmtUs(d?.estimated_end_to_end_p95_us)}</td>
                <td colSpan={3} />
              </tr>
            </tbody>
          </table>
          <div className="mt-4 flex gap-6">
            <Sparkline values={rttHist} label="Network RTT p50" />
            {isHost && <Sparkline values={c2sHist} label="Capture → send p50" />}
          </div>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Throughput" />
        <CardBody className="grid grid-cols-2 gap-4">
          <Metric label="Events / s" value={d ? Math.round(d.events_per_sec).toLocaleString() : "—"} accent />
          <Metric label={isHost ? "Forwarded" : "Injected"} value={d ? fmtCount(isHost ? d.events_forwarded : d.injected) : "—"} />
          <Metric label="Frames out" value={d ? fmtCount(d.frames_sent) : "—"} hint={d ? fmtBytes(d.bytes_sent) : ""} />
          <Metric label="Frames in" value={d ? fmtCount(d.frames_received) : "—"} />
          <Metric label="Clipboard" value={d ? `${d.clipboard_sent} / ${d.clipboard_received}` : "—"} hint="sent / received" />
          <Metric label="Switches" value={d ? fmtCount(d.switches) : "—"} />
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Reliability" />
        <CardBody>
          <Row label="Reconnects">{d?.reconnects ?? 0}</Row>
          <Row label="Reconnect time p50 / max">
            {d && d.reconnect_ms.samples ? `${d.reconnect_ms.p50_us} ms / ${d.reconnect_ms.max_us} ms` : "—"}
          </Row>
          <Row label="Session timeouts">{d?.session_timeouts ?? 0}</Row>
          <Row label="Handshake failures">{d?.handshake_failures ?? 0}</Row>
          <Row label="Stale / duplicate frames">
            {d ? `${d.stale_frames + d.rejected_stale_session} / ${d.rejected_duplicates}` : "—"}
          </Row>
          <Row label="Sequence gaps">{d?.sequence_gaps ?? 0}</Row>
          <Row label="Watchdog releases">{d?.watchdog_releases ?? 0}</Row>
          <Row label="Coalesced moves">{d?.dropped_moves ?? 0}</Row>
          <Row label="Overflow aborts">{d?.overflow_aborts ?? 0}</Row>
          <Row label="Emergency releases">{d?.emergencies ?? 0}</Row>
          <Row label="Injection failures">{d?.inject_failures ?? 0}</Row>
          <Row label="Held on client (keys / buttons)">{d ? `${d.held_keys} / ${d.held_buttons}` : "—"}</Row>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Process & hooks" />
        <CardBody>
          <Row label="CPU (all cores)">{d ? `${d.cpu_percent.toFixed(2)} %` : "—"}</Row>
          <Row label="Wi-Fi low-latency mode">
            {status.wifi_low_latency.length ? (
              <span className="text-lime" title={status.wifi_low_latency.join(", ")}>
                on · {status.wifi_low_latency.length} adapter{status.wifi_low_latency.length > 1 ? "s" : ""}
              </span>
            ) : (
              "off"
            )}
          </Row>
          <Row label="Working set">{d ? `${d.working_set_mb.toFixed(1)} MB` : "—"}</Row>
          <Row label="Private memory">{d ? `${d.private_mb.toFixed(1)} MB` : "—"}</Row>
          {d?.hook ? (
            <>
              <Row label="Hook events (mouse / key)">
                {fmtCount(d.hook.mouse_events)} / {fmtCount(d.hook.key_events)}
              </Row>
              <Row label="Longest hook callback">{fmtUs(d.hook.max_callback_us)}</Row>
              <Row label="Injected input ignored">{fmtCount(d.hook.injected_ignored)}</Row>
              <Row label="Hook re-installs">{d.hook.reinstalls}</Row>
              <Row label="Router panics">{d.hook.handler_panics}</Row>
            </>
          ) : (
            <Row label="Hooks">{isHost ? "not running" : "not used on clients"}</Row>
          )}
          <Row label="Input devices">
            {d
              ? `${d.input_devices.filter((x) => x.kind === "mouse").length} mice · ${d.input_devices.filter((x) => x.kind === "keyboard").length} keyboards`
              : "—"}
          </Row>
        </CardBody>
      </Card>
    </div>
  );
}
