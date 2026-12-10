"use client";

import { HugeiconsIcon, type IconSvgElement } from "@hugeicons/react";
import { motion } from "motion/react";
import type { ComponentProps, ReactNode } from "react";

export function Icon({ icon, size = 18, className, strokeWidth = 1.8 }: { icon: IconSvgElement; size?: number; className?: string; strokeWidth?: number }) {
  return <HugeiconsIcon icon={icon} size={size} strokeWidth={strokeWidth} className={className} />;
}

/** The FlowKVM mark: two screens joined by the pointer's path. */
export function Mark({ className = "", color = "currentColor" }: { className?: string; color?: string }) {
  return (
    <svg viewBox="28 72 200 104" className={className} aria-hidden>
      <path
        d="M54 72 H106 A26 26 0 0 1 132 98 V102 C132 112 148 112 148 102 V102 A18 18 0 0 1 166 84 H210 A18 18 0 0 1 228 102 V146 A18 18 0 0 1 210 164 H166 A18 18 0 0 1 148 146 V146 C148 136 132 136 132 146 V150 A26 26 0 0 1 106 176 H54 A26 26 0 0 1 28 150 V98 A26 26 0 0 1 54 72 Z"
        fill={color}
      />
    </svg>
  );
}

export function Logo({ className = "" }: { className?: string }) {
  return (
    <span className={`inline-flex items-center gap-2.5 font-bold tracking-tight text-fg ${className}`}>
      <span className="grid size-8 place-items-center rounded-[10px] bg-accent shadow-[0_6px_20px_-6px_var(--accent-glow)]">
        <Mark className="w-5" color="#141414" />
      </span>
      <span className="text-[17px]">FlowKVM</span>
    </span>
  );
}

type ButtonProps = ComponentProps<"a"> & { variant?: "primary" | "ghost" | "dark"; size?: "md" | "lg" };

export function Button({ variant = "primary", size = "md", className = "", children, ...rest }: ButtonProps) {
  const base = "group relative inline-flex items-center justify-center gap-2 rounded-full font-semibold transition-all duration-200 active:scale-[0.98] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent";
  const sizes = size === "lg" ? "h-12 px-6 text-[15px]" : "h-10 px-4.5 text-sm";
  const variants = {
    primary: "bg-accent text-on-accent shadow-[0_10px_30px_-10px_var(--accent-glow),inset_0_1px_0_rgba(255,255,255,0.45)] hover:bg-accent-hover hover:shadow-[0_14px_36px_-10px_var(--accent-glow),inset_0_1px_0_rgba(255,255,255,0.45)]",
    ghost: "border border-stroke-2 bg-surface text-fg backdrop-blur hover:bg-surface-2",
    dark: "bg-fg text-bg hover:opacity-90",
  }[variant];
  return (
    <a className={`${base} ${sizes} ${variants} ${className}`} {...rest}>
      {children}
    </a>
  );
}

export function Reveal({ children, delay = 0, className = "", y = 24 }: { children: ReactNode; delay?: number; className?: string; y?: number }) {
  return (
    <motion.div
      className={className}
      initial={{ opacity: 0, y }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, margin: "-80px" }}
      transition={{ duration: 0.7, delay, ease: [0.22, 1, 0.36, 1] }}
    >
      {children}
    </motion.div>
  );
}

export function SectionHead({ chip, chipIcon, title, sub, className = "", align = "center" }: { chip: string; chipIcon?: IconSvgElement; title: ReactNode; sub?: ReactNode; className?: string; align?: "center" | "left" }) {
  const center = align === "center";
  return (
    <Reveal className={`${center ? "mx-auto text-center" : ""} max-w-2xl ${className}`}>
      <span className="chip">
        {chipIcon && <Icon icon={chipIcon} size={14} className="text-accent-text" />}
        {chip}
      </span>
      <h2 className="mt-5 text-4xl font-bold leading-[1.05] tracking-[-0.03em] text-balance sm:text-5xl md:text-[56px]">{title}</h2>
      {sub && <p className={`mt-5 text-lg leading-relaxed text-fg-2 text-pretty ${center ? "mx-auto max-w-xl" : ""}`}>{sub}</p>}
    </Reveal>
  );
}
