"use client";

import {
  ArrowLeftRightIcon,
  Camera01Icon,
  ComputerPhoneSyncIcon,
  GameController03Icon,
  KeyboardIcon,
  Mic01Icon,
  MonitorOffIcon,
  Notification03Icon,
  PowerIcon,
  Search01Icon,
  SquareLock02Icon,
  SunsetIcon,
  VolumeHighIcon,
  BatteryCharging01Icon,
  Layers01Icon,
  Settings02Icon,
} from "@hugeicons/core-free-icons";
import { motion } from "motion/react";
import { Icon, SectionHead } from "./ui";

const ITEMS = [
  { icon: VolumeHighIcon, title: "Sound follows", body: "Hear the PC you're using through the speakers you have." },
  { icon: GameController03Icon, title: "Game controllers", body: "Your controller plays on whichever PC has the pointer." },
  { icon: Mic01Icon, title: "Another PC's mic", body: "Use the laptop's microphone on your desktop." },
  { icon: Camera01Icon, title: "Another PC's camera", body: "The laptop's webcam shows up as a camera on this PC." },
  { icon: Notification03Icon, title: "Notifications", body: "Other PCs' and your phone's notifications appear where you are." },
  { icon: ArrowLeftRightIcon, title: "Two-way control", body: "Both keyboards and mice drive both PCs. No swapping." },
  { icon: SquareLock02Icon, title: "Lock together", body: "Lock one PC and the others lock too." },
  { icon: MonitorOffIcon, title: "Screens off together", body: "One screen timer for every PC on your desk." },
  { icon: PowerIcon, title: "Wake-on-LAN", body: "Wake a sleeping PC with one click, or from your phone." },
  { icon: SunsetIcon, title: "Dim other screens", body: "The screens you aren't using fade back so yours stands out." },
  { icon: Search01Icon, title: "Find my pointer", body: "Shake the mouse and a spotlight shows where it is." },
  { icon: BatteryCharging01Icon, title: "Battery and Wi-Fi", body: "See each laptop's battery and signal at a glance." },
  { icon: KeyboardIcon, title: "Your keyboard layout", body: "Keys are sent by position, and Ctrl and Cmd swap between Mac and PC." },
  { icon: Layers01Icon, title: "Clipboard history", body: "Everything you copied, on any PC, a shortcut away." },
  { icon: ComputerPhoneSyncIcon, title: "Settings stay in sync", body: "Change an option on one PC and the others follow." },
  { icon: Settings02Icon, title: "Local API and plugins", body: "Run commands on events, script it, or manage it with a policy file." },
];

export function Everything() {
  return (
    <section className="relative mx-auto max-w-6xl px-5 py-20 sm:py-28">
      <SectionHead
        chip="Follows the pointer"
        chipIcon={ArrowLeftRightIcon}
        title={
          <>
            Not just a mouse. <span className="text-grad">Everything.</span>
          </>
        }
        sub="Wherever the pointer goes, the things you use on that PC come with it, and the PCs you leave look after themselves."
      />
      <div className="mt-16 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {ITEMS.map((it, i) => (
          <motion.div
            key={it.title}
            initial={{ opacity: 0, y: 18 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, margin: "-40px" }}
            transition={{ duration: 0.5, delay: (i % 4) * 0.06 }}
            whileHover={{ y: -4 }}
            className="card group relative overflow-hidden p-5"
          >
            <div className="pointer-events-none absolute -right-10 -top-10 size-28 rounded-full bg-[var(--accent-glow)] opacity-0 blur-2xl transition-opacity duration-500 group-hover:opacity-100" />
            <span className="grid size-10 place-items-center rounded-xl border border-stroke bg-surface-2 text-fg transition-colors duration-300 group-hover:border-transparent group-hover:bg-accent group-hover:text-on-accent">
              <Icon icon={it.icon} size={19} />
            </span>
            <h3 className="mt-4 font-semibold tracking-tight">{it.title}</h3>
            <p className="mt-1 text-[14px] leading-relaxed text-fg-2">{it.body}</p>
          </motion.div>
        ))}
      </div>
    </section>
  );
}
