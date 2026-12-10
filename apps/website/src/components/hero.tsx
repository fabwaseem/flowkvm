"use client";

import { AppleIcon, ArrowDown01Icon, CheckmarkCircle02Icon, File01Icon, KeyboardIcon, SquareLock02Icon, Tick02Icon, WindowsNewIcon } from "@hugeicons/core-free-icons";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { mb, useRelease } from "@/lib/release";
import { DownloadButton } from "./nav";
import { Button, Icon } from "./ui";

/* ---------------------------------------------------------------- the demo */

type Step = { x: number; y: number; on: "pc" | "mac"; ms: number; click?: boolean; edge?: boolean; type?: boolean; copy?: boolean; paste?: boolean };

// Where the pointer is (percent of the stage) and what happens, step by step, then again.
const STEPS: Step[] = [
  { x: 24, y: 58, on: "pc", ms: 1300 },
  { x: 47.6, y: 42, on: "pc", ms: 900, edge: true },
  { x: 58, y: 44, on: "mac", ms: 650 },
  { x: 71, y: 47, on: "mac", ms: 700, click: true },
  { x: 71, y: 47, on: "mac", ms: 2300, type: true },
  { x: 86, y: 33, on: "mac", ms: 1100, copy: true },
  { x: 52.4, y: 40, on: "mac", ms: 900, edge: true },
  { x: 30, y: 44, on: "pc", ms: 700 },
  { x: 30, y: 44, on: "pc", ms: 1900, paste: true },
];

const TYPED = "Hi Sam, the deck is ready. Sent from my desktop's keyboard.";

function Cursor() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" className="drop-shadow-[0_2px_4px_rgba(0,0,0,0.45)]">
      <path d="M4 2.5 L4 19.5 L8.6 15.4 L11.6 22 L14.6 20.7 L11.7 14.2 L18 14.2 Z" fill="#fff" stroke="#111" strokeWidth="1.4" strokeLinejoin="round" />
    </svg>
  );
}

