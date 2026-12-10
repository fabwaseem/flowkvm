"use client";

import { AppleIcon, Download04Icon, Link01Icon, SparklesIcon, WindowsNewIcon, Wifi01Icon } from "@hugeicons/core-free-icons";
import { AnimatePresence, motion, useInView } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Icon, Reveal, SectionHead } from "./ui";

const STEPS = [
  { n: "01", short: "Install", title: "Install it on each PC", body: "Download it once. FlowKVM serves its own installer over your network, so the next PC doesn't even need the internet." },
  { n: "02", short: "Connect", title: "Click Connect", body: "Your PCs find each other. Click Connect on one, Allow on the other, and check that both show the same security number." },
  { n: "03", short: "Move", title: "Move the pointer", body: "Push the pointer off the edge of the screen. It's on the other PC now, and so are your keyboard and clipboard." },
];

function Install() {
  return (
    <div className="grid w-full max-w-xl gap-4 sm:grid-cols-2">
      <div className="card p-5">
        <div className="text-[12px] font-medium uppercase tracking-wider text-fg-3">This PC</div>
        <div className="mt-3 text-[15px] font-semibold">Add a PC</div>
        <div className="mt-3 flex items-center gap-2 rounded-xl border border-stroke bg-surface-2 px-3 py-2.5 font-mono text-[13px] text-accent-text">
          <Icon icon={Link01Icon} size={14} /> 192.168.1.20:47801
        </div>
        <div className="mt-3 text-[12px] text-fg-3">Open this on the next PC to install FlowKVM from here.</div>
      </div>
      <div className="card p-5">
        <div className="text-[12px] font-medium uppercase tracking-wider text-fg-3">The next PC</div>
        <div className="mt-3 flex items-center gap-3">
          <span className="grid size-10 place-items-center rounded-xl bg-accent-soft text-accent-text">
            <Icon icon={Download04Icon} size={20} />
          </span>
          <div className="flex-1">
            <div className="text-[14px] font-semibold">FlowKVM setup</div>
            <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-stroke">
              <motion.div className="h-full rounded-full bg-accent" initial={{ width: "0%" }} animate={{ width: "100%" }} transition={{ duration: 2.6, ease: "easeInOut" }} />
            </div>
          </div>
        </div>
        <div className="mt-4 flex items-center gap-1.5 text-[12px] text-fg-3">
          <Icon icon={Wifi01Icon} size={13} /> From your own network, no internet needed
        </div>
      </div>
    </div>
  );
}

function Connect() {
  return (
    <div className="card w-full min-w-0 max-w-md p-4 text-center sm:p-6">
      <div className="mx-auto grid size-12 place-items-center rounded-2xl bg-accent-soft text-accent-text">
        <Icon icon={AppleIcon} size={24} />
      </div>
      <div className="mt-4 text-lg font-semibold">MacBook wants to connect</div>
      <div className="mt-1 text-[13px] text-fg-3">Check that the MacBook shows the same number</div>
      <div className="mt-5 flex justify-center gap-1.5 font-mono text-xl font-semibold tracking-wider sm:gap-2 sm:text-2xl">
        {["482", "197", "730"].map((g, i) => (
          <motion.span key={g} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: 0.2 + i * 0.15 }} className="rounded-lg border border-stroke-2 bg-surface-2 px-2 py-1.5 sm:px-3">
            {g}
          </motion.span>
        ))}
      </div>
      <div className="mt-6 grid grid-cols-2 gap-2">
        <span className="rounded-full border border-stroke-2 py-2 text-sm font-medium text-fg-2">Decline</span>
        <motion.span initial={{ scale: 1 }} animate={{ scale: [1, 1, 0.96, 1] }} transition={{ delay: 1.6, duration: 0.4 }} className="rounded-full bg-accent py-2 text-sm font-semibold text-on-accent">
          Allow
        </motion.span>
      </div>
    </div>
  );
}

function Move() {
  return (
    <div className="relative flex w-full max-w-xl items-center justify-center gap-3">
      {[
        { icon: WindowsNewIcon, label: "Studio PC" },
        { icon: AppleIcon, label: "MacBook" },
      ].map((s, i) => (
        <div key={s.label} className="flex-1">
          <motion.div
            initial={false}
            animate={{ boxShadow: i === 1 ? ["0 0 0 1px rgba(255,255,255,0.08)", "0 0 0 2px #cfff1a"] : ["0 0 0 2px #cfff1a", "0 0 0 1px rgba(255,255,255,0.08)"] }}
            transition={{ delay: 1.1, duration: 0.3 }}
            className="grid aspect-[16/10] place-items-center rounded-xl bg-card-2"
          >
            <div className="flex items-center gap-1.5 text-sm text-fg-2">
              <Icon icon={s.icon} size={16} /> {s.label}
            </div>
          </motion.div>
        </div>
      ))}
      <motion.svg width="22" height="22" viewBox="0 0 24 24" className="absolute" initial={{ left: "18%", top: "60%" }} animate={{ left: ["18%", "49%", "70%"], top: ["60%", "40%", "45%"] }} transition={{ duration: 1.8, times: [0, 0.55, 1], ease: "easeInOut" }}>
        <path d="M4 2.5 L4 19.5 L8.6 15.4 L11.6 22 L14.6 20.7 L11.7 14.2 L18 14.2 Z" fill="#fff" stroke="#111" strokeWidth="1.4" strokeLinejoin="round" />
      </motion.svg>
    </div>
  );
}

