"use client";

import {
  ClipboardIcon,
  Image01Icon,
  KeyboardIcon,
  MonitorIcon,
  Presentation01Icon,
  SmartphoneIcon,
  Touch01Icon,
  PowerIcon,
  VolumeHighIcon,
  Mouse01Icon,
  WindowsNewIcon,
  ArrowLeft01Icon,
  ArrowRight01Icon,
} from "@hugeicons/core-free-icons";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { Icon, Reveal, SectionHead } from "./ui";

const MODES = [
  { id: "pad", label: "Trackpad", icon: Touch01Icon },
  { id: "slides", label: "Presenter", icon: Presentation01Icon },
  { id: "screen", label: "Screen", icon: MonitorIcon, isNew: true },
] as const;

type Mode = (typeof MODES)[number]["id"];

function PadScreen() {
  return (
    <div className="flex h-full flex-col gap-3 p-4">
      <div className="flex items-center justify-between text-[11px] text-white/50">
        <span className="flex items-center gap-1.5">
          <Icon icon={WindowsNewIcon} size={12} /> Studio PC
        </span>
        <span className="flex items-center gap-1">
          <span className="size-1.5 rounded-full bg-[#cfff1a]" /> Connected
        </span>
      </div>
      <div className="relative flex-1 overflow-hidden rounded-2xl border border-white/8 bg-white/[0.03]">
        <div className="dots absolute inset-0" />
        <motion.div
          className="absolute size-11 rounded-full border border-[#cfff1a]/60 bg-[#cfff1a]/20 shadow-[0_0_30px_rgba(207,255,26,0.4)]"
          animate={{ left: ["20%", "62%", "48%", "25%", "20%"], top: ["60%", "30%", "62%", "38%", "60%"] }}
          transition={{ duration: 6, repeat: Infinity, ease: "easeInOut" }}
        />
        <div className="absolute bottom-2 left-1/2 -translate-x-1/2 text-[10px] text-white/35">Two fingers to scroll</div>
      </div>
      <div className="grid grid-cols-2 gap-2">
        <div className="h-10 rounded-xl bg-white/[0.06]" />
        <div className="h-10 rounded-xl bg-white/[0.06]" />
      </div>
      <div className="grid grid-cols-4 gap-2 text-white/70">
        {[KeyboardIcon, VolumeHighIcon, ClipboardIcon, PowerIcon].map((ic, i) => (
          <div key={i} className="grid h-10 place-items-center rounded-xl bg-white/[0.06]">
            <Icon icon={ic} size={16} />
          </div>
        ))}
      </div>
    </div>
  );
}

function SlidesScreen() {
  const [slide, setSlide] = useState(3);
  useEffect(() => {
    const id = setInterval(() => setSlide((s) => (s >= 12 ? 3 : s + 1)), 1800);
    return () => clearInterval(id);
  }, []);
  return (
    <div className="flex h-full flex-col gap-3 p-4">
      <div className="text-center text-[11px] text-white/50">Presentation</div>
      <div className="relative grid flex-1 place-items-center overflow-hidden rounded-2xl bg-gradient-to-br from-[#1d2a0b] to-[#0f1a18]">
        <AnimatePresence mode="wait">
          <motion.div key={slide} initial={{ opacity: 0, x: 20 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -20 }} className="text-center">
            <div className="text-[11px] uppercase tracking-widest text-white/40">Slide</div>
            <div className="text-5xl font-bold text-white">{slide}</div>
          </motion.div>
        </AnimatePresence>
        <motion.div className="absolute size-3 rounded-full bg-[#ff3b3b] shadow-[0_0_16px_4px_rgba(255,59,59,0.7)]" animate={{ left: ["30%", "70%", "50%", "30%"], top: ["30%", "45%", "70%", "30%"] }} transition={{ duration: 5, repeat: Infinity, ease: "easeInOut" }} />
      </div>
      <div className="text-center font-mono text-sm text-white/70">12:48</div>
      <div className="grid grid-cols-2 gap-2">
        <div className="grid h-16 place-items-center rounded-2xl bg-white/[0.06] text-white/70">
          <Icon icon={ArrowLeft01Icon} size={22} />
        </div>
        <div className="grid h-16 place-items-center rounded-2xl bg-[#cfff1a] text-[#151b00]">
          <Icon icon={ArrowRight01Icon} size={22} />
        </div>
      </div>
      <div className="rounded-xl bg-white/[0.06] py-2 text-center text-[11px] text-white/60">Hold for the laser pointer</div>
    </div>
  );
}

