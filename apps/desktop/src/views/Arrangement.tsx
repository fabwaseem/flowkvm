import { FloppyDiskIcon, RefreshIcon } from "@hugeicons/core-free-icons";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Ico, InfoBar, Tag, Toggle } from "@/components/ui/fluent";
import {
  api,
  errorText,
  type DisabledEdge,
  type LayoutMachine,
  type Side,
  type StatusSnapshot,
  type WorldRect,
} from "@/lib/api";
import type { Push } from "@/lib/hooks";

/** Must match LayoutOptions::adjacency_tolerance default in the engine. */
const TOLERANCE = 8;
const SNAP_PX = 14;
const CANVAS_H = 470;

interface WRect {
  machine: string;
  monitor: string;
  index: number;
  host: boolean;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface EdgeEnd {
  machine: string;
  monitor: string;
  side: Side;
}

interface Link {
  key: string;
  a: EdgeEnd;
  b: EdgeEnd;
  /** Across a gap (only with "reach across gaps"). */
  gap: boolean;
  // Segment on each screen's edge, in world coordinates.
  sa: [number, number, number, number];
  sb: [number, number, number, number];
}

/** What a pointer drag moves: one screen, or every screen of a PC. */
interface Drag {
  machine: string;
  index: number | null;
  px: number;
  py: number;
  start: WorldRect[];
  /** The PC's origin when the drag started. */
  ox: number;
  oy: number;
}

function worldRects(machines: LayoutMachine[]): WRect[] {
  return machines.flatMap((m) =>
    m.monitors.map((mon, i) => {
      const r = m.world[i] ?? { x: m.x + mon.x, y: m.y + mon.y, w: mon.width, h: mon.height };
      return { machine: m.id, monitor: mon.id, index: i, host: m.is_host, x: r.x, y: r.y, w: r.w, h: r.h };
    }),
  );
}

/** Pairs of screens the pointer crosses between. Same rules as the engine's Layout::link_at:
 *  touching edges of different PCs (or of the same other PC), and with `gaps` the nearest
 *  screen across a gap. The host's own screens are left to its OS. */
function computeLinks(rects: WRect[], gaps: boolean): Link[] {
  const out = new Map<string, Link>();
  const add = (a: WRect, b: WRect, sideA: Side, sideB: Side, gap: boolean) => {
    const vertical = sideA === "left" || sideA === "right";
    const lo = vertical ? Math.max(a.y, b.y) : Math.max(a.x, b.x);
    const hi = vertical ? Math.min(a.y + a.h, b.y + b.h) : Math.min(a.x + a.w, b.x + b.w);
    if (hi <= lo) return;
    const edge = (r: WRect, s: Side): [number, number, number, number] => {
      if (s === "left") return [r.x, lo, r.x, hi];
      if (s === "right") return [r.x + r.w, lo, r.x + r.w, hi];
      if (s === "top") return [lo, r.y, hi, r.y];
      return [lo, r.y + r.h, hi, r.y + r.h];
    };
    const ka = `${a.machine}/${a.monitor}/${sideA}`;
    const kb = `${b.machine}/${b.monitor}/${sideB}`;
    const key = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
    if (out.has(key)) return;
    out.set(key, {
      key,
      a: { machine: a.machine, monitor: a.monitor, side: sideA },
      b: { machine: b.machine, monitor: b.monitor, side: sideB },
      gap,
      sa: edge(a, sideA),
      sb: edge(b, sideB),
    });
  };
  const sides: [Side, Side][] = [
    ["right", "left"],
    ["left", "right"],
    ["bottom", "top"],
    ["top", "bottom"],
  ];
  for (const a of rects) {
    for (const [side, opp] of sides) {
      const vertical = side === "left" || side === "right";
      let best: { gap: number; r: WRect }[] = [];
      for (const b of rects) {
        if (a === b) continue;
        const overlap = vertical
          ? Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
          : Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
        if (overlap <= 0) continue;
        const gap =
          side === "right" ? b.x - (a.x + a.w) : side === "left" ? a.x - (b.x + b.w) : side === "bottom" ? b.y - (a.y + a.h) : a.y - (b.y + b.h);
        if (gap < -TOLERANCE) continue;
        if (gap > TOLERANCE && !gaps) continue;
        best.push({ gap, r: b });
      }
      if (!best.length) continue;
      best.sort((p, q) => p.gap - q.gap);
      // Touching screens all link; across a gap only the nearest one does.
      const touching = best.filter((c) => c.gap <= TOLERANCE);
      const picks = touching.length ? touching : [best[0]];
      for (const { gap, r: b } of picks) {
        if (a.host && b.host) continue;
        add(a, b, side, opp, gap > TOLERANCE);
      }
    }
  }
  return [...out.values()];
}

const sameEdge = (d: DisabledEdge, e: EdgeEnd) => d.machine_id === e.machine && d.monitor_id === e.monitor && d.side === e.side;

/** Keep only crossings that were turned off as a pair (both edges of a current link). A single
 *  leftover edge from an older arrangement would silently turn off whatever touches it now. */
function pruneDisabled(disabled: DisabledEdge[], links: Link[]): DisabledEdge[] {
  return disabled.filter((d) =>
    links.some((l) => (sameEdge(d, l.a) && disabled.some((o) => sameEdge(o, l.b))) || (sameEdge(d, l.b) && disabled.some((o) => sameEdge(o, l.a)))),
  );
}

function overlaps(rects: WRect[]): boolean {
  for (const a of rects)
    for (const b of rects) {
      if (a === b || (a.host && b.host)) continue;
      if (a.x < b.x + b.w - 1 && b.x < a.x + a.w - 1 && a.y < b.y + b.h - 1 && b.y < a.y + a.h - 1) return true;
    }
  return false;
}

const scaleText = (dpi: number) => `${Math.round((dpi / 96) * 100)}%`;

export function Arrangement({ status, push }: { status: StatusSnapshot; push: Push }) {
  const [machines, setMachines] = useState<LayoutMachine[]>([]);
  const [disabled, setDisabled] = useState<DisabledEdge[]>([]);
  const [crossGaps, setCrossGaps] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [width, setWidth] = useState(900);
  const [fit, setFit] = useState({ x0: 0, y0: 0, scale: 0.1 });
  const box = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);

