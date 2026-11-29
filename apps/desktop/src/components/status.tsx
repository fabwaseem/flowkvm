import type { ConnState } from "@/lib/api";
import { cn } from "@/lib/utils";

const LABEL: Record<ConnState, string> = {
  disconnected: "Disconnected",
  discovering: "Waiting",
  pairing: "Pairing",
  connecting: "Connecting",
  connected: "Connected",
  reconnecting: "Reconnecting",
  error: "Error",
};

export function stateLabel(s: ConnState) {
  return LABEL[s];
}

export function StateDot({ state, className }: { state: ConnState; className?: string }) {
  const color =
    state === "connected"
      ? "bg-lime"
      : state === "error"
        ? "bg-destructive"
        : state === "disconnected"
          ? "bg-subtle"
          : "bg-warning";
  const pulse = state === "connecting" || state === "reconnecting" || state === "pairing";
  return (
    <span className={cn("relative inline-flex h-2 w-2", className)}>
      {pulse && <span className={cn("absolute inset-0 animate-ping rounded-full opacity-50", color)} />}
      <span className={cn("relative inline-flex h-2 w-2 rounded-full", color)} />
    </span>
  );
}

export function StatePill({ state }: { state: ConnState }) {
  return (
    <span className="inline-flex h-7 items-center gap-2 rounded-md border border-border-strong bg-elevated px-2.5 text-xs font-medium">
      <StateDot state={state} />
      {LABEL[state]}
    </span>
  );
}
