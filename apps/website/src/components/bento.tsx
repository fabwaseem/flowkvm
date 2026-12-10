"use client";

import {
  AppleIcon,
  ClipboardIcon,
  ComputerTerminal01Icon,
  DragDropIcon,
  File01Icon,
  Folder01Icon,
  FlashIcon,
  GameController03Icon,
  Image01Icon,
  KeyboardIcon,
  LaptopIcon,
  Layout01Icon,
  TextIcon,
  WindowsNewIcon,
} from "@hugeicons/core-free-icons";
import { AnimatePresence, motion, useInView } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Icon, Reveal, SectionHead } from "./ui";

function Card({ children, className = "", delay = 0 }: { children: React.ReactNode; className?: string; delay?: number }) {
  return (
    <Reveal delay={delay} className={`card group relative overflow-hidden ${className}`}>
      {children}
    </Reveal>
  );
}

function CardText({ icon, title, body }: { icon: typeof FlashIcon; title: string; body: string }) {
  return (
    <div className="p-6 pt-1">
      <div className="flex items-center gap-2.5">
        <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-text">
          <Icon icon={icon} size={17} />
        </span>
        <h3 className="text-[17px] font-semibold tracking-tight">{title}</h3>
      </div>
      <p className="mt-2.5 text-[15px] leading-relaxed text-fg-2">{body}</p>
    </div>
  );
}

/* Screen layout: drag the screens like in the app. */
function LayoutDemo() {
  const box = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(true);
  const screens = [
    { id: "pc", label: "Studio PC", icon: WindowsNewIcon, w: 168, h: 104, x: 0, y: 0, main: true },
    { id: "mac", label: "MacBook", icon: AppleIcon, w: 132, h: 84, x: 176, y: 22 },
    { id: "linux", label: "Linux box", icon: ComputerTerminal01Icon, w: 120, h: 76, x: -128, y: 30 },
  ];
  return (
    <div ref={box} className="dots relative m-3 grid h-64 place-items-center overflow-hidden rounded-[18px] border border-stroke bg-bg-2">
      <div className="relative origin-center scale-[0.62] min-[420px]:scale-[0.8] sm:scale-100" style={{ width: 168, height: 104 }}>
        {screens.map((s) =>
          s.main ? (
            <div key={s.id} className="absolute inset-0 grid place-items-center rounded-xl border-2 border-accent bg-card-2 shadow-[0_10px_40px_-12px_var(--accent-glow)]">
              <div className="flex flex-col items-center gap-1 text-[13px] font-semibold">
                <Icon icon={s.icon} size={18} />
                {s.label}
                <span className="rounded-full bg-accent px-2 py-px text-[10px] font-bold text-on-accent">This PC</span>
              </div>
            </div>
          ) : (
            <motion.div
              key={s.id}
              drag
              dragConstraints={box}
              dragElastic={0.15}
              dragMomentum={false}
              onDrag={(_, info) => setNear(Math.abs(info.offset.x) < 60 && Math.abs(info.offset.y) < 60)}
              onDragEnd={() => setNear(true)}
              whileDrag={{ scale: 1.05, zIndex: 10 }}
              whileHover={{ y: -2 }}
              className="absolute grid cursor-grab place-items-center rounded-xl border border-stroke-2 bg-card-2 text-[12px] font-semibold shadow-[var(--shadow-card)] active:cursor-grabbing"
              style={{ width: s.w, height: s.h, left: s.x, top: s.y }}
            >
              <div className="flex flex-col items-center gap-1 text-fg-2">
                <Icon icon={s.icon} size={16} />
                {s.label}
              </div>
            </motion.div>
          ),
        )}
      </div>
      <div className="absolute bottom-3 left-1/2 max-w-[calc(100%-24px)] -translate-x-1/2 truncate whitespace-nowrap rounded-full border border-stroke bg-card px-3 py-1 text-[12px] text-fg-3">
        {near ? (
          <>
            Drag a screen<span className="hidden sm:inline">. The pointer crosses where they touch.</span>
          </>
        ) : (
          "Let go to place it"
        )}
      </div>
    </div>
  );
}

