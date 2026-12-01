// Live progress for pictures and files moving between PCs over the clipboard.
import { Cancel01Icon, File01Icon, Image01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
import { useState } from "react";
import { Button, Ico } from "@/components/ui/fluent";
import { api, type StatusSnapshot, type TransferView } from "@/lib/api";
import { cn } from "@/lib/utils";

/** Finished transfers stay visible this long. */
const LINGER_SECS = 8;

function size(n: number) {
  if (n >= 1 << 30) return `${(n / (1 << 30)).toFixed(1)} GB`;
  if (n >= 1 << 20) return `${(n / (1 << 20)).toFixed(1)} MB`;
  return `${Math.max(1, Math.ceil(n / 1024))} KB`;
}

export function TransferPanel({ status }: { status: StatusSnapshot | null }) {
  const [hidden, setHidden] = useState<Set<string>>(new Set());
  const items = (status?.transfers ?? []).filter(
    (t) =>
      !hidden.has(t.key) &&
      // Copied pictures just arrive on the other PC's clipboard: no card unless it went wrong.
      (t.kind !== "image" || t.state === "failed" || t.state === "cancelled") &&
      (t.state === "active" || (t.ended_secs_ago ?? 0) < LINGER_SECS),
  );
  if (!items.length) return null;
  return (
    <div className="pointer-events-none fixed bottom-5 left-5 z-30 flex w-[360px] flex-col gap-2" aria-live="polite">
      {items.slice(0, 3).map((t) => (
        <TransferCard key={t.key} t={t} onClose={() => setHidden((h) => new Set(h).add(t.key))} />
      ))}
    </div>
  );
}

export function TransferCard({ t, onClose }: { t: TransferView; onClose: () => void }) {
  const pct = t.total ? Math.min(100, Math.round((t.done / t.total) * 100)) : 0;
  const sending = t.direction === "send";
  const what = t.kind === "image" ? "picture" : `“${t.label}”`;
  const title =
    t.state === "active"
      ? sending
        ? `Sending ${what} to ${t.peer}`
        : `Receiving ${what} from ${t.peer}`
      : t.state === "done"
        ? sending
          ? t.on_paste
            ? `Pasted on ${t.peer}`
            : `Sent to ${t.peer}`
          : t.on_paste
            ? `Pasted from ${t.peer}`
            : "Ready to paste"
        : t.state === "cancelled"
          ? sending
            ? `${t.peer} didn't take it`
            : "Transfer stopped"
          : "Transfer failed";
  const detail =
    t.state === "active"
      ? `${size(t.done)} of ${size(t.total)} · ${pct}%`
      : t.state === "done"
        ? sending
          ? `${t.kind === "image" ? "Picture" : t.label} · ${size(t.total)}`
          : t.on_paste
            ? `${t.label} · ${size(t.total)}`
            : `${t.kind === "image" ? "Picture" : t.label} from ${t.peer} · Ctrl+V to paste`
        : (t.error ?? (sending ? "Its clipboard settings or size limit refused it." : "The other PC cancelled it."));
  return (
    <div className="anim-toast pointer-events-auto rounded-[var(--radius-card)] bg-flyout p-3.5 shadow-flyout">
      <div className="flex items-start gap-3">
        <span
          className={cn(
            "mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--radius-control)]",
            t.state === "done" ? "bg-accent text-on-accent" : t.state === "active" ? "bg-accent-soft text-accent-text" : "bg-danger-bg text-danger",
          )}
        >
          <Ico icon={t.state === "done" ? Tick02Icon : t.kind === "image" ? Image01Icon : File01Icon} size={16} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-body-strong">{title}</div>
          <div className="mt-0.5 truncate text-caption text-fg-2 tabular">{detail}</div>
          {t.state === "active" && (
            <>
              <div className="mt-2 h-1 overflow-hidden rounded-full bg-divider">
                <div className="h-full rounded-full bg-accent transition-[width] duration-150" style={{ width: `${pct}%` }} />
              </div>
              <Button size="compact" variant="subtle" className="mt-1.5 -ml-2.5" onClick={() => api.cancelTransfer(t.key).catch(() => {})}>
                Cancel
              </Button>
            </>
          )}
          {t.state === "done" && !sending && t.kind === "files" && !t.on_paste && (
            <Button size="compact" variant="subtle" className="mt-1.5 -ml-2.5" onClick={() => (t.saved ? api.showReceived(t.saved) : api.openReceivedDir()).catch(() => api.openReceivedDir())}>
              Show files
            </Button>
          )}
        </div>
        <button onClick={onClose} aria-label="Dismiss" className="-mt-1 -mr-1.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-control)] text-fg-2 hover:bg-subtle-hover">
          <Ico icon={Cancel01Icon} size={13} />
        </button>
      </div>
    </div>
  );
}