function ScreenScreen() {
  return (
    <div className="flex h-full flex-col gap-3 p-4">
      <div className="flex items-center justify-between text-[11px] text-white/50">
        <span>Screen 1 · 3840×2160</span>
        <span className="rounded-full bg-[#cfff1a] px-1.5 text-[9px] font-bold text-[#151b00]">LIVE</span>
      </div>
      <div className="relative flex-1 overflow-hidden rounded-2xl border border-white/8 bg-[#0e0e0e]">
        <div className="absolute inset-x-0 top-[22%] mx-2 aspect-video overflow-hidden rounded-md bg-[radial-gradient(120%_80%_at_20%_0%,#232a12_0%,#151515_55%)]">
          <div className="flex h-full gap-1 p-1.5">
            <div className="w-1/4 rounded-sm bg-white/[0.06]" />
            <div className="flex-1 space-y-1 rounded-sm bg-white/[0.06] p-1.5">
              {[90, 70, 80, 50].map((w, i) => (
                <div key={i} className="h-1 rounded-full bg-white/15" style={{ width: `${w}%` }} />
              ))}
            </div>
          </div>
          <motion.div className="absolute size-5 rounded-full border border-white/70 bg-white/20" animate={{ scale: [0.6, 1.4, 0.6], opacity: [0.9, 0, 0.9], left: ["40%", "40%", "65%"], top: ["40%", "40%", "60%"] }} transition={{ duration: 2.4, repeat: Infinity }} />
        </div>
        <div className="absolute inset-x-0 bottom-3 text-center text-[10px] text-white/40">Tap to click · hold to right-click</div>
      </div>
      <div className="flex gap-2">
        <div className="flex-1 rounded-xl bg-[#cfff1a] py-2 text-center text-[11px] font-semibold text-[#151b00]">Screen 1</div>
        <div className="flex-1 rounded-xl bg-white/[0.06] py-2 text-center text-[11px] text-white/60">Screen 2</div>
      </div>
    </div>
  );
}

const PERKS = [
  { icon: Touch01Icon, title: "Every trackpad gesture", body: "Tap, drag, scroll, pinch and three-finger swipes, on whichever PC has the pointer." },
  { icon: KeyboardIcon, title: "Type live", body: "Your phone's keyboard, voice typing included, types on the PC as you go." },
  { icon: Presentation01Icon, title: "Presenter and laser pointer", body: "Next slide, previous slide, a timer and a red laser dot on the big screen." },
  { icon: Mouse01Icon, title: "Air mouse", body: "Point the phone at the screen and move it to move the pointer." },
  { icon: MonitorIcon, title: "Your phone as a screen", body: "See a PC's screen on the phone and use it by touch. New in 0.9.4." },
  { icon: Image01Icon, title: "Photos and files to the PC", body: "Send pictures from the phone and copy text both ways." },
];