/* Clipboard: copy on one PC, paste on the other. */
function ClipboardDemo() {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref);
  const kinds = [
    { icon: TextIcon, name: "Text", detail: "Instant", pct: 100 },
    { icon: Image01Icon, name: "Screenshot.png", detail: "2.4 MB", pct: 100 },
    { icon: Folder01Icon, name: "Project files", detail: "1.2 GB", pct: 0 },
  ];
  const [k, setK] = useState(0);
  const [pct, setPct] = useState(0);
  useEffect(() => {
    if (!inView) return;
    setPct(0);
    const step = setInterval(() => setPct((p) => Math.min(100, p + (k === 0 ? 50 : k === 1 ? 14 : 4))), 80);
    const next = setTimeout(() => setK((n) => (n + 1) % kinds.length), k === 2 ? 3600 : 2200);
    return () => {
      clearInterval(step);
      clearTimeout(next);
    };
  }, [k, inView, kinds.length]);
  const it = kinds[k];
  return (
    <div ref={ref} className="m-3 grid grid-cols-1 items-center gap-3 rounded-[18px] border border-stroke bg-bg-2 p-4 sm:h-64 sm:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]">
      <div className="rounded-xl border border-stroke bg-card-2 p-3">
        <div className="flex items-center gap-1.5 text-[11px] text-fg-3">
          <Icon icon={WindowsNewIcon} size={12} /> Studio PC
        </div>
        <AnimatePresence mode="wait">
          <motion.div key={k} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="mt-3 flex items-center gap-2 rounded-lg bg-surface-2 p-2 text-[13px] font-medium">
            <Icon icon={it.icon} size={16} className="text-accent-text" />
            <span className="truncate">{it.name}</span>
          </motion.div>
        </AnimatePresence>
        <div className="mt-2 flex items-center gap-1.5 text-[11px] text-fg-3">
          <span className="kbd !h-6 !min-w-0 !px-1.5 !text-[10px]">Ctrl</span>+<span className="kbd !h-6 !min-w-0 !px-1.5 !text-[10px]">C</span>
        </div>
      </div>
      <div className="relative mx-auto h-8 w-px bg-stroke-2 sm:hidden">
        <motion.span key={k} className="absolute -left-1 size-2 rounded-full bg-accent shadow-[0_0_12px_var(--accent)]" initial={{ top: 0 }} animate={{ top: "100%" }} transition={{ duration: 0.8, repeat: Infinity, ease: "easeInOut" }} />
      </div>
      <div className="relative hidden h-px w-10 bg-stroke-2 sm:block md:w-16">
        <motion.span key={k} className="absolute -top-1 size-2 rounded-full bg-accent shadow-[0_0_12px_var(--accent)]" initial={{ left: 0 }} animate={{ left: "100%" }} transition={{ duration: 0.8, repeat: Infinity, ease: "easeInOut" }} />
      </div>
      <div className="rounded-xl border border-stroke bg-card-2 p-3">
        <div className="flex items-center gap-1.5 text-[11px] text-fg-3">
          <Icon icon={AppleIcon} size={12} /> MacBook
        </div>
        <div className="mt-3 rounded-lg bg-surface-2 p-2">
          <div className="flex items-center justify-between gap-2 whitespace-nowrap text-[12px]">
            <span className="font-medium">{pct >= 100 ? "Pasted" : "Pasting…"}</span>
            <span className="tabular-nums text-fg-3">{it.detail}</span>
          </div>
          <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-stroke">
            <motion.div className="h-full rounded-full bg-accent" animate={{ width: `${pct}%` }} transition={{ duration: 0.15 }} />
          </div>
        </div>
        <div className="mt-2 flex items-center gap-1.5 text-[11px] text-fg-3">
          <span className="kbd !h-6 !min-w-0 !px-1.5 !text-[10px]">⌘</span>+<span className="kbd !h-6 !min-w-0 !px-1.5 !text-[10px]">V</span>
        </div>
      </div>
    </div>
  );
}

