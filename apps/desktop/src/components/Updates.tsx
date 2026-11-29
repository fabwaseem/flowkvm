// Update UI. The engine-side updater (src-tauri/src/updates.rs) checks and downloads in the
// background; these pieces show its state and offer "Restart to update".
import { listen } from "@tauri-apps/api/event";
import { createContext, Fragment, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { Button, Dialog, InfoBar, ProgressRing } from "@/components/ui/fluent";
import { api, errorText, type StatusSnapshot, type UpdateState } from "@/lib/api";
import { cn } from "@/lib/utils";

interface Ctx {
  state: UpdateState | null;
  check: () => Promise<void>;
  /** Ask (if PCs are connected) and restart into the new version. */
  restart: () => void;
}

const UpdatesCtx = createContext<Ctx>({ state: null, check: async () => {}, restart: () => {} });
export const useUpdates = () => useContext(UpdatesCtx);

const WHATS_NEW_KEY = "flowkvm.whatsNew";

export function UpdatesProvider({ status, children }: { status: StatusSnapshot | null; children: React.ReactNode }) {
  const [state, setState] = useState<UpdateState | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    api.updateState().then(setState).catch(() => {});
    const un = listen<UpdateState>("update-state", (e) => setState(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const check = useCallback(async () => {
    try {
      setState(await api.checkUpdate());
    } catch {
      /* state event carries the error */
    }
  }, []);

  const install = useCallback(async () => {
    setInstalling(true);
    setInstallError(null);
    // Remember the notes so the new version can show "What's new" after the restart.
    if (state?.version) {
      localStorage.setItem(WHATS_NEW_KEY, JSON.stringify({ version: state.version, notes: state.notes ?? "", shown: false }));
    }
    try {
      await api.installUpdate(); // the app restarts on success
    } catch (e) {
      setInstallError(errorText(e));
      setInstalling(false);
    }
  }, [state]);

  const restart = useCallback(() => {
    if (status && status.sessions.length > 0) setConfirm(true);
    else install();
  }, [status, install]);

  const value = useMemo(() => ({ state, check, restart }), [state, check, restart]);
  const names = status?.sessions.map((s) => s.name).join(", ");

  return (
    <UpdatesCtx.Provider value={value}>
      {children}
      <Dialog
        open={confirm}
        onOpenChange={(o) => !installing && setConfirm(o)}
        dismissable={!installing}
        title={`Restart to update to ${state?.version ?? ""}?`}
        footer={
          <>
            <Button variant="accent" disabled={installing} onClick={install}>
              {installing ? <ProgressRing size={16} /> : "Restart now"}
            </Button>
            <Button disabled={installing} onClick={() => setConfirm(false)}>
              Later
            </Button>
          </>
        }
      >
        <p className="text-body text-fg-2">
          FlowKVM closes for a few seconds while it updates, so {names} will disconnect briefly and reconnect by itself. Every key held on the other PC is released first.
        </p>
        {installError && <InfoBar severity="error" className="mt-4">{installError}</InfoBar>}
      </Dialog>
      <WhatsNew />
    </UpdatesCtx.Provider>
  );
}

/** Shown once after FlowKVM restarts into a new version. */
function WhatsNew() {
  const [info, setInfo] = useState<{ version: string; notes: string } | null>(null);
  useEffect(() => {
    let saved: { version: string; notes: string; shown: boolean } | null = null;
    try {
      saved = JSON.parse(localStorage.getItem(WHATS_NEW_KEY) ?? "null");
    } catch {
      saved = null;
    }
    if (!saved || saved.shown) return;
    api.appVersion().then((v) => {
      if (v === saved!.version) setInfo(saved);
      localStorage.setItem(WHATS_NEW_KEY, JSON.stringify({ ...saved, shown: true }));
    });
  }, []);
  if (!info) return null;
  return (
    <Dialog
      open
      onOpenChange={() => setInfo(null)}
      title={`What's new in FlowKVM ${info.version}`}
      width={560}
      footer={
        <Button variant="accent" onClick={() => setInfo(null)}>
          Got it
        </Button>
      }
    >
      <div className="max-h-[52vh] overflow-y-auto pr-1">
        <ReleaseNotes text={info.notes || "Improvements and fixes."} />
      </div>
    </Dialog>
  );
}

/** Small renderer for release notes: "### Heading", "- bullet" (with wrapped lines), **bold**, `code`. */
export function ReleaseNotes({ text, className }: { text: string; className?: string }) {
  const blocks: { kind: "h" | "li" | "p"; text: string }[] = [];
  for (const raw of text.replace(/\r/g, "").split("\n")) {
    const line = raw.trimEnd();
    // Release text after a "---" line is for the GitHub page (download instructions), not the app.
    if (/^-{3,}$/.test(line.trim())) break;
    if (!line.trim()) continue;
    if (/^#{1,6}\s/.test(line)) blocks.push({ kind: "h", text: line.replace(/^#+\s*/, "") });
    else if (/^\s*[-*]\s/.test(line)) blocks.push({ kind: "li", text: line.replace(/^\s*[-*]\s/, "") });
    else if (blocks.length && blocks[blocks.length - 1].kind === "li" && /^\s{2,}/.test(raw)) blocks[blocks.length - 1].text += " " + line.trim();
    else blocks.push({ kind: "p", text: line.trim() });
  }
  return (
    <div className={cn("space-y-1.5 text-body text-fg-2 selectable", className)}>
      {blocks.map((b, i) =>
        b.kind === "h" ? (
          <div key={i} className="pt-2 text-body-strong text-fg first:pt-0">
            {inline(b.text)}
          </div>
        ) : b.kind === "li" ? (
          <div key={i} className="flex gap-2.5 pl-1">
            <span className="mt-[9px] h-1 w-1 shrink-0 rounded-full bg-accent-text" />
            <span>{inline(b.text)}</span>
          </div>
        ) : (
          <p key={i}>{inline(b.text)}</p>
        ),
      )}
    </div>
  );
}

function inline(t: string) {
  return t.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((part, i) =>
    part.startsWith("**") ? (
      <b key={i} className="font-semibold text-fg">
        {part.slice(2, -2)}
      </b>
    ) : part.startsWith("`") ? (
      <code key={i} className="rounded bg-control px-1 font-mono text-caption">
        {part.slice(1, -1)}
      </code>
    ) : (
      <Fragment key={i}>{part}</Fragment>
    ),
  );
}

export function fmtBytes(n: number) {
  return n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`;
}

export function ago(unixSecs: number | null) {
  if (!unixSecs) return "never";
  const s = Math.max(0, Math.round(Date.now() / 1000 - unixSecs));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(unixSecs * 1000).toLocaleDateString();
}