function HeroDemo() {
  const [i, setI] = useState(0);
  const [typed, setTyped] = useState(0);
  const [file, setFile] = useState<"none" | "copied" | "pasted">("none");
  const step = STEPS[i];

  useEffect(() => {
    const t = setTimeout(() => setI((n) => (n + 1) % STEPS.length), step.ms);
    if (i === 0) {
      setTyped(0);
      setFile("none");
    }
    if (step.copy) setFile("copied");
    if (step.paste) setTimeout(() => setFile("pasted"), 500);
    return () => clearTimeout(t);
  }, [i, step]);

  useEffect(() => {
    if (!step.type) return;
    const id = setInterval(() => setTyped((n) => (n >= TYPED.length ? n : n + 1)), 34);
    return () => clearInterval(id);
  }, [step.type]);

  const onMac = step.on === "mac";

  return (
    <div className="relative mx-auto w-full max-w-[1100px]">
      <div className="glow -top-10 left-[12%] h-56 w-72 bg-[var(--accent-glow)] opacity-60" />
      <div className="glow -bottom-10 right-[10%] h-56 w-80 bg-[#3fe0a8]/20" />
      <div className="relative aspect-[16/11] w-full overflow-hidden rounded-[28px] border border-stroke bg-[linear-gradient(180deg,var(--card),var(--bg-2))] shadow-[var(--shadow-pop)] sm:aspect-[2/1]">
        <div className="dots absolute inset-0 opacity-70" />

        {/* Desktop PC */}
        <div className="absolute left-[3.5%] top-[11%] w-[45%]">
          <Screen active={!onMac} label="Studio PC" os="Windows 11" osIcon={WindowsNewIcon}>
            <div className="flex h-full flex-col">
              <div className="flex-1 p-[4%]">
                <div className="flex h-full gap-[4%]">
                  <div className="hidden w-[26%] flex-col gap-1.5 rounded-lg bg-white/[0.04] p-2 sm:flex">
                    {[70, 55, 80, 45, 60].map((w, k) => (
                      <div key={k} className="h-1.5 rounded-full bg-white/10" style={{ width: `${w}%` }} />
                    ))}
                  </div>
                  <div className="relative flex-1 rounded-lg bg-white/[0.04] p-[5%]">
                    <div className="text-[9px] font-semibold text-white/50 sm:text-[11px]">Launch plan.docx</div>
                    <div className="mt-2 space-y-1.5">
                      {[92, 80, 86, 40].map((w, k) => (
                        <div key={k} className="h-1.5 rounded-full bg-white/10" style={{ width: `${w}%` }} />
                      ))}
                    </div>
                    <AnimatePresence>
                      {file === "pasted" && (
                        <motion.div
                          initial={{ opacity: 0, scale: 0.6, y: 10 }}
                          animate={{ opacity: 1, scale: 1, y: 0 }}
                          exit={{ opacity: 0 }}
                          className="mt-3 inline-flex items-center gap-1.5 rounded-md border border-[#cfff1a]/30 bg-[#cfff1a]/10 px-2 py-1 text-[9px] font-medium text-[#d6ff4d] sm:text-[11px]"
                        >
                          <Icon icon={File01Icon} size={12} /> chart.png pasted
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>
                </div>
              </div>
              <div className="flex h-[11%] items-center justify-center gap-1.5 border-t border-white/5 bg-white/[0.03]">
                {[0, 1, 2, 3, 4].map((k) => (
                  <div key={k} className={`size-2.5 rounded-[3px] ${k === 0 ? "bg-[#60cdff]/70" : "bg-white/15"}`} />
                ))}
              </div>
            </div>
          </Screen>
          <div className="mx-auto h-[7%] w-[12%] bg-gradient-to-b from-white/10 to-white/5" style={{ height: 18 }} />
          <div className="mx-auto h-1.5 w-[30%] rounded-full bg-white/10" />
        </div>

        {/* The edge both screens share */}
        <motion.div
          className="absolute left-1/2 top-[12%] h-[56%] w-px -translate-x-1/2 bg-gradient-to-b from-transparent via-[#cfff1a] to-transparent"
          animate={{ opacity: step.edge ? 1 : 0.12, scaleY: step.edge ? 1 : 0.8 }}
          transition={{ duration: 0.3 }}
        />

        {/* Laptop */}
        <div className="absolute right-[3.5%] top-[17%] w-[42%]">
          <Screen active={onMac} label="MacBook" os="macOS" osIcon={AppleIcon} laptop>
            <div className="flex h-full flex-col">
              <div className="flex h-[9%] items-center gap-2 bg-white/[0.04] px-[4%] text-[8px] text-white/50 sm:text-[10px]">
                <Icon icon={AppleIcon} size={10} /> Notes
              </div>
              <div className="relative flex-1 p-[5%]">
                <div className="h-full rounded-lg bg-[#fffbe6]/[0.06] p-[6%]">
                  <div className="text-[9px] font-semibold text-white/60 sm:text-[11px]">To Sam</div>
                  <div className={`mt-1.5 text-[9px] leading-snug text-white/85 sm:text-[12px] ${step.type || (typed > 0 && typed < TYPED.length) ? "caret" : ""}`}>{TYPED.slice(0, typed)}</div>
                </div>
                <AnimatePresence>
                  {file !== "none" && (
                    <motion.div
                      key={file}
                      initial={file === "copied" ? { opacity: 0, scale: 0.7 } : { opacity: 1 }}
                      animate={file === "copied" ? { opacity: 1, scale: 1 } : { opacity: 0, x: -120, scale: 0.6 }}
                      transition={{ duration: file === "copied" ? 0.35 : 0.6 }}
                      className="absolute right-[6%] top-[4%] flex items-center gap-1.5 rounded-md border border-white/10 bg-[#1f1f1f] px-2 py-1 text-[9px] text-white/80 shadow-lg sm:text-[11px]"
                    >
                      <Icon icon={File01Icon} size={12} className="text-[#cfff1a]" /> chart.png copied
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </div>
          </Screen>
          <div className="relative mx-auto -mt-px h-3 w-[112%] -translate-x-[5.4%] rounded-b-xl bg-gradient-to-b from-[#3a3a3a] to-[#222] sm:h-3.5" />
        </div>

        {/* The pointer, travelling across both */}
        <motion.div
          className="absolute z-20"
          animate={{ left: `${step.x}%`, top: `${step.y}%`, scale: step.click ? [1, 0.85, 1] : 1 }}
          transition={{ duration: step.edge || i === 2 || i === 7 ? 0.55 : 0.75, ease: [0.45, 0, 0.2, 1] }}
        >
          <Cursor />
          {step.click && <span className="absolute left-0 top-0 size-5 rounded-full border-2 border-[#cfff1a]" style={{ animation: "pulse-ring 0.7s ease-out" }} />}
        </motion.div>

        {/* Status */}
        <div className="absolute bottom-[5%] left-1/2 flex -translate-x-1/2 items-center gap-2">
          <motion.div layout className="flex items-center gap-2 rounded-full border border-white/10 bg-[#0d0d0d]/85 px-3 py-1.5 text-[11px] font-medium text-white backdrop-blur sm:text-[13px]">
            <span className="relative flex size-2">
              <span className="absolute inline-flex size-full animate-ping rounded-full bg-[#cfff1a] opacity-60" />
              <span className="relative inline-flex size-2 rounded-full bg-[#cfff1a]" />
            </span>
            Pointer on
            <AnimatePresence mode="wait">
              <motion.span key={step.on} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6 }} className="font-semibold text-[#d6ff4d]">
                {onMac ? "MacBook" : "Studio PC"}
              </motion.span>
            </AnimatePresence>
          </motion.div>
          <AnimatePresence>
            {step.type && (
              <motion.div initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.9 }} className="hidden items-center gap-1.5 rounded-full border border-white/10 bg-[#0d0d0d]/85 px-3 py-1.5 text-[13px] text-white/80 backdrop-blur sm:flex">
                <Icon icon={KeyboardIcon} size={14} /> Your keyboard types here
              </motion.div>
            )}
          </AnimatePresence>
        </div>
        <div className="absolute right-[3%] top-[4%] hidden items-center gap-1.5 rounded-full border border-white/10 bg-[#0d0d0d]/70 px-2.5 py-1 text-[11px] text-white/70 backdrop-blur sm:flex">
          <Icon icon={SquareLock02Icon} size={12} className="text-[#cfff1a]" /> Encrypted, never leaves your network
        </div>
      </div>
    </div>
  );
}

