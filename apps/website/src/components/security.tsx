"use client";

import { AppleIcon, Cancel01Icon, CloudIcon, FingerprintScanIcon, Key01Icon, Shield01Icon, SquareLock02Icon, UserIcon, WindowsNewIcon } from "@hugeicons/core-free-icons";
import { motion } from "motion/react";
import { Icon, Reveal, SectionHead } from "./ui";

const POINTS = [
  { icon: SquareLock02Icon, title: "TLS 1.3, both ways", body: "Every connection is mutually authenticated and encrypted, with certificates pinned to each paired PC." },
  { icon: FingerprintScanIcon, title: "A number you can check", body: "Pairing shows the same security number on both screens, so nobody can sit in the middle." },
  { icon: Key01Icon, title: "Keys stay locked", body: "Pairing keys are encrypted at rest on each PC, with DPAPI on Windows." },
  { icon: UserIcon, title: "No account, no telemetry", body: "Nothing to sign up for and nothing sent home. It works without the internet." },
];

export function Security() {
  return (
    <section id="security" className="relative mx-auto max-w-6xl px-5 py-20 sm:py-28">
      <SectionHead
        chip="Private by design"
        chipIcon={Shield01Icon}
        title={
          <>
            Your keystrokes <span className="text-grad">never leave</span> your desk.
          </>
        }
        sub="FlowKVM talks straight from one PC to the other over your own network. There is no server in between, so there is nothing to leak and nothing to wait for."
      />
      <div className="mt-16 grid grid-cols-1 items-stretch gap-4 lg:grid-cols-[1.25fr_1fr] [&>*]:min-w-0">
        <Reveal className="card dots relative overflow-hidden p-6 sm:p-8">
          <div className="flex justify-end">
            <div className="flex items-center gap-2 text-[12px] text-fg-3">
              <span className="grid size-8 place-items-center rounded-full border border-dashed border-stroke-2">
                <Icon icon={CloudIcon} size={15} />
              </span>
              <div>
                <div className="font-medium text-fg-2">The cloud</div>
                <div>servers, someone else&apos;s computer</div>
              </div>
            </div>
          </div>
          <div className="mt-2 flex justify-end pr-2">
            <span className="flex items-center gap-1.5 rounded-full border border-[var(--danger)]/30 bg-[var(--danger)]/10 px-2.5 py-1 text-[12px] font-medium text-[var(--danger)]">
              <Icon icon={Cancel01Icon} size={12} /> Nothing goes here
            </span>
          </div>
          <div className="mt-6 rounded-2xl border border-stroke bg-card-2 p-5 shadow-[var(--shadow-card)]">
            <div className="flex items-center justify-between text-[13px]">
              <span className="font-semibold">Your network</span>
              <span className="flex items-center gap-1.5 rounded-full bg-accent-soft px-2.5 py-1 text-[12px] font-medium text-accent-text">
                <span className="size-1.5 rounded-full bg-accent" /> Works offline
              </span>
            </div>
            <div className="mt-6 flex items-center gap-3">
              <Node icon={WindowsNewIcon} label="Studio PC" />
              <div className="relative h-10 flex-1">
                <div className="absolute inset-x-0 top-1/2 h-px -translate-y-1/2 bg-gradient-to-r from-stroke-2 via-accent to-stroke-2" />
                {[0, 1, 2].map((k) => (
                  <motion.span
                    key={k}
                    className="absolute top-1/2 size-2 -translate-y-1/2 rounded-full bg-accent shadow-[0_0_10px_var(--accent)]"
                    animate={{ left: ["0%", "100%"], opacity: [0, 1, 1, 0] }}
                    transition={{ duration: 1.8, repeat: Infinity, delay: k * 0.6, ease: "linear" }}
                  />
                ))}
                <span className="absolute left-1/2 top-1/2 grid size-9 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full border border-stroke-2 bg-card-2 text-accent-text shadow-[var(--shadow-card)]">
                  <Icon icon={SquareLock02Icon} size={16} />
                </span>
              </div>
              <Node icon={AppleIcon} label="MacBook" />
            </div>
            <div className="mt-6 grid gap-2 text-[11px] min-[400px]:grid-cols-2 sm:text-[12px]">
              <div className="rounded-xl bg-surface-2 px-3 py-2 font-mono text-fg-3">key down · W</div>
              <div className="rounded-xl bg-surface-2 px-3 py-2 font-mono text-fg-3">
                <span className="text-accent-text">▲</span> 17 bytes, encrypted
              </div>
            </div>
          </div>
        </Reveal>
        <div className="grid gap-3">
          {POINTS.map((p, i) => (
            <Reveal key={p.title} delay={i * 0.06} className="card p-5">
              <div className="flex items-center gap-2.5">
                <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-text">
                  <Icon icon={p.icon} size={17} />
                </span>
                <h3 className="font-semibold tracking-tight">{p.title}</h3>
              </div>
              <p className="mt-2.5 text-[14px] leading-relaxed text-fg-2">{p.body}</p>
            </Reveal>
          ))}
        </div>
      </div>
    </section>
  );
}

function Node({ icon, label }: { icon: typeof AppleIcon; label: string }) {
  return (
    <div className="flex w-24 flex-col items-center gap-2 text-center">
      <span className="grid size-14 place-items-center rounded-2xl border border-stroke-2 bg-surface-2">
        <Icon icon={icon} size={24} />
      </span>
      <span className="text-[12px] font-medium text-fg-2">{label}</span>
    </div>
  );
}