export function Phone() {
  const [mode, setMode] = useState<Mode>("pad");
  const [auto, setAuto] = useState(true);
  useEffect(() => {
    if (!auto) return;
    const id = setTimeout(() => setMode((m) => MODES[(MODES.findIndex((x) => x.id === m) + 1) % MODES.length].id), 5000);
    return () => clearTimeout(id);
  }, [mode, auto]);

  return (
    <section id="phone" className="px-3 py-8">
      <div className="panel relative mx-auto max-w-[1400px] overflow-hidden rounded-[28px] px-5 py-16 sm:rounded-[36px] sm:py-24">
        <div className="glow -right-24 top-10 h-[420px] w-[420px] bg-[var(--accent-glow)]" />
        <div className="glow -left-24 bottom-0 h-[380px] w-[380px] bg-[#3fe0a8]/15" />
        <div className="relative mx-auto grid max-w-6xl grid-cols-1 items-center gap-16 lg:grid-cols-[1.1fr_1fr] [&>*]:min-w-0">
          <div>
            <SectionHead
              align="left"
              chip="FlowKVM Remote"
              chipIcon={SmartphoneIcon}
              title={
                <>
                  Your phone is <span className="text-grad">a remote, too.</span>
                </>
              }
              sub="Open it in your phone's browser, no app needed, or get the FlowKVM Remote app for Android. It controls whichever PC you point it at, and crosses screens at the edge like your mouse does."
            />
            <div className="mt-10 grid gap-x-6 gap-y-5 sm:grid-cols-2">
              {PERKS.map((p, i) => (
                <Reveal key={p.title} delay={i * 0.05}>
                  <div className="flex items-center gap-2.5">
                    <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-text">
                      <Icon icon={p.icon} size={16} />
                    </span>
                    <div className="font-semibold">{p.title}</div>
                  </div>
                  <div className="mt-2 text-[14px] leading-relaxed text-fg-2">{p.body}</div>
                </Reveal>
              ))}
            </div>
          </div>
          <Reveal className="flex flex-col items-center">
            <div className="mb-6 flex gap-1 rounded-full border border-stroke bg-card p-1 shadow-[var(--shadow-card)]">
              {MODES.map((m) => (
                <button
                  key={m.id}
                  onClick={() => {
                    setMode(m.id);
                    setAuto(false);
                  }}
                  className={`relative flex items-center gap-1.5 rounded-full px-3 py-2 text-[13px] font-medium transition sm:px-4 sm:text-sm ${mode === m.id ? "text-[#151b00]" : "text-fg-3 hover:text-fg"}`}
                >
                  {mode === m.id && <motion.span layoutId="mode" className="absolute inset-0 rounded-full bg-[#cfff1a]" transition={{ type: "spring", bounce: 0.2, duration: 0.5 }} />}
                  <span className="relative flex items-center gap-1.5">
                    <Icon icon={m.icon} size={15} className="hidden min-[400px]:block" />
                    {m.label}
                    {"isNew" in m && <span className={`rounded-full px-1.5 text-[9px] font-bold ${mode === m.id ? "bg-[#151b00] text-[#cfff1a]" : "bg-[#cfff1a] text-[#151b00]"}`}>NEW</span>}
                  </span>
                </button>
              ))}
            </div>
            <div className="relative">
              <div className="absolute -inset-10 rounded-full bg-[var(--accent-glow)] blur-3xl" />
              <div className="relative h-[520px] w-[256px] rounded-[44px] sm:h-[560px] sm:w-[276px] sm:rounded-[48px] border border-white/15 bg-[#0a0a0a] p-3 shadow-[0_40px_120px_-30px_rgba(0,0,0,0.9),inset_0_0_0_2px_#1f1f1f]">
                <div className="absolute left-1/2 top-5 z-10 h-6 w-24 -translate-x-1/2 rounded-full bg-black" />
                <div className="h-full overflow-hidden rounded-[38px] bg-[#141414] pt-10">
                  <AnimatePresence mode="wait">
                    <motion.div key={mode} initial={{ opacity: 0, scale: 0.97 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.97 }} transition={{ duration: 0.3 }} className="h-full">
                      {mode === "pad" ? <PadScreen /> : mode === "slides" ? <SlidesScreen /> : <ScreenScreen />}
                    </motion.div>
                  </AnimatePresence>
                </div>
              </div>
            </div>
          </Reveal>
        </div>
      </div>
    </section>
  );
}
