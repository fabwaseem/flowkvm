import { useEffect, useRef, useState } from "react";
import { SectionTitle } from "@/components/ui/fluent";
import { api, type DiagnosticsSnapshot, type Percentiles, type StatusSnapshot } from "@/lib/api";
import { usePoll, type Push } from "@/lib/hooks";
import { DiagnosticsButton } from "@/views/Settings";
import { cn, fmtBytes, fmtCount, fmtUs } from "@/lib/utils";

const HISTORY = 120;

export function Diagnostics({ status, push }: { status: StatusSnapshot; push: Push }) {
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

  const isHost = status.role === "host";
  // The client reports only p50/p95/p99 in heartbeat acks; max and sample count are unknown.
  const inj: Percentiles | null = d
    ? { samples: d.receive_to_inject.p50_us ? 1 : 0, total: 0, ...d.receive_to_inject, max_us: 0, mean_us: 0 }
    : null;

  return (
    <div>
      <div className="grid grid-cols-4 gap-1">
        <Tile label="Estimated input delay" value={fmtUs(d?.estimated_end_to_end_p50_us)} hint={d?.estimated_end_to_end_p95_us ? `p95 ${fmtUs(d.estimated_end_to_end_p95_us)}` : "median, end to end"} accent />
        <Tile label="Network round trip" value={d?.network_rtt.samples ? fmtUs(d.network_rtt.p50_us) : "—"} hint={d?.network_rtt.samples ? `p99 ${fmtUs(d.network_rtt.p99_us)}` : "no connection"} />
        <Tile label="Events per second" value={d ? Math.round(d.events_per_sec).toLocaleString() : "—"} hint={isHost ? `${fmtCount(d?.events_forwarded ?? 0)} forwarded` : `${fmtCount(d?.injected ?? 0)} injected`} />
        <Tile label="CPU" value={d ? `${d.cpu_percent.toFixed(1)}%` : "—"} hint={d ? `${d.working_set_mb.toFixed(0)} MB memory` : ""} />
      </div>

      <SectionTitle>Latency breakdown</SectionTitle>
      <div className="surface-card overflow-hidden">
        <table className="w-full text-body">
          <thead>
            <tr className="text-left text-caption text-fg-2">
              <th className="px-4 py-2.5 font-normal">Stage</th>
              {["p50", "p95", "p99", "max", "samples"].map((h) => (
                <th key={h} className="px-4 py-2.5 text-right font-normal">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            <LatRow name="Routing decision" p={d?.route_decision ?? null} note="Inside the keyboard and mouse hook on the sharing PC" />
            <LatRow name="Capture → send" p={d?.capture_to_send ?? null} note="Input captured → written to the encrypted connection" />
            <LatRow name="Network round trip" p={d?.network_rtt ?? null} note="Heartbeat there and back (one way is about half)" />
            <LatRow name="Receive → inject" p={inj} percentilesOnly note={isHost ? "Reported by the controlled PC" : "Frame received → input delivered to the system"} />
            <tr className="border-t border-divider bg-accent-soft">
              <td className="px-4 py-2.5">
                <div className="font-semibold text-accent-text">Estimated end to end</div>
                <div className="text-caption text-fg-2">capture→send + round trip / 2 + receive→inject</div>
              </td>
              <td className="px-4 text-right font-semibold text-accent-text tabular">{fmtUs(d?.estimated_end_to_end_p50_us)}</td>
              <td className="px-4 text-right font-semibold text-accent-text tabular">{fmtUs(d?.estimated_end_to_end_p95_us)}</td>
              <td colSpan={3} />
            </tr>
          </tbody>
        </table>
      </div>

      <div className="mt-1 grid grid-cols-2 gap-1">
        <Chart values={rttHist} label="Network round trip (median)" />
        <Chart values={c2sHist} label={isHost ? "Capture → send (median)" : "Capture → send (sharing PC only)"} />
      </div>

      <div className="mt-7 grid grid-cols-3 gap-1">
        <Panel title="Traffic">
          <KV k="Frames sent">{d ? `${fmtCount(d.frames_sent)} · ${fmtBytes(d.bytes_sent)}` : "—"}</KV>
          <KV k="Frames received">{d ? fmtCount(d.frames_received) : "—"}</KV>
          <KV k="Clipboard sent / received">{d ? `${d.clipboard_sent} / ${d.clipboard_received}` : "—"}</KV>
          <KV k="Two-way: own keys / mouse sent">{d ? `${d.two_way_keys_sent} / ${d.two_way_mouse_sent}` : "—"}</KV>
          <KV k="Two-way: keys / mouse played here">{d ? `${d.two_way_keys_played} / ${d.two_way_mouse_played}` : "—"}</KV>
          <KV k="Screen switches">{d ? fmtCount(d.switches) : "—"}</KV>
          <KV k="Coalesced moves">{d?.dropped_moves ?? 0}</KV>
        </Panel>
        <Panel title="Reliability">
          <KV k="Reconnects">{d?.reconnects ?? 0}</KV>
          <KV k="Reconnect time (median)">{d && d.reconnect_ms.samples ? `${d.reconnect_ms.p50_us} ms` : "—"}</KV>
          <KV k="Timeouts">{d?.session_timeouts ?? 0}</KV>
          <KV k="Handshake failures">{d?.handshake_failures ?? 0}</KV>
          <KV k="Stale / duplicate frames">{d ? `${d.stale_frames + d.rejected_stale_session} / ${d.rejected_duplicates}` : "—"}</KV>
          <KV k="Sequence gaps">{d?.sequence_gaps ?? 0}</KV>
          <KV k="Safety key releases">{d?.watchdog_releases ?? 0}</KV>
          <KV k="Overflow aborts">{d?.overflow_aborts ?? 0}</KV>
          <KV k="Emergency releases">{d?.emergencies ?? 0}</KV>
          <KV k="Injection failures" warn={!!d?.inject_failures}>
            {d?.inject_failures ?? 0}
          </KV>
          <KV k="Held keys / buttons">{d ? `${d.held_keys} / ${d.held_buttons}` : "—"}</KV>
        </Panel>
        <Panel title="This PC">
          <KV k="Input backend">{d?.backend ?? "—"}</KV>
          <KV k="Wi-Fi low latency">{status.wifi_low_latency.length ? `On · ${status.wifi_low_latency.join(", ")}` : "Off"}</KV>
          <KV k="Private memory">{d ? `${d.private_mb.toFixed(1)} MB` : "—"}</KV>
          {d?.hook ? (
            <>
              <KV k="Hook events (mouse / keys)">
                {fmtCount(d.hook.mouse_events)} / {fmtCount(d.hook.key_events)}
              </KV>
              <KV k="Slowest hook callback">{fmtUs(d.hook.max_callback_us)}</KV>
              <KV k="Injected input ignored">{fmtCount(d.hook.injected_ignored)}</KV>
              <KV k="Hook re-installs">{d.hook.reinstalls}</KV>
              <KV k="Router panics" warn={d.hook.handler_panics > 0}>
                {d.hook.handler_panics}
              </KV>
            </>
          ) : (
            <KV k="Input hooks">{isHost ? "Not running" : "Not used when controlled"}</KV>
          )}
          <KV k="Input devices">
            {d ? `${d.input_devices.filter((x) => x.kind === "mouse").length} mice · ${d.input_devices.filter((x) => x.kind === "keyboard").length} keyboards` : "—"}
          </KV>
        </Panel>
      </div>
      <div className="mt-4 flex items-center justify-between gap-4 surface-card px-4 py-3">
        <div>
          <div className="text-body-strong">Reporting a problem?</div>
          <div className="text-caption text-fg-2">Save logs, settings (no keys) and these statistics in one zip to attach to the report.</div>
        </div>
        <DiagnosticsButton push={push} />
      </div>
    </div>
  );
}

function Tile({ label, value, hint, accent }: { label: string; value: string; hint?: string; accent?: boolean }) {
  return (
    <div className={cn("surface-card px-4 py-3.5", accent && "bg-accent-soft")}>
      <div className="text-caption text-fg-2">{label}</div>
      <div className={cn("mt-1 font-display text-[26px] leading-8 font-semibold tabular", accent && "text-accent-text")}>{value}</div>
      {hint && <div className="mt-0.5 text-caption text-fg-3 tabular">{hint}</div>}
    </div>
  );
}

function Panel({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="surface-card px-4 py-3">
      <div className="mb-1.5 text-body-strong">{title}</div>
      {children}
    </div>
  );
}

function KV({ k, children, warn }: { k: string; children: React.ReactNode; warn?: boolean }) {
  return (
    <div className="flex items-baseline justify-between gap-3 border-b border-divider py-1.5 text-body last:border-b-0">
      <span className="text-fg-2">{k}</span>
      <span className={cn("min-w-0 truncate text-right tabular selectable", warn && "text-danger")}>{children}</span>
    </div>
  );
}

function LatRow({ name, p, note, percentilesOnly = false }: { name: string; p: Percentiles | null; note: string; percentilesOnly?: boolean }) {
  const has = p && p.samples > 0;
  return (
    <tr className="border-t border-divider">
      <td className="px-4 py-2.5">
        <div>{name}</div>
        <div className="text-caption text-fg-3">{note}</div>
      </td>
      {(["p50_us", "p95_us", "p99_us", "max_us"] as const).map((k) => (
        <td key={k} className="px-4 text-right tabular">
          {has && !(percentilesOnly && k === "max_us") ? fmtUs(p[k]) : "—"}
        </td>
      ))}
      <td className="px-4 text-right text-fg-2 tabular">{percentilesOnly ? "—" : has ? fmtCount(p.samples) : "0"}</td>
    </tr>
  );
}

function Chart({ values, label }: { values: number[]; label: string }) {
  const w = 480;
  const h = 72;
  const peak = Math.max(...values);
  const max = Math.max(1, peak);
  const pts = values.map((v, i) => `${(i / (HISTORY - 1)) * w},${h - 3 - (v / max) * (h - 10)}`);
  return (
    <div className="surface-card px-4 py-3">
      <div className="mb-2 flex justify-between text-caption">
        <span className="text-fg-2">{label}</span>
        <span className="text-fg-3 tabular">{peak > 0 ? `peak ${fmtUs(peak)}` : "no data yet"}</span>
      </div>
      <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" className="block h-[72px] w-full">
        <polygon points={`0,${h} ${pts.join(" ")} ${w},${h}`} fill="var(--accent-soft)" />
        <polyline points={pts.join(" ")} fill="none" stroke="var(--accent-text)" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  );
}
