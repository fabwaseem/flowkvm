"use client";

import { AppleIcon, ArrowRight01Icon, Cancel01Icon, ComputerTerminal01Icon, DiscordIcon, GithubIcon, Menu01Icon, Moon02Icon, Sun03Icon, WindowsNewIcon } from "@hugeicons/core-free-icons";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { OS_LABEL, useRelease, type Os } from "@/lib/release";
import { DISCORD, GITHUB } from "@/lib/site";
import { Button, Icon, Logo } from "./ui";

export const OS_ICON: Record<Os, typeof WindowsNewIcon> = { windows: WindowsNewIcon, mac: AppleIcon, linux: ComputerTerminal01Icon };

const LINKS = [
  ["How it works", "#how"],
  ["Features", "#features"],
  ["Phone", "#phone"],
  ["Security", "#security"],
  ["FAQ", "#faq"],
] as const;

export function DownloadButton({ size = "md", className = "", label }: { size?: "md" | "lg"; className?: string; label?: string }) {
  const { os, href } = useRelease();
  return (
    <Button href={href} size={size} className={className}>
      <Icon icon={OS_ICON[os]} size={size === "lg" ? 18 : 16} strokeWidth={2} />
      {label ?? `Download for ${OS_LABEL[os]}`}
    </Button>
  );
}

function ThemeToggle() {
  const [dark, setDark] = useState(true);
  useEffect(() => {
    const t = document.documentElement.dataset.theme;
    setDark(t ? t === "dark" : !window.matchMedia("(prefers-color-scheme: light)").matches);
  }, []);
  const flip = () => {
    const next = dark ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem("theme", next);
    } catch {}
    setDark(!dark);
  };
  return (
    <button onClick={flip} aria-label={dark ? "Use the light theme" : "Use the dark theme"} className="grid size-9 place-items-center rounded-full text-fg-2 transition hover:bg-surface-2 hover:text-fg">
      <AnimatePresence mode="wait" initial={false}>
        <motion.span key={dark ? "d" : "l"} initial={{ rotate: -60, opacity: 0 }} animate={{ rotate: 0, opacity: 1 }} exit={{ rotate: 60, opacity: 0 }} transition={{ duration: 0.2 }}>
          <Icon icon={dark ? Moon02Icon : Sun03Icon} size={18} />
        </motion.span>
      </AnimatePresence>
    </button>
  );
}

export function Nav() {
  const [scrolled, setScrolled] = useState(false);
  const [open, setOpen] = useState(false);
  const { release } = useRelease();
  useEffect(() => {
    const on = () => setScrolled(window.scrollY > 24);
    on();
    window.addEventListener("scroll", on, { passive: true });
    return () => window.removeEventListener("scroll", on);
  }, []);

  return (
    <>
      <a href="#phone" className="relative z-50 flex min-w-0 items-center justify-center gap-2 border-b border-stroke bg-surface px-4 py-2 text-[13px] text-fg-2 transition hover:text-fg">
        <span className="shrink-0 rounded-full bg-accent px-2 py-0.5 text-[11px] font-bold text-on-accent">New{release.version ? ` in ${release.version}` : ""}</span>
        <span className="truncate">
          <span className="sm:hidden">Your phone as a PC screen</span>
          <span className="hidden sm:inline">Use your phone or tablet as a screen for any PC</span>
        </span>
        <Icon icon={ArrowRight01Icon} size={14} className="shrink-0" />
      </a>
      <header className="sticky top-3 z-40 px-3">
        <nav
          className={`mx-auto flex h-14 max-w-6xl items-center justify-between rounded-full border pl-3 pr-1.5 sm:pl-4 sm:pr-2 transition-all duration-300 ${
            scrolled ? "border-stroke bg-[color-mix(in_oklab,var(--bg)_78%,transparent)] shadow-[0_10px_40px_-18px_rgba(0,0,0,0.5)] backdrop-blur-xl" : "border-transparent bg-transparent"
          }`}
        >
          <a href="#top" aria-label="FlowKVM home">
            <Logo />
          </a>
          <div className="hidden items-center gap-1 lg:flex">
            {LINKS.map(([label, href]) => (
              <a key={href} href={href} className="whitespace-nowrap rounded-full px-3.5 py-2 text-sm font-medium text-fg-2 transition hover:bg-surface-2 hover:text-fg">
                {label}
              </a>
            ))}
          </div>
          <div className="flex items-center gap-1">
            <a href={GITHUB} className="hidden h-9 items-center gap-1.5 rounded-full px-3 text-sm font-medium text-fg-2 transition hover:bg-surface-2 hover:text-fg sm:flex" aria-label="FlowKVM on GitHub">
              <Icon icon={GithubIcon} size={18} />
              {!!release.stars && <span className="tabular-nums">{release.stars.toLocaleString()}</span>}
            </a>
            <a href={DISCORD} className="hidden size-9 place-items-center rounded-full text-fg-2 transition hover:bg-surface-2 hover:text-fg sm:grid" aria-label="FlowKVM on Discord">
              <Icon icon={DiscordIcon} size={18} />
            </a>
            <ThemeToggle />
            <span className="ml-1 hidden sm:block">
              <DownloadButton label="Download" />
            </span>
            <button className="grid size-9 place-items-center rounded-full text-fg lg:hidden" onClick={() => setOpen(!open)} aria-label="Menu" aria-expanded={open}>
              <Icon icon={open ? Cancel01Icon : Menu01Icon} size={20} />
            </button>
          </div>
        </nav>
        <AnimatePresence>
          {open && (
            <motion.div
              initial={{ opacity: 0, y: -8, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -8, scale: 0.98 }}
              className="card mx-auto mt-2 max-w-6xl p-2 lg:hidden"
            >
              {LINKS.map(([label, href]) => (
                <a key={href} href={href} onClick={() => setOpen(false)} className="block rounded-2xl px-4 py-3 font-medium text-fg-2 hover:bg-surface-2 hover:text-fg">
                  {label}
                </a>
              ))}
              <div className="flex gap-2 p-2">
                <DownloadButton className="flex-1" />
                <Button variant="ghost" href={GITHUB} aria-label="GitHub">
                  <Icon icon={GithubIcon} size={18} />
                </Button>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </header>
    </>
  );
}
