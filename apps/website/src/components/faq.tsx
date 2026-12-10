"use client";

import { Add01Icon, BubbleChatQuestionIcon, DiscordIcon, GithubIcon, HelpCircleIcon, StarIcon, CodeIcon, ArrowUpRight01Icon } from "@hugeicons/core-free-icons";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { useRelease } from "@/lib/release";
import { CHANGELOG, DISCORD, GITHUB, ISSUES, ROADMAP } from "@/lib/site";
import { DownloadButton } from "./nav";
import { Button, Icon, Logo, Mark, Reveal, SectionHead } from "./ui";

const QA = [
  ["What is a software KVM?", "It lets one keyboard and mouse control several computers, with no extra hardware. FlowKVM sends your key presses and mouse movements over your network to whichever PC the pointer is on, so it behaves as if they were plugged into that PC."],
  ["Is it really free?", "Yes. FlowKVM is open source under the MIT license, with no paid tier, no account and no ads. The code is on GitHub for anyone to read and build."],
  ["Does it work between Windows, Mac and Linux?", "Any mix works. A Windows PC can control a Mac, a Mac can control a Linux PC, and so on. Keys are sent by their position on the keyboard, so each PC types with its own layout, and Ctrl and Cmd swap automatically between a Mac and a PC."],
  ["Will I notice any lag?", "No. Only keyboard and mouse events travel, never video, and the engine adds well under a millisecond. On Wi-Fi it turns on the adapter's low-latency mode and keeps the radio awake while you work."],
  ["Is it safe on a shared network?", "Connections are encrypted with mutually authenticated TLS 1.3 and only paired PCs can connect. When you pair, both screens show the same security number to compare. Nothing goes through a server."],
  ["Do the PCs need the internet?", "No. They only need to be on the same network, wired or Wi-Fi. FlowKVM can even install itself on the next PC from the first one. PCs in different places can connect by name over Tailscale, WireGuard or port forwarding."],
  ["What happens if a key gets stuck?", "It can't stay stuck. Every key is released when control moves or a connection drops, and Ctrl+Alt+Shift+F12 brings control back from anywhere."],
  ["How is it different from Synergy, Barrier or Input Leap?", "FlowKVM connects with a click instead of server and client setup, shares files and whole folders on paste, brings sound, controllers, microphone and camera along, works with your phone, and is free."],
] as const;

export function Faq() {
  const [open, setOpen] = useState(0);
  return (
    <section id="faq" className="relative mx-auto grid max-w-6xl grid-cols-1 gap-12 px-5 py-20 sm:py-28 lg:grid-cols-[1fr_1.4fr] [&>*]:min-w-0">
      <div className="lg:sticky lg:top-28 lg:self-start">
        <SectionHead
          align="left"
          chip="FAQ"
          chipIcon={HelpCircleIcon}
          title={
            <>
              Questions, <span className="text-grad">answered.</span>
            </>
          }
          sub="The short answers about how FlowKVM works, what it needs and what stays on your PCs."
        />
        <Reveal delay={0.1} className="mt-8 space-y-3">
          <a href={DISCORD} className="card flex items-center gap-3 p-4 transition hover:-translate-y-0.5">
            <span className="grid size-10 place-items-center rounded-xl bg-[#5865F2]/15 text-[#7b86ff]">
              <Icon icon={DiscordIcon} size={19} />
            </span>
            <div className="flex-1">
              <div className="font-semibold">Ask on Discord</div>
              <div className="text-[13px] text-fg-3">Chat with the people who build and use it</div>
            </div>
            <Icon icon={ArrowUpRight01Icon} size={16} className="text-fg-3" />
          </a>
          <a href={ISSUES} className="card flex items-center gap-3 p-4 transition hover:-translate-y-0.5">
            <span className="grid size-10 place-items-center rounded-xl bg-surface-2">
              <Icon icon={BubbleChatQuestionIcon} size={19} />
            </span>
            <div className="flex-1">
              <div className="font-semibold">Report a problem</div>
              <div className="text-[13px] text-fg-3">Open an issue on GitHub</div>
            </div>
            <Icon icon={ArrowUpRight01Icon} size={16} className="text-fg-3" />
          </a>
        </Reveal>
      </div>
      <div className="space-y-2.5">
        {QA.map(([q, a], i) => (
          <Reveal key={q} delay={Math.min(i, 5) * 0.04}>
            <div className={`card overflow-hidden transition-colors ${open === i ? "!bg-card-2" : ""}`}>
              <button onClick={() => setOpen(open === i ? -1 : i)} className="flex w-full items-center justify-between gap-4 px-5 py-4 text-left font-semibold" aria-expanded={open === i}>
                {q}
                <motion.span animate={{ rotate: open === i ? 45 : 0 }} className={`grid size-7 shrink-0 place-items-center rounded-full transition-colors ${open === i ? "bg-accent text-on-accent" : "bg-surface-2 text-fg-2"}`}>
                  <Icon icon={Add01Icon} size={15} strokeWidth={2.2} />
                </motion.span>
              </button>
              <AnimatePresence initial={false}>
                {open === i && (
                  <motion.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }}>
                    <p className="px-5 pb-5 text-[15px] leading-relaxed text-fg-2">{a}</p>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </Reveal>
        ))}
      </div>
    </section>
  );
}