export function HowItWorks() {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref, { margin: "-100px" });
  const [on, setOn] = useState(0);
  const [paused, setPaused] = useState(false);
  useEffect(() => {
    if (!inView || paused) return;
    const id = setTimeout(() => setOn((n) => (n + 1) % STEPS.length), 5200);
    return () => clearTimeout(id);
  }, [on, inView, paused]);

  return (
    <section id="how" className="px-3 py-8">
      <div ref={ref} className="panel relative mx-auto max-w-[1400px] overflow-hidden rounded-[28px] px-5 py-16 sm:rounded-[36px] sm:py-24">
        <div className="glow -left-20 -top-20 h-96 w-96 bg-[var(--accent-glow)]" />
        <div className="glow -right-20 bottom-0 h-96 w-96 bg-[#3fe0a8]/15" />
        <div className="relative mx-auto max-w-5xl">
          <SectionHead
            chip="How it works"
            chipIcon={SparklesIcon}
            title={
              <>
                Three steps. <span className="text-grad">No cables.</span>
              </>
            }
            sub="No IP addresses, no host or client to choose, no codes to type. Set it up in a minute and forget it's there."
          />
          <Reveal className="mt-14">
            <div className="grid grid-cols-3 gap-2">
              {STEPS.map((s, i) => (
                <button
                  key={s.n}
                  onClick={() => {
                    setOn(i);
                    setPaused(true);
                  }}
                  className={`min-w-0 rounded-2xl border px-3 py-3 text-left transition sm:px-4 ${i === on ? "border-stroke-2 bg-card shadow-[var(--shadow-card)]" : "border-stroke hover:bg-surface"}`}
                >
                  <div className="flex items-center gap-2 text-sm font-semibold">
                    <span className="hidden font-mono text-[11px] text-accent-text min-[400px]:inline">{s.n}</span>
                    <span className={`truncate ${i === on ? "text-fg" : "text-fg-3"}`}>
                      <span className="sm:hidden">{s.short}</span>
                      <span className="hidden sm:inline">{s.title}</span>
                    </span>
                  </div>
                  <div className="mt-3 h-0.5 overflow-hidden rounded-full bg-stroke-2">
                    {i === on && <motion.div key={`${on}-${paused}`} className="h-full bg-accent" initial={{ width: paused ? "100%" : "0%" }} animate={{ width: "100%" }} transition={{ duration: paused ? 0 : 5.2, ease: "linear" }} />}
                    {i < on && <div className="h-full w-full bg-accent/40" />}
                  </div>
                </button>
              ))}
            </div>
            <div className="dots relative mt-4 grid min-h-[340px] place-items-center overflow-hidden rounded-[24px] border border-stroke bg-surface p-3 sm:p-6 [&>*]:min-w-0">
              <AnimatePresence mode="wait">
                <motion.div key={on} initial={{ opacity: 0, y: 16, filter: "blur(6px)" }} animate={{ opacity: 1, y: 0, filter: "blur(0px)" }} exit={{ opacity: 0, y: -10, filter: "blur(6px)" }} transition={{ duration: 0.45 }} className="flex w-full justify-center">
                  {on === 0 ? <Install /> : on === 1 ? <Connect /> : <Move />}
                </motion.div>
              </AnimatePresence>
            </div>
            <div className="mt-6 grid gap-6 sm:grid-cols-3">
              {STEPS.map((s, i) => (
                <div key={s.n} className={`transition-opacity ${i === on ? "opacity-100" : "opacity-55"}`}>
                  <div className="flex items-center gap-2 font-semibold">
                    <span className="hidden font-mono text-[11px] text-accent-text min-[400px]:inline">{s.n}</span>
                    {s.title}
                  </div>
                  <p className="mt-1.5 text-[14px] leading-relaxed text-fg-2">{s.body}</p>
                </div>
              ))}
            </div>
          </Reveal>
        </div>
      </div>
    </section>
  );
}

