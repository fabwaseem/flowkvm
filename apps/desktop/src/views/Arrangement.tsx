import { FloppyDiskIcon, RefreshIcon } from "@hugeicons/core-free-icons";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Ico, InfoBar, Tag } from "@/components/ui/fluent";
import {
  api,
  errorText,
  type DisabledEdge,
  type LayoutMachine,
  type Side,
  type StatusSnapshot,
} from "@/lib/api";
import type { Push } from "@/lib/hooks";

/** Must match LayoutOptions::adjacency_tolerance default in the engine. */
const TOLERANCE = 8;
const SNAP_PX = 14;
const CANVAS_H = 470;

interface WRect {
  machine: string;
  monitor: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Link {
  key: string;
  a: { machine: string; monitor: string; side: Side };
  b: { machine: string; monitor: string; side: Side };
  // segment in world coordinates
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

function worldRects(machines: LayoutMachine[]): WRect[] {
  return machines.flatMap((m) =>
    m.monitors.map((mon) => ({
      machine: m.id,
      monitor: mon.id,
      x: m.x + mon.x,
      y: m.y + mon.y,
      w: mon.width,
      h: mon.height,
    })),
  );
}

/** Same adjacency rule as the engine's Layout::link_at. */
function computeLinks(rects: WRect[]): Link[] {
  const out: Link[] = [];
  for (const a of rects) {
    for (const b of rects) {
      if (a.machine === b.machine) continue;
      // a.right touches b.left
      if (Math.abs(b.x - (a.x + a.w)) <= TOLERANCE) {
        const y1 = Math.max(a.y, b.y);
        const y2 = Math.min(a.y + a.h, b.y + b.h);
        if (y2 > y1) {
          const x = a.x + a.w;
          out.push({
            key: `${a.machine}/${a.monitor}/right|${b.machine}/${b.monitor}/left`,
            a: { machine: a.machine, monitor: a.monitor, side: "right" },
            b: { machine: b.machine, monitor: b.monitor, side: "left" },
            x1: x,
            y1,
            x2: x,
            y2,
          });
        }
      }
      // a.bottom touches b.top
      if (Math.abs(b.y - (a.y + a.h)) <= TOLERANCE) {
        const x1 = Math.max(a.x, b.x);
        const x2 = Math.min(a.x + a.w, b.x + b.w);
        if (x2 > x1) {
          const y = a.y + a.h;
          out.push({
            key: `${a.machine}/${a.monitor}/bottom|${b.machine}/${b.monitor}/top`,
            a: { machine: a.machine, monitor: a.monitor, side: "bottom" },
            b: { machine: b.machine, monitor: b.monitor, side: "top" },
            x1,
            y1: y,
            x2,
            y2: y,
          });
        }
      }
    }
  }
  return out;
}

const sameEdge = (d: DisabledEdge, e: { machine: string; monitor: string; side: Side }) =>
  d.machine_id === e.machine && d.monitor_id === e.monitor && d.side === e.side;

function overlaps(rects: WRect[]): boolean {
  for (const a of rects)
    for (const b of rects) {
      if (a.machine === b.machine) continue;
      if (a.x < b.x + b.w - 1 && b.x < a.x + a.w - 1 && a.y < b.y + b.h - 1 && b.y < a.y + a.h - 1)
        return true;
    }
  return false;
}

export function Arrangement({
  status,
  push,
}: {
  status: StatusSnapshot;
  push: Push;
}) {
  const [machines, setMachines] = useState<LayoutMachine[]>([]);
  const [disabled, setDisabled] = useState<DisabledEdge[]>([]);
  const [dirty, setDirty] = useState(false);
  const [width, setWidth] = useState(900);
  const [fit, setFit] = useState({ x0: 0, y0: 0, scale: 0.1 });
  const box = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: string; px: number; py: number; ox: number; oy: number } | null>(null);

  const load = useCallback(async () => {
    try {
      const l = await api.layout();
      setMachines(l.machines);
      setDisabled(l.disabled_edges);
      setDirty(false);
    } catch (e) {
      push("error", errorText(e));
    }
  }, [push]);

  useEffect(() => {
    load();
  }, [load]);

  // Refresh when machines connect/disconnect, unless the user is editing.
  const sessionsKey = status.sessions.map((s) => s.machine_id).join(",");
  useEffect(() => {
    if (!dirty) load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionsKey]);

  useLayoutEffect(() => {
    if (!box.current) return;
    const ro = new ResizeObserver((e) => setWidth(e[0].contentRect.width));
    ro.observe(box.current);
    return () => ro.disconnect();
  }, []);

  const rects = useMemo(() => worldRects(machines), [machines]);
  const links = useMemo(() => computeLinks(rects), [rects]);

  const refit = useCallback(() => {
    if (!rects.length) return;
    const x0 = Math.min(...rects.map((r) => r.x));
    const y0 = Math.min(...rects.map((r) => r.y));
    const x1 = Math.max(...rects.map((r) => r.x + r.w));
    const y1 = Math.max(...rects.map((r) => r.y + r.h));
    const pad = 60;
    const scale = Math.min((width - pad * 2) / (x1 - x0), (CANVAS_H - pad * 2) / (y1 - y0));
    const cx = (x0 + x1) / 2;
    const cy = (y0 + y1) / 2;
    setFit({ scale, x0: cx - width / 2 / scale, y0: cy - CANVAS_H / 2 / scale });
  }, [rects, width]);

  // Fit when not dragging.
  useEffect(() => {
    if (!drag.current) refit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [width, machines.length, rects.length]);

  const sx = (x: number) => (x - fit.x0) * fit.scale;
  const sy = (y: number) => (y - fit.y0) * fit.scale;

  const onPointerDown = (e: React.PointerEvent, m: LayoutMachine) => {
    if (m.is_host || status.role !== "host") return;
    (e.target as Element).setPointerCapture(e.pointerId);
    drag.current = { id: m.id, px: e.clientX, py: e.clientY, ox: m.x, oy: m.y };
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    let nx = Math.round(d.ox + (e.clientX - d.px) / fit.scale);
    let ny = Math.round(d.oy + (e.clientY - d.py) / fit.scale);
    // Snap the dragged machine's monitors to other machines' monitor edges.
    const m = machines.find((x) => x.id === d.id)!;
    const others = rects.filter((r) => r.machine !== d.id);
    const thr = SNAP_PX / fit.scale;
    let bestX: number | null = null;
    let bestY: number | null = null;
    for (const mon of m.monitors) {
      const L = nx + mon.x;
      const R = L + mon.width;
      const T = ny + mon.y;
      const B = T + mon.height;
      for (const o of others) {
        for (const [from, to] of [
          [L, o.x + o.w],
          [R, o.x],
          [L, o.x],
          [R, o.x + o.w],
        ]) {
          const dx = to - from;
          if (Math.abs(dx) < thr && (bestX === null || Math.abs(dx) < Math.abs(bestX))) bestX = dx;
        }
        for (const [from, to] of [
          [T, o.y + o.h],
          [B, o.y],
          [T, o.y],
          [B, o.y + o.h],
        ]) {
          const dy = to - from;
          if (Math.abs(dy) < thr && (bestY === null || Math.abs(dy) < Math.abs(bestY))) bestY = dy;
        }
      }
    }
    if (bestX !== null) nx += bestX;
    if (bestY !== null) ny += bestY;
    setMachines((ms) => ms.map((x) => (x.id === d.id ? { ...x, x: nx, y: ny } : x)));
    setDirty(true);
  };

  const onPointerUp = () => {
    if (drag.current) {
      drag.current = null;
      refit();
    }
  };

  const toggleLink = (l: Link) => {
    const isDisabled = disabled.some((d) => sameEdge(d, l.a) || sameEdge(d, l.b));
    setDisabled((ds) =>
      isDisabled
        ? ds.filter((d) => !sameEdge(d, l.a) && !sameEdge(d, l.b))
        : [
            ...ds,
            { machine_id: l.a.machine, monitor_id: l.a.monitor, side: l.a.side },
            { machine_id: l.b.machine, monitor_id: l.b.monitor, side: l.b.side },
          ],
    );
    setDirty(true);
  };

  const save = async () => {
    try {
      await api.saveLayout(
        machines.filter((m) => !m.is_host).map((m) => ({ id: m.id, x: m.x, y: m.y })),
        disabled,
      );
      setDirty(false);
      push("success", "Screen layout applied");
    } catch (e) {
      push("error", errorText(e));
    }
  };

  const isHost = status.role === "host";
  const activeLinks = links.filter((l) => !disabled.some((d) => sameEdge(d, l.a) || sameEdge(d, l.b)));
  const hasOverlap = overlaps(rects);

  const hostName = status.sessions[0]?.name;

  if (!isHost) {
    return (
      <div className="space-y-4">
        <InfoBar severity="info" title="Arranged on the other PC">
          {hostName
            ? `Screens are arranged on ${hostName}, the PC whose keyboard and mouse you use. Open Screen layout there to move this PC.`
            : "Screens are arranged on the PC whose keyboard and mouse you use."}
        </InfoBar>
        {renderCanvas()}
      </div>
    );
  }

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <p className="flex-1 text-body text-fg-2">
          Drag your other PCs to match where they sit on your desk. The pointer crosses where screens touch; click a highlighted edge to turn that crossing off.
        </p>
        {dirty && <Tag tone="warning">Unsaved</Tag>}
        <Button onClick={load} disabled={!dirty}>
          <Ico icon={RefreshIcon} size={16} /> Revert
        </Button>
        <Button variant="accent" onClick={save} disabled={!dirty}>
          <Ico icon={FloppyDiskIcon} size={16} /> Apply
        </Button>
      </div>
      {renderCanvas()}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-2 px-1 text-caption text-fg-2">
        <span className="flex items-center gap-2">
          <span className="inline-block h-1 w-5 rounded bg-accent" /> {activeLinks.length} crossing{activeLinks.length === 1 ? "" : "s"}
        </span>
        <span className="flex items-center gap-2">
          <span className="inline-block h-0 w-5 border-t-2 border-dashed border-fg-3" /> turned off
        </span>
        <span>Edges snap together while dragging.</span>
      </div>
      {hasOverlap && <InfoBar severity="warning">Some screens overlap. Move them apart so their edges touch.</InfoBar>}
      {machines.length > 1 && links.length === 0 && (
        <InfoBar severity="warning">No screens touch, so the pointer can't cross. Drag a PC against an edge of this PC's screens.</InfoBar>
      )}
      {machines.length < 2 && <InfoBar severity="info">Connect another PC to place it here.</InfoBar>}
    </div>
  );

  function renderCanvas() {
    return (
      <div
        ref={box}
        className="surface-card relative overflow-hidden"
        style={{
          height: CANVAS_H,
          backgroundImage: "radial-gradient(var(--canvas-dot) 1px, transparent 1px)",
          backgroundSize: "18px 18px",
        }}
      >
        <svg width={width} height={CANVAS_H} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onPointerCancel={onPointerUp} className="block">
          {machines.map((m) => {
            const mr = rects.filter((r) => r.machine === m.id);
            if (!mr.length) return null;
            const bx = Math.min(...mr.map((r) => r.x));
            const by = Math.min(...mr.map((r) => r.y));
            const draggable = isHost && !m.is_host;
            const mine = m.is_host;
            return (
              <g
                key={m.id}
                onPointerDown={(e) => onPointerDown(e, m)}
                style={{ cursor: draggable ? "move" : "default" }}
                opacity={m.connected || m.is_host ? 1 : 0.5}
              >
                <text x={sx(bx)} y={sy(by) - 10} fill="var(--fg)" fontSize={13} fontWeight={600} fontFamily="var(--font-sans)">
                  {m.name}
                  <tspan fill="var(--fg-3)" fontWeight={400}>
                    {"  "}
                    {m.is_host ? "this PC" : m.connected ? "" : "offline"}
                  </tspan>
                </text>
                {m.monitors.map((mon, idx) => {
                  const x = sx(m.x + mon.x);
                  const y = sy(m.y + mon.y);
                  const w = mon.width * fit.scale;
                  const h = mon.height * fit.scale;
                  return (
                    <g key={mon.id}>
                      <rect
                        x={x + 1.5}
                        y={y + 1.5}
                        width={Math.max(w - 3, 1)}
                        height={Math.max(h - 3, 1)}
                        rx={6}
                        fill={mine ? "var(--control)" : "var(--accent-soft)"}
                        stroke={mine ? "var(--control-strong)" : "var(--accent-text)"}
                        strokeOpacity={mine ? 0.5 : 0.7}
                        strokeWidth={1.5}
                      />
                      {w > 60 && h > 40 && (
                        <text
                          x={x + w / 2}
                          y={y + h / 2 + 2}
                          textAnchor="middle"
                          dominantBaseline="middle"
                          fill="var(--fg)"
                          fontSize={Math.min(30, h / 3)}
                          fontWeight={600}
                          fontFamily="var(--font-display)"
                        >
                          {idx + 1}
                        </text>
                      )}
                      {w > 110 && h > 70 && (
                        <text x={x + w / 2} y={y + h - 12} textAnchor="middle" fill="var(--fg-3)" fontSize={11} fontFamily="var(--font-sans)">
                          {mon.width}×{mon.height} · {Math.round((mon.dpi / 96) * 100)}%
                        </text>
                      )}
                    </g>
                  );
                })}
              </g>
            );
          })}
          {isHost &&
            links.map((l) => {
              const off = disabled.some((d) => sameEdge(d, l.a) || sameEdge(d, l.b));
              return (
                <g key={l.key} onClick={() => toggleLink(l)}>
                  <title>{off ? "Crossing turned off. Click to turn on." : "Pointer crosses here. Click to turn off."}</title>
                  <line x1={sx(l.x1)} y1={sy(l.y1)} x2={sx(l.x2)} y2={sy(l.y2)} stroke="transparent" strokeWidth={16} />
                  <line
                    x1={sx(l.x1)}
                    y1={sy(l.y1)}
                    x2={sx(l.x2)}
                    y2={sy(l.y2)}
                    stroke={off ? "var(--fg-3)" : "var(--accent)"}
                    strokeWidth={off ? 2 : 5}
                    strokeDasharray={off ? "5 5" : undefined}
                    strokeLinecap="round"
                  />
                </g>
              );
            })}
        </svg>
      </div>
    );
  }
}