export function OpenSource() {
  const { release } = useRelease();
  return (
    <section className="relative mx-auto max-w-6xl px-5 pb-10">
      <Reveal className="card relative grid grid-cols-1 items-center gap-8 overflow-hidden p-6 sm:p-12 md:grid-cols-[1.3fr_1fr] [&>*]:min-w-0">
        <div className="glow -right-10 -top-10 h-64 w-64 bg-[var(--accent-glow)] opacity-60" />
        <div className="relative">
          <span className="chip">
            <Icon icon={CodeIcon} size={14} className="text-accent-text" /> Open source, MIT
          </span>
          <h2 className="mt-5 text-3xl font-bold tracking-[-0.03em] sm:text-4xl">
            Built in the open. <span className="text-grad">Yours to read.</span>
          </h2>
          <p className="mt-4 max-w-lg text-[16px] leading-relaxed text-fg-2">Every line of FlowKVM is on GitHub: the Rust engine, the app, the phone remote and the release pipeline. Read it, build it yourself, or help make it better.</p>
          <div className="mt-7 flex flex-wrap gap-3">
            <Button variant="dark" href={GITHUB}>
              <Icon icon={GithubIcon} size={17} /> Star on GitHub
              {release.stars ? (
                <span className="ml-1 flex items-center gap-1 rounded-full bg-bg/15 px-2 py-0.5 text-[12px] tabular-nums">
                  <Icon icon={StarIcon} size={12} /> {release.stars}
                </span>
              ) : null}
            </Button>
            <Button variant="ghost" href={DISCORD}>
              <Icon icon={DiscordIcon} size={17} /> Join the Discord
            </Button>
          </div>
        </div>
        <div className="relative rounded-2xl border border-stroke bg-bg-2 p-5 font-mono text-[12.5px] leading-6 text-fg-3">
          <div className="mb-3 flex gap-1.5">
            <span className="size-2.5 rounded-full bg-[#ff5f57]" />
            <span className="size-2.5 rounded-full bg-[#febc2e]" />
            <span className="size-2.5 rounded-full bg-[#28c840]" />
          </div>
          <div>
            <span className="text-accent-text">$</span> git clone https://github.com/fabwaseem/flowkvm
          </div>
          <div>
            <span className="text-accent-text">$</span> cd flowkvm/apps/desktop
          </div>
          <div>
            <span className="text-accent-text">$</span> npm install && npm run tauri dev
          </div>
          <div className="mt-2 text-fg-4">
            <span className="text-[var(--success)]">✓</span> Rust engine · Tauri · React
          </div>
        </div>
      </Reveal>
    </section>
  );
}

