"use client";

import { AppleIcon, ArrowRight01Icon, ComputerTerminal01Icon, Copy01Icon, Download04Icon, SmartphoneIcon, Tick02Icon, WindowsNewIcon } from "@hugeicons/core-free-icons";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { mb, useRelease, type Asset, type Os } from "@/lib/release";
import { RELEASES } from "@/lib/site";
import { Button, Icon, Reveal, SectionHead } from "./ui";

const TABS: { id: Os; label: string; icon: typeof AppleIcon }[] = [
  { id: "windows", label: "Windows", icon: WindowsNewIcon },
  { id: "mac", label: "macOS", icon: AppleIcon },
  { id: "linux", label: "Linux", icon: ComputerTerminal01Icon },
];

function Copy({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <div className="flex items-center gap-2 rounded-xl border border-stroke bg-bg-2 py-1.5 pl-3.5 pr-1.5">
      <code className="min-w-0 flex-1 break-all font-mono text-[12px] text-fg-2 sm:whitespace-nowrap sm:break-normal sm:overflow-x-auto sm:text-[13px]">
        <span className="select-none text-fg-4">&gt; </span>
        {text}
      </code>
      <button
        aria-label="Copy the command"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(text);
            setDone(true);
            setTimeout(() => setDone(false), 1500);
          } catch {}
        }}
        className="grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition hover:bg-surface-2 hover:text-fg"
      >
        <Icon icon={done ? Tick02Icon : Copy01Icon} size={15} className={done ? "text-accent-text" : ""} />
      </button>
    </div>
  );
}

function FileRow({ label, note, asset }: { label: string; note: string; asset: Asset | null }) {
  return (
    <a href={asset?.url ?? RELEASES} className="group flex items-center gap-3 rounded-2xl border border-stroke bg-card-2 p-4 transition hover:border-stroke-2 hover:bg-surface-2">
      <span className="grid size-10 place-items-center rounded-xl bg-accent-soft text-accent-text">
        <Icon icon={Download04Icon} size={18} />
      </span>
      <div className="min-w-0 flex-1">
        <div className="font-semibold">{label}</div>
        <div className="truncate text-[13px] text-fg-3">
          {note}
          {asset ? ` · ${mb(asset.size)}` : ""}
        </div>
      </div>
      <Icon icon={ArrowRight01Icon} size={16} className="text-fg-3 transition group-hover:translate-x-0.5 group-hover:text-fg" />
    </a>
  );
}

export function Download() {
  const { release, os } = useRelease();
  const [tab, setTab] = useState<Os>("windows");
  useEffect(() => setTab(os), [os]);
  const a = release.assets;

  return (
    <section id="download" className="relative mx-auto max-w-6xl px-5 py-20 sm:py-28">
      <SectionHead
        chip={release.version ? `Version ${release.version}` : "Download"}
        chipIcon={Download04Icon}
        title={
          <>
            Get it on <span className="text-grad">every PC.</span>
          </>
        }
        sub="Install FlowKVM on each computer you want to share. Any mix works: a PC can control a Mac, a Mac can control a Linux box."
      />
      <Reveal className="card mx-auto mt-14 max-w-3xl p-3 sm:p-4">
        <div className="relative grid grid-cols-3 gap-1 rounded-2xl bg-bg-2 p-1">
          {TABS.map((t) => (
            <button key={t.id} onClick={() => setTab(t.id)} className={`relative flex items-center justify-center gap-2 rounded-xl py-2.5 text-sm font-semibold transition ${tab === t.id ? "text-fg" : "text-fg-3 hover:text-fg-2"}`}>
              {tab === t.id && <motion.span layoutId="ostab" className="absolute inset-0 rounded-xl bg-card-2 shadow-[var(--shadow-card)]" transition={{ type: "spring", bounce: 0.15, duration: 0.45 }} />}
              <span className="relative flex items-center gap-2">
                <Icon icon={t.icon} size={16} /> {t.label}
              </span>
            </button>
          ))}
        </div>
        <AnimatePresence mode="wait">
          <motion.div key={tab} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }} transition={{ duration: 0.25 }} className="space-y-3 p-2 pt-5 sm:p-4">
            {tab === "windows" && (
              <>
                <FileRow label="Installer for Windows" note="Windows 10 (1809+) and 11, 64-bit · no admin rights needed" asset={a.windows} />
                <FileRow label="MSI for IT" note="For managed rollouts, with policy.toml" asset={a.msi} />
                <div className="pt-3 text-[13px] font-medium text-fg-3">Or with a package manager</div>
                <Copy text="winget install AnjumLabs.FlowKVM" />
                <Copy text="scoop bucket add flowkvm https://github.com/fabwaseem/flowkvm; scoop install flowkvm" />
                <Copy text="choco install flowkvm" />
                <p className="pt-1 text-[13px] leading-relaxed text-fg-3">The installer isn&apos;t code-signed yet, so Windows may say &quot;Windows protected your PC&quot; the first time. Click More info, then Run anyway.</p>
              </>
            )}
            {tab === "mac" && (
              <>
                <FileRow label="FlowKVM for macOS" note="macOS 11 or later · Apple silicon and Intel" asset={a.mac} />
                <p className="pt-1 text-[13px] leading-relaxed text-fg-3">On first launch, FlowKVM asks for Accessibility (to be controlled) and Input Monitoring (to control other PCs) in System Settings → Privacy & Security.</p>
              </>
            )}
            {tab === "linux" && (
              <>
                <FileRow label="Debian and Ubuntu (.deb)" note="X11 and Wayland (GNOME 46+, KDE 6.1+)" asset={a.deb} />
                <FileRow label="AppImage" note="Any distribution, nothing to install" asset={a.appimage} />
                <p className="pt-1 text-[13px] leading-relaxed text-fg-3">On Wayland, the .deb sets up access to /dev/uinput. Log out and back in once after installing.</p>
              </>
            )}
          </motion.div>
        </AnimatePresence>
        <div className="mx-2 mb-2 mt-2 flex flex-col items-center justify-between gap-3 rounded-2xl border border-stroke bg-bg-2 p-4 sm:mx-4 sm:flex-row">
          <div className="flex items-center gap-3">
            <span className="grid size-10 place-items-center rounded-xl bg-surface-2">
              <Icon icon={SmartphoneIcon} size={18} />
            </span>
            <div>
              <div className="font-semibold">FlowKVM Remote for Android</div>
              <div className="text-[13px] text-fg-3">Or open the remote in any phone&apos;s browser, iPhone included.</div>
            </div>
          </div>
          <Button variant="ghost" href={a.apk?.url ?? RELEASES} className="shrink-0">
            <Icon icon={Download04Icon} size={16} /> Get the APK
          </Button>
        </div>
      </Reveal>
    </section>
  );
}