  const load = useCallback(async () => {
    try {
      const l = await api.layout();
      setMachines(l.machines);
      const links = computeLinks(worldRects(l.machines), l.cross_gaps);
      const kept = pruneDisabled(l.disabled_edges, links);
      setDisabled(kept);
      setCrossGaps(l.cross_gaps);
      // Stale turned-off edges were dropped: offer to save the cleaned-up layout.
      setDirty(kept.length !== l.disabled_edges.length);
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
  const links = useMemo(() => computeLinks(rects, crossGaps), [rects, crossGaps]);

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
  const isHost = status.role === "host";

  const startDrag = (e: React.PointerEvent, m: LayoutMachine, index: number | null) => {
    if (m.is_host || !isHost) return;
    e.stopPropagation();
    (e.target as Element).setPointerCapture(e.pointerId);
    drag.current = { machine: m.id, index, px: e.clientX, py: e.clientY, start: m.world.map((r) => ({ ...r })), ox: m.x, oy: m.y };
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    let dx = Math.round((e.clientX - d.px) / fit.scale);
    let dy = Math.round((e.clientY - d.py) / fit.scale);
    const moving = d.start.map((_, i) => (d.index === null || d.index === i ? i : -1)).filter((i) => i >= 0);
    // Snap the moved screens' edges to every other screen's edges.
    const others = rects.filter((r) => !(r.machine === d.machine && moving.includes(r.index)));
    const thr = SNAP_PX / fit.scale;
    let bestX: number | null = null;
    let bestY: number | null = null;
    for (const i of moving) {
      const s = d.start[i];
      const L = s.x + dx;
      const R = L + s.w;
      const T = s.y + dy;
      const B = T + s.h;
      for (const o of others) {
        for (const [from, to] of [
          [L, o.x + o.w],
          [R, o.x],
          [L, o.x],
          [R, o.x + o.w],
        ]) {
          const v = to - from;
          if (Math.abs(v) < thr && (bestX === null || Math.abs(v) < Math.abs(bestX))) bestX = v;
        }
        for (const [from, to] of [
          [T, o.y + o.h],
          [B, o.y],
          [T, o.y],
          [B, o.y + o.h],
        ]) {
          const v = to - from;
          if (Math.abs(v) < thr && (bestY === null || Math.abs(v) < Math.abs(bestY))) bestY = v;
        }
      }
    }
    if (bestX !== null) dx += bestX;
    if (bestY !== null) dy += bestY;
    setMachines((ms) =>
      ms.map((m) => {
        if (m.id !== d.machine) return m;
        const world = d.start.map((r, i) => (moving.includes(i) ? { ...r, x: r.x + dx, y: r.y + dy } : m.world[i]));
        // Moving the whole PC moves its origin too (used for screens added later).
        const whole = d.index === null;
        return { ...m, world, x: whole ? d.ox + dx : m.x, y: whole ? d.oy + dy : m.y };
      }),
    );
    setDirty(true);
  };

  /** Arrow keys move a screen (or with the name, the whole PC): 10 px, 100 with Shift. */
  const nudge = (e: React.KeyboardEvent, m: LayoutMachine, index: number | null) => {
    if (m.is_host || !isHost) return;
    const step = e.shiftKey ? 100 : 10;
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    if (!d) return;
    e.preventDefault();
    const [dx, dy] = d;
    setMachines((ms) =>
      ms.map((x) => {
        if (x.id !== m.id) return x;
        const world = x.world.map((r, i) => (index === null || index === i ? { ...r, x: r.x + dx, y: r.y + dy } : r));
        return { ...x, world, x: index === null ? x.x + dx : x.x, y: index === null ? x.y + dy : x.y };
      }),
    );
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
    const host = (e: EdgeEnd) => ({ machine_id: e.machine, monitor_id: e.monitor, side: e.side });
    setDisabled((ds) => (isDisabled ? ds.filter((d) => !sameEdge(d, l.a) && !sameEdge(d, l.b)) : [...ds, host(l.a), host(l.b)]));
    setDirty(true);
  };

  const save = async () => {
    try {
      await api.saveLayout(
        machines
          .filter((m) => !m.is_host)
          .map((m) => ({
            id: m.id,
            x: m.x,
            y: m.y,
            screens: m.monitors.map((mon, i) => ({ monitor_id: mon.id, x: m.world[i]?.x ?? m.x + mon.x, y: m.world[i]?.y ?? m.y + mon.y })),
          })),
        pruneDisabled(disabled, links),
        crossGaps,
      );
      setDirty(false);
      push("success", "Screen layout applied");
    } catch (e) {
      push("error", errorText(e));
    }
  };

  const activeLinks = links.filter((l) => !disabled.some((d) => sameEdge(d, l.a) || sameEdge(d, l.b)));
  const hasOverlap = overlaps(rects);
  const multiScreen = machines.some((m) => !m.is_host && m.monitors.length > 1);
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
          Drag the other PCs' screens to match where they sit on your desk.
          {multiScreen ? " Drag a screen to move it on its own, or a PC's name to move all its screens." : ""} The pointer crosses where screens touch; click a highlighted edge to turn that crossing off.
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
        {crossGaps && (
          <span className="flex items-center gap-2">
            <span className="inline-block h-1 w-5 rounded bg-accent opacity-50" /> across a gap
          </span>
        )}
        <span className="flex items-center gap-2">
          <span className="inline-block h-0 w-5 border-t-2 border-dashed border-fg-3" /> turned off
        </span>
        <span>Edges snap together while dragging.</span>
        <span className="ml-auto flex items-center gap-3" title="Moving off a screen edge also reaches a screen that lines up with it further away, not only one that touches it.">
          <span className="text-body text-fg">Reach screens across gaps</span>
          <Toggle
            checked={crossGaps}
            showState={false}
            label="Reach screens across gaps"
            onChange={(v) => {
              setCrossGaps(v);
              setDirty(true);
            }}
          />
        </span>
      </div>
      {hasOverlap && <InfoBar severity="warning">Some screens overlap. Move them apart so their edges touch.</InfoBar>}
      {machines.length > 1 && links.length === 0 && (
        <InfoBar severity="warning">
          No screens touch, so the pointer can't cross. Drag a screen against an edge of this PC's screens{crossGaps ? "" : ", or turn on Reach screens across gaps"}.
        </InfoBar>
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
        <svg width={width} height={CANVAS_H} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onPointerCancel={onPointerUp} className="block touch-none">
          {machines.map((m) => {
            const mr = rects.filter((r) => r.machine === m.id);
            if (!mr.length) return null;
            const draggable = isHost && !m.is_host;
            const mine = m.is_host;
            // Name above the screen that is highest (then leftmost).
            const top = [...mr].sort((a, b) => a.y - b.y || a.x - b.x)[0];
            return (
              <g key={m.id} opacity={m.connected || m.is_host ? 1 : 0.5}>
                {m.monitors.map((mon, idx) => {
                  const r = mr[idx];
                  const x = sx(r.x);
                  const y = sy(r.y);
                  const w = r.w * fit.scale;
                  const h = r.h * fit.scale;
                  return (
                    <g
                      key={mon.id}
                      onPointerDown={(e) => startDrag(e, m, idx)}
                      onKeyDown={(e) => nudge(e, m, idx)}
                      tabIndex={draggable ? 0 : undefined}
                      role={draggable ? "button" : undefined}
                      aria-label={draggable ? `${m.name}, screen ${idx + 1}. Arrow keys move it; Shift moves further.` : undefined}
                      className="outline-none focus-visible:[&>rect]:stroke-[3px]"
                      style={{ cursor: draggable ? "move" : "default" }}
                    >
                      <title>{draggable ? `${m.name}, screen ${idx + 1}: drag to move this screen` : `${m.name}, screen ${idx + 1}`}</title>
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
                      {w > 40 && h > 30 && (
                        <text
                          x={x + w / 2}
                          y={y + h / 2 + 2}
                          textAnchor="middle"
                          dominantBaseline="middle"
                          fill="var(--fg)"
                          fontSize={Math.min(30, h / 3)}
                          fontWeight={600}
                          fontFamily="var(--font-display)"
                          pointerEvents="none"
                        >
                          {idx + 1}
                        </text>
                      )}
                      {w > 110 && h > 70 && (
                        <text x={x + w / 2} y={y + h - 12} textAnchor="middle" fill="var(--fg-3)" fontSize={11} fontFamily="var(--font-sans)" pointerEvents="none">
                          {mon.width}×{mon.height} · {scaleText(mon.dpi)}
                        </text>
                      )}
                    </g>
                  );
                })}
                <text
                  x={sx(top.x)}
                  y={sy(top.y) - 10}
                  fill="var(--fg)"
                  fontSize={13}
                  fontWeight={600}
                  fontFamily="var(--font-sans)"
                  onPointerDown={(e) => startDrag(e, m, null)}
                  onKeyDown={(e) => nudge(e, m, null)}
                  tabIndex={draggable ? 0 : undefined}
                  role={draggable ? "button" : undefined}
                  aria-label={draggable ? `${m.name}: arrow keys move all its screens` : undefined}
                  className="outline-none focus-visible:underline"
                  style={{ cursor: draggable ? "move" : "default", userSelect: "none" }}
                >
                  <title>{draggable ? `Drag to move all of ${m.name}'s screens` : m.name}</title>
                  {m.name}
                  <tspan fill="var(--fg-3)" fontWeight={400}>
                    {"  "}
                    {m.is_host ? "this PC" : m.connected ? "" : "offline"}
                  </tspan>
                </text>
              </g>
            );
          })}
          {isHost &&
            links.map((l) => {
              const off = disabled.some((d) => sameEdge(d, l.a) || sameEdge(d, l.b));
              const segs = l.gap ? [l.sa, l.sb] : [l.sa];
              return (
                <g
                  key={l.key}
                  onClick={() => toggleLink(l)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      toggleLink(l);
                    }
                  }}
                  tabIndex={0}
                  role="switch"
                  aria-checked={!off}
                  aria-label={off ? "Crossing turned off here" : "Pointer crosses here"}
                  className="outline-none"
                  style={{ cursor: "pointer" }}
                >
                  <title>{off ? "Crossing turned off. Click to turn on." : l.gap ? "Pointer crosses the gap here. Click to turn off." : "Pointer crosses here. Click to turn off."}</title>
                  {segs.map(([x1, y1, x2, y2], i) => (
                    <g key={i}>
                      <line x1={sx(x1)} y1={sy(y1)} x2={sx(x2)} y2={sy(y2)} stroke="transparent" strokeWidth={16} />
                      <line
                        x1={sx(x1)}
                        y1={sy(y1)}
                        x2={sx(x2)}
                        y2={sy(y2)}
                        stroke={off ? "var(--fg-3)" : "var(--accent)"}
                        strokeOpacity={off ? 1 : l.gap ? 0.5 : 1}
                        strokeWidth={off ? 2 : 5}
                        strokeDasharray={off ? "5 5" : undefined}
                        strokeLinecap="round"
                      />
                    </g>
                  ))}
                </g>
              );
            })}
        </svg>
      </div>
    );
  }
}