export function FinalCta() {
  return (
    <section className="px-3 pb-8 pt-20">
      <div className="panel relative mx-auto max-w-[1400px] overflow-hidden rounded-[28px] px-5 py-20 text-center sm:rounded-[36px] sm:py-28">
        <div className="glow left-1/2 top-1/2 h-[420px] w-[720px] -translate-x-1/2 -translate-y-1/2 bg-[var(--accent-glow)]" />
        <motion.div initial={{ opacity: 0, scale: 0.8, rotate: -8 }} whileInView={{ opacity: 1, scale: 1, rotate: 0 }} viewport={{ once: true }} transition={{ type: "spring", bounce: 0.4 }} className="relative mx-auto grid size-20 place-items-center rounded-[24px] bg-[#cfff1a] shadow-[0_20px_60px_-10px_rgba(207,255,26,0.5)]">
          <Mark className="w-12" color="#141414" />
        </motion.div>
        <Reveal className="relative">
          <h2 className="mx-auto mt-8 max-w-3xl text-4xl font-bold leading-[1.02] tracking-[-0.04em] sm:text-6xl md:text-7xl">
            Plug in nothing.
            <br />
            <span className="text-grad">Just move the mouse.</span>
          </h2>
          <p className="mx-auto mt-6 max-w-lg text-lg text-fg-2">Free for every PC you own. Set up in a minute.</p>
          <div className="mt-9 flex flex-col items-center justify-center gap-3 sm:flex-row">
            <DownloadButton size="lg" />
            <Button variant="ghost" size="lg" href={GITHUB}>
              <Icon icon={GithubIcon} size={17} /> View on GitHub
            </Button>
          </div>
        </Reveal>
      </div>
    </section>
  );
}

export function Footer() {
  const cols = [
    { title: "Product", links: [["Features", "#features"], ["How it works", "#how"], ["Phone remote", "#phone"], ["Download", "#download"]] },
    { title: "Project", links: [["GitHub", GITHUB], ["What's new", CHANGELOG], ["Roadmap", ROADMAP], ["Report a problem", ISSUES]] },
    { title: "Community", links: [["Discord", DISCORD], ["Discussions", `${GITHUB}/discussions`], ["Security", "#security"], ["FAQ", "#faq"]] },
  ];
  return (
    <footer className="mx-auto max-w-6xl px-5 pb-12 pt-16">
      <div className="grid grid-cols-2 gap-10 md:grid-cols-[1.4fr_repeat(3,1fr)] [&>*]:min-w-0">
        <div className="col-span-2 md:col-span-1">
          <Logo />
          <p className="mt-4 max-w-xs text-[14px] leading-relaxed text-fg-3">One keyboard and mouse for all your PCs and Macs. Free and open source.</p>
          <div className="mt-5 flex gap-2">
            <a href={GITHUB} aria-label="GitHub" className="grid size-9 place-items-center rounded-full border border-stroke text-fg-2 transition hover:bg-surface-2 hover:text-fg">
              <Icon icon={GithubIcon} size={17} />
            </a>
            <a href={DISCORD} aria-label="Discord" className="grid size-9 place-items-center rounded-full border border-stroke text-fg-2 transition hover:bg-surface-2 hover:text-fg">
              <Icon icon={DiscordIcon} size={17} />
            </a>
          </div>
        </div>
        {cols.map((c) => (
          <div key={c.title}>
            <div className="text-[13px] font-semibold text-fg">{c.title}</div>
            <ul className="mt-4 space-y-2.5">
              {c.links.map(([label, href]) => (
                <li key={label}>
                  <a href={href} className="text-[14px] text-fg-3 transition hover:text-fg">
                    {label}
                  </a>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <div className="mt-14 flex flex-col items-center justify-between gap-3 border-t border-stroke pt-6 text-[13px] text-fg-3 sm:flex-row">
        <span>© {new Date().getFullYear()} Anjum Labs · MIT license</span>
        <span>Made for people with more than one computer.</span>
      </div>
    </footer>
  );
}