/* Latency: only input travels, so the delay stays tiny. */
function LatencyDemo() {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref);
  const [bars, setBars] = useState(() => Array.from({ length: 28 }, (_, i) => 0.25 + ((i * 37) % 10) / 40));
  useEffect(() => {
    if (!inView) return;
    const id = setInterval(() => setBars((b) => [...b.slice(1), 0.18 + Math.random() * 0.35]), 260);
    return () => clearInterval(id);
  }, [inView]);
  return (
    <div ref={ref} className="m-3 flex h-64 flex-col justify-between rounded-[18px] border border-stroke bg-bg-2 p-5">
      <div>
        <div className="text-[12px] font-medium uppercase tracking-wider text-fg-3">Added by FlowKVM</div>
        <div className="mt-1 flex items-baseline gap-2">
          <span className="text-grad text-6xl font-bold tracking-tighter">&lt;1</span>
          <span className="text-xl font-semibold text-fg-2">ms</span>
        </div>
      </div>
      <div className="flex h-20 items-end gap-[3px]">
        {bars.map((v, i) => (
          <motion.div key={i} layout className="flex-1 rounded-t-[3px] bg-accent/80" style={{ height: `${v * 100}%`, opacity: 0.35 + (i / bars.length) * 0.65 }} />
        ))}
      </div>
      <div className="flex justify-between text-[11px] text-fg-3">
        <span>Keyboard and mouse only, never video</span>
        <span>Wi-Fi or wired</span>
      </div>
    </div>
  );
}

/* Hotkeys: jump straight to a PC. */
function HotkeyDemo() {
  const pcs = [
    { n: 1, label: "Studio PC", icon: WindowsNewIcon },
    { n: 2, label: "MacBook", icon: LaptopIcon },
    { n: 3, label: "Linux box", icon: ComputerTerminal01Icon },
  ];
  const [on, setOn] = useState(0);
  useEffect(() => {
    const id = setInterval(() => setOn((n) => (n + 1) % pcs.length), 1600);
    return () => clearInterval(id);
  }, [pcs.length]);
  return (
    <div className="m-3 flex h-64 flex-col items-center justify-center gap-5 rounded-[18px] border border-stroke bg-bg-2 p-5">
      <div className="flex items-center gap-1.5">
        <span className="kbd">Ctrl</span>
        <span className="text-fg-3">+</span>
        <span className="kbd">Alt</span>
        <span className="text-fg-3">+</span>
        <AnimatePresence mode="wait">
          <motion.span key={on} initial={{ y: -8, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: 8, opacity: 0 }} className="kbd !border-accent !text-accent-text">
            {on + 1}
          </motion.span>
        </AnimatePresence>
      </div>
      <div className="w-full max-w-[220px] space-y-1.5">
        {pcs.map((p, i) => (
          <div key={p.n} className={`flex items-center gap-2.5 rounded-xl px-3 py-2 text-[13px] transition-colors duration-300 ${i === on ? "bg-accent-soft font-semibold text-fg" : "text-fg-3"}`}>
            <Icon icon={p.icon} size={16} />
            {p.label}
            {i === on && <motion.span layoutId="here" className="ml-auto size-2 rounded-full bg-accent shadow-[0_0_8px_var(--accent)]" />}
          </div>
        ))}
      </div>
    </div>
  );
}