function Screen({ children, active, label, os, osIcon, laptop }: { children: React.ReactNode; active: boolean; label: string; os: string; osIcon: typeof AppleIcon; laptop?: boolean }) {
  return (
    <div className="relative">
      <div className="mb-2 flex items-center gap-1.5 text-[10px] font-medium text-fg-3 sm:text-xs">
        <Icon icon={osIcon} size={12} />
        <span className={active ? "text-fg" : ""}>{label}</span>
        <span className="text-fg-4">· {os}</span>
      </div>
      <motion.div
        animate={{ boxShadow: active ? "0 0 0 2px rgba(207,255,26,0.85), 0 20px 60px -20px rgba(207,255,26,0.35)" : "0 0 0 1px rgba(255,255,255,0.08), 0 20px 50px -25px rgba(0,0,0,0.6)" }}
        transition={{ duration: 0.4 }}
        className={`aspect-[16/10] overflow-hidden bg-[#141414] ${laptop ? "rounded-t-xl border-[5px] border-b-0 border-[#2a2a2a]" : "rounded-xl border-[5px] border-[#1d1d1d]"}`}
      >
        <div className="h-full bg-[radial-gradient(120%_80%_at_20%_0%,#232a12_0%,#151515_55%)]">{children}</div>
      </motion.div>
    </div>
  );
}

/* ---------------------------------------------------------------- the hero */

