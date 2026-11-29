import { useId } from "react";
import type { DeviceKind } from "@/lib/api";
import { cn } from "@/lib/utils";

/**
 * Desktop monitor or laptop drawing. `active` lights the screen with the accent (this
 * machine currently has the pointer); `offline` dims it.
 */
export function DeviceGlyph({
  kind,
  size = 120,
  active = false,
  offline = false,
  className,
}: {
  kind: DeviceKind;
  size?: number;
  active?: boolean;
  offline?: boolean;
  className?: string;
}) {
  const id = useId();
  const screen = active ? `url(#${id}-lit)` : `url(#${id}-off)`;
  const h = kind === "laptop" ? size * 0.68 : size * 0.86;
  return (
    <svg
      width={size}
      height={h}
      viewBox={kind === "laptop" ? "0 0 120 82" : "0 0 120 103"}
      className={cn("transition-opacity duration-300", offline && "opacity-45", className)}
      aria-hidden
    >
      <defs>
        <linearGradient id={`${id}-lit`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--accent)" stopOpacity="0.95" />
          <stop offset="1" stopColor="var(--accent)" stopOpacity="0.55" />
        </linearGradient>
        <linearGradient id={`${id}-off`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--fg)" stopOpacity="0.16" />
          <stop offset="1" stopColor="var(--fg)" stopOpacity="0.06" />
        </linearGradient>
        <linearGradient id={`${id}-body`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="var(--fg)" stopOpacity="0.30" />
          <stop offset="1" stopColor="var(--fg)" stopOpacity="0.18" />
        </linearGradient>
      </defs>
      {kind === "laptop" ? (
        <>
          <rect x="16" y="4" width="88" height="60" rx="5" fill={`url(#${id}-body)`} />
          <rect x="20" y="8" width="80" height="52" rx="2.5" fill={screen} style={{ transition: "fill 0.3s" }} />
          <path d="M4 66 H116 L112 76 Q111 78 108 78 H12 Q9 78 8 76 Z" fill={`url(#${id}-body)`} />
          <rect x="50" y="66" width="20" height="3" rx="1.5" fill="var(--fg)" opacity="0.18" />
        </>
      ) : (
        <>
          <rect x="4" y="4" width="112" height="72" rx="5" fill={`url(#${id}-body)`} />
          <rect x="8" y="8" width="104" height="64" rx="2.5" fill={screen} style={{ transition: "fill 0.3s" }} />
          <path d="M50 76 H70 L73 92 H47 Z" fill={`url(#${id}-body)`} />
          <rect x="34" y="92" width="52" height="6" rx="3" fill={`url(#${id}-body)`} />
        </>
      )}
      {active && (
        <g transform={kind === "laptop" ? "translate(52 22)" : "translate(52 26)"}>
          <path
            d="M0 0 L0 18 L5 13.5 L8.5 21 L11.5 19.6 L8 12.3 L14.3 12.3 Z"
            fill="var(--on-accent)"
            stroke="var(--accent)"
            strokeWidth="0.8"
            strokeLinejoin="round"
          />
        </g>
      )}
    </svg>
  );
}

/** Small device icon for list rows. */
export function DeviceIcon({ kind, className }: { kind: DeviceKind; className?: string }) {
  return (
    <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.3" className={className} aria-hidden>
      {kind === "laptop" ? (
        <>
          <rect x="3.5" y="4" width="13" height="9" rx="1.2" />
          <path d="M1.5 15.5h17" strokeLinecap="round" />
        </>
      ) : (
        <>
          <rect x="2" y="3" width="16" height="11" rx="1.2" />
          <path d="M8 17h4M10 14v3" strokeLinecap="round" />
        </>
      )}
    </svg>
  );
}
