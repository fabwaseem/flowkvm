// Clipboard history across PCs: text copied lately on any PC, to copy again (it then goes to
// the other PCs too, as usual).
import { Copy01Icon, Delete02Icon } from "@hugeicons/core-free-icons";
import { useState } from "react";
import { Button, Ico, SectionTitle } from "@/components/ui/fluent";
import { api, type ClipEntry } from "@/lib/api";
import { usePoll, type Push } from "@/lib/hooks";
import { cn } from "@/lib/utils";

function ago(s: number) {
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  return `${Math.floor(s / 3600)} h ago`;
}

export function ClipHistory({ push }: { push: Push }) {
  const { data } = usePoll<ClipEntry[]>(api.clipboardHistory, 1500);
  const [all, setAll] = useState(false);
  const items = data ?? [];
  if (!items.length) return null;
  const shown = all ? items : items.slice(0, 5);
  return (
    <>
      <SectionTitle
        action={
          <Button variant="subtle" size="compact" onClick={() => api.clearClipboardHistory().catch(() => {})}>
            <Ico icon={Delete02Icon} size={14} /> Clear
          </Button>
        }
      >
        Clipboard history
      </SectionTitle>
      <div className="surface-card divide-y divide-divider">
        {shown.map((c, i) => (
          <button
            key={`${i}-${c.text.slice(0, 20)}`}
            className={cn("flex w-full items-center gap-3 px-4 py-2.5 text-left hover:bg-subtle-hover")}
            title="Copy again (on every PC)"
            onClick={() =>
              api
                .copyFromHistory(i)
                .then(() => push("success", "Copied. Paste it on any PC."))
                .catch(() => {})
            }
          >
            <Ico icon={Copy01Icon} size={14} className="shrink-0 text-fg-2" />
            <span className="min-w-0 flex-1 truncate text-body">{c.text.replace(/\s+/g, " ").trim()}</span>
            <span className="shrink-0 text-caption text-fg-2">
              {c.from} · {ago(c.secs_ago)}
            </span>
          </button>
        ))}
      </div>
      {items.length > 5 && (
        <Button variant="subtle" size="compact" className="mt-1" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${items.length}`}
        </Button>
      )}
    </>
  );
}