export function Hero() {
  const { release, size } = useRelease();
  return (
    <section id="top" className="relative overflow-hidden pb-16 pt-14 sm:pt-20">
      <div className="glow left-[-10%] top-[-20%] h-[520px] w-[620px] bg-[var(--accent-glow)] opacity-50" />
      <div className="glow right-[-12%] top-[10%] h-[420px] w-[520px] bg-[#3fe0a8]/10" />
      <div className="relative mx-auto max-w-6xl px-5 text-center">
        <motion.div initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.6 }}>
          <span className="chip">
            <span className="size-1.5 rounded-full bg-accent shadow-[0_0_10px_var(--accent)]" />
            Free and open source<span className="hidden min-[400px]:inline"> · Windows, macOS and Linux</span>
          </span>
        </motion.div>
        <motion.h1
          initial={{ opacity: 0, y: 20 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.8, delay: 0.05, ease: [0.22, 1, 0.36, 1] }}
          className="mx-auto mt-6 max-w-4xl text-[46px] font-bold leading-[0.98] tracking-[-0.045em] sm:text-7xl md:text-[88px]"
        >
          One keyboard.
          <br />
          <span className="text-grad">Every computer.</span>
        </motion.h1>
        <motion.p initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.15 }} className="mx-auto mt-6 max-w-2xl text-lg leading-relaxed text-fg-2 text-pretty sm:text-xl">
          Move the pointer off the edge of your screen and keep working on the next PC or Mac. Your keyboard, mouse, clipboard and files follow it, over your own network, with no lag you can feel.
        </motion.p>
        <motion.div initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.25 }} className="mx-auto mt-9 flex w-full max-w-sm flex-col items-stretch justify-center gap-3 sm:max-w-none sm:flex-row sm:items-center">
          <DownloadButton size="lg" />
          <Button variant="ghost" size="lg" href="#how">
            See how it works <Icon icon={ArrowDown01Icon} size={16} />
          </Button>
        </motion.div>
        <motion.p initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.5 }} className="mt-4 min-h-5 text-[13px] text-fg-3">
          {release.version && `Version ${release.version}${size ? ` · ${mb(size)}` : ""} · `}
          <a href="#download" className="underline decoration-fg-4 underline-offset-4 hover:text-fg">
            Other systems and package managers
          </a>
        </motion.p>
        <motion.ul initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.6 }} className="mx-auto mt-6 flex w-fit flex-col items-start gap-x-6 gap-y-2 text-sm text-fg-2 sm:w-auto sm:flex-row sm:flex-wrap sm:items-center sm:justify-center">
          {["No account, no cloud", "Encrypted end to end", "Any mix of Windows, Mac and Linux"].map((t) => (
            <li key={t} className="flex items-center gap-1.5">
              <Icon icon={CheckmarkCircle02Icon} size={16} className="text-accent-text" />
              {t}
            </li>
          ))}
        </motion.ul>
      </div>
      <motion.div initial={{ opacity: 0, y: 40, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} transition={{ duration: 1, delay: 0.3, ease: [0.22, 1, 0.36, 1] }} className="relative mt-16 px-4">
        <HeroDemo />
      </motion.div>
    </section>
  );
}

export function WorksWith() {
  const items = ["Windows 11", "Windows 10", "macOS", "Apple silicon", "Intel Macs", "Ubuntu", "Debian", "Fedora", "GNOME", "KDE Plasma", "X11", "Wayland", "Android", "iPhone and iPad"];
  return (
    <div className="relative mx-auto max-w-6xl px-5 pb-8">
      <div className="flex items-center gap-6">
        <span className="hidden shrink-0 text-sm text-fg-3 sm:block">Works with any mix of</span>
        <div className="relative flex-1 overflow-hidden [mask-image:linear-gradient(90deg,transparent,#000_10%,#000_90%,transparent)]">
          <div className="flex w-max gap-10" style={{ animation: "marquee 40s linear infinite" }}>
            {[...items, ...items].map((t, k) => (
              <span key={k} className="flex items-center gap-2 whitespace-nowrap text-[15px] font-semibold text-fg-3">
                <Icon icon={Tick02Icon} size={14} className="text-accent-text" />
                {t}
              </span>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