/* Stay on this PC: full-screen games keep the pointer. */
function StayDemo() {
  const [game, setGame] = useState(false);
  useEffect(() => {
    const id = setInterval(() => setGame((g) => !g), 2400);
    return () => clearInterval(id);
  }, []);
  return (
    <div className="m-3 flex h-64 flex-col justify-center gap-4 rounded-[18px] border border-stroke bg-bg-2 p-5">
      <motion.div animate={{ background: game ? "linear-gradient(135deg,#1b2a0a,#0d1a1a)" : "var(--card-2)" }} className="relative grid h-28 place-items-center overflow-hidden rounded-xl border border-stroke">
        <AnimatePresence mode="wait">
          {game ? (
            <motion.div key="g" initial={{ scale: 0.8, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} exit={{ opacity: 0 }} className="flex items-center gap-2 font-semibold text-white">
              <Icon icon={GameController03Icon} size={22} className="text-[#cfff1a]" /> Full-screen game
            </motion.div>
          ) : (
            <motion.div key="d" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="text-[13px] text-fg-3">
              Desktop
            </motion.div>
          )}
        </AnimatePresence>
      </motion.div>
      <div className="flex items-center justify-between rounded-xl border border-stroke bg-card-2 px-4 py-3">
        <div>
          <div className="text-[14px] font-semibold">Stay on this PC</div>
          <div className="text-[12px] text-fg-3">{game ? "On while the game is full-screen" : "Edges switch PCs"}</div>
        </div>
        <div className={`relative h-6 w-11 rounded-full transition-colors duration-300 ${game ? "bg-accent" : "bg-stroke-2"}`}>
          <motion.span animate={{ x: game ? 22 : 3 }} className={`absolute top-[3px] size-[18px] rounded-full ${game ? "bg-on-accent" : "bg-fg-3"}`} />
        </div>
      </div>
    </div>
  );
}

export function Bento() {
  return (
    <section id="features" className="relative mx-auto max-w-6xl px-5 py-20 sm:py-28">
      <SectionHead
        chip="Feels like one computer"
        chipIcon={FlashIcon}
        title={
          <>
            Your desk, <span className="text-grad">without the seams.</span>
          </>
        }
        sub="FlowKVM sends only keyboard and mouse events, so the next PC feels plugged in. Everything else you'd expect from one computer comes along."
      />
      <div className="mt-16 grid gap-4 md:grid-cols-2 lg:grid-cols-3">
        <Card className="md:col-span-2 lg:col-span-2">
          <LayoutDemo />
          <CardText icon={Layout01Icon} title="Arrange screens like they sit on your desk" body="Every monitor of every PC, side by side or stacked, mixed sizes and scaling. Move the pointer across the edge where two screens touch." />
        </Card>
        <Card delay={0.08}>
          <LatencyDemo />
          <CardText icon={FlashIcon} title="No lag you can feel" body="A Rust engine handles input on its own thread, with no polling and nothing in the way." />
        </Card>
        <Card>
          <HotkeyDemo />
          <CardText icon={KeyboardIcon} title="Jump with a shortcut" body="Ctrl+Alt+1, 2, 3 goes straight to a PC. Edge rules stop accidental switches." />
        </Card>
        <Card delay={0.08} className="md:col-span-2 lg:col-span-2">
          <ClipboardDemo />
          <CardText icon={ClipboardIcon} title="One clipboard for every PC" body="Copy text, screenshots, files or whole folders on one PC and paste on another. Files copy when you paste them, with progress on both screens." />
        </Card>
        <Card className="md:col-span-2 lg:col-span-1">
          <StayDemo />
          <CardText icon={GameController03Icon} title="Stays put in games" body="Full-screen apps keep the pointer, so a flick of the mouse never leaves your game." />
        </Card>
        <Card delay={0.08} className="md:col-span-2 lg:col-span-2">
          <div className="m-3 flex h-64 flex-col items-center justify-center gap-4 overflow-hidden rounded-[18px] border border-stroke bg-bg-2 px-6 sm:flex-row sm:gap-6">
            <motion.div animate={{ x: [0, 120, 120, 0], opacity: [1, 1, 0, 0] }} transition={{ duration: 3.2, repeat: Infinity, times: [0, 0.45, 0.5, 1], ease: "easeInOut" }} className="hidden items-center gap-2 sm:flex rounded-xl border border-stroke-2 bg-card-2 px-3 py-2 text-[13px] font-medium shadow-[var(--shadow-card)]">
              <Icon icon={File01Icon} size={16} className="text-accent-text" /> Report.pdf
            </motion.div>
            <motion.div animate={{ y: [0, 56, 56, 0], opacity: [1, 1, 0, 0] }} transition={{ duration: 3.2, repeat: Infinity, times: [0, 0.45, 0.5, 1], ease: "easeInOut" }} className="flex items-center gap-2 rounded-xl border border-stroke-2 bg-card-2 px-3 py-2 text-[13px] font-medium shadow-[var(--shadow-card)] sm:hidden">
              <Icon icon={File01Icon} size={16} className="text-accent-text" /> Report.pdf
            </motion.div>
            <div className="h-px w-40 shrink-0 bg-gradient-to-r from-transparent via-accent to-transparent sm:h-40 sm:w-px sm:bg-gradient-to-b" />
            <div className="text-center sm:text-left">
              <div className="text-[12px] uppercase tracking-wider text-fg-3">Drop zone</div>
              <div className="mt-1 text-lg font-semibold">Drag files across the edge</div>
              <div className="mx-auto mt-1 max-w-[220px] text-[13px] text-fg-3 sm:mx-0">Or send them from Explorer and Finder with Send to FlowKVM.</div>
            </div>
          </div>
          <CardText icon={DragDropIcon} title="Drag and drop between PCs" body="Grab a file on one screen, carry it over the edge and drop it on the other. It lands in a safe folder, encrypted on the way." />
        </Card>
      </div>
    </section>
  );
}
