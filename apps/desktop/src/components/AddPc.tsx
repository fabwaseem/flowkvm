// "Add a PC": install FlowKVM on another PC from this one. This PC serves a download page on the
// local network while the dialog is open; the dialog follows the download and offers Connect as
// soon as FlowKVM runs on the new PC.
import { Copy01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useConnect } from "@/components/ConnectFlow";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { Button, Dialog, Dot, Ico, InfoBar, ProgressRing } from "@/components/ui/fluent";
import { api, errorText, type NearbyView, type ShareState, type StatusSnapshot } from "@/lib/api";
import { cn } from "@/lib/utils";

const AddPcCtx = createContext<{ open: () => void }>({ open: () => {} });
export const useAddPc = () => useContext(AddPcCtx);

export function AddPcProvider({ status, children }: { status: StatusSnapshot | null; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const value = useMemo(() => ({ open: () => setOpen(true) }), []);
  return (
    <AddPcCtx.Provider value={value}>
      {children}
      {open && status && <AddPcDialog status={status} onClose={() => setOpen(false)} />}
    </AddPcCtx.Provider>
  );
}

function AddPcDialog({ status, onClose }: { status: StatusSnapshot; onClose: () => void }) {
  const { connect } = useConnect();
  const [share, setShare] = useState<ShareState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  /** PCs already on the network when the dialog opened; anything new is the PC being added. */
  const known = useRef(new Set(status.nearby.map((n) => n.machine_id)));

  useEffect(() => {
    const un = listen<ShareState>("share-state", (e) => setShare(e.payload));
    api
      .shareStart()
      .then(setShare)
      .catch((e) => setError(errorText(e)));
    return () => {
      un.then((f) => f());
      api.shareStop().catch(() => {});
    };
  }, []);

  const downloaders = new Set(share?.downloads.map((d) => d.ip));
  // The new PC: unpaired, online, and either new since the dialog opened or the one that
  // downloaded the installer.
  const ready: NearbyView[] = status.nearby.filter(
    (n) => n.online && !n.paired && (downloaders.has(n.address) || !known.current.has(n.machine_id)),
  );

  const copy = useCallback(async (url: string) => {
    try {
      await navigator.clipboard.writeText(url);
      setCopied(url);
      window.setTimeout(() => setCopied(null), 1800);
    } catch {
      /* clipboard unavailable */
    }
  }, []);

  const primary = share?.urls[0];
  const others = share?.urls.slice(1) ?? [];

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title="Add a PC"
      width={600}
      footer={
        <Button variant={ready.length ? "standard" : "accent"} onClick={onClose}>
          Done
        </Button>
      }
    >
      <div className="space-y-5">
        <p className="text-body text-fg-2">
          Install FlowKVM on your other PC straight from this one. No internet or account needed.
        </p>

        {error || share?.error ? (
          <InfoBar severity="error" title="Can't share the installer">
            {error ?? share?.error}
          </InfoBar>
        ) : !share?.active ? (
          <div className="flex items-center gap-3 text-body text-fg-2">
            <ProgressRing size={18} />
            {share?.preparing ? "Getting the installer ready…" : "Starting…"}
          </div>
        ) : !primary ? (
          <InfoBar severity="warning">This PC isn't connected to a local network, so other PCs can't reach it.</InfoBar>
        ) : (
          <>
            <Step n={1} title="On the other PC, open a web browser and go to:">
              <div className="mt-2 flex items-center gap-2">
                <div className="flex h-12 min-w-0 flex-1 items-center rounded-[var(--radius-control)] border border-control-stroke bg-control px-4 font-mono text-[19px] font-semibold tracking-tight selectable">
                  {primary.replace(/^http:\/\//, "")}
                </div>
                <Button size="large" className="min-w-[110px]" onClick={() => copy(primary)}>
                  <Ico icon={copied === primary ? Tick02Icon : Copy01Icon} size={16} />
                  {copied === primary ? "Copied" : "Copy"}
                </Button>
              </div>
              {others.length > 0 && (
                <div className="mt-2 text-caption text-fg-3">
                  Doesn't open? Try {others.map((u) => u.replace(/^http:\/\//, "")).join(" or ")}.
                </div>
              )}
            </Step>
            <Step n={2} title="Download and run the installer there" />
            <Step n={3} title="Connect when it shows up below" />

            <div className="rounded-[var(--radius-card)] border border-card-stroke bg-card">
              {share.downloads.length === 0 && ready.length === 0 && (
                <Row>
                  <Dot tone="warning" pulse />
                  <span className="text-body text-fg-2">Waiting for the other PC to open the link…</span>
                </Row>
              )}
              {share.downloads
                .filter((d) => !ready.some((r) => r.address === d.ip))
                .map((d) => (
                  <Row key={`${d.ip}-${d.started}`}>
                    {d.done ? <Dot tone="success" /> : <ProgressRing size={16} value={share.size ? d.sent / share.size : undefined} />}
                    <span className="min-w-0 flex-1 text-body">
                      {d.done ? (
                        <>
                          Downloaded by <b>{d.ip}</b>. Run it on that PC; it appears here when FlowKVM opens.
                        </>
                      ) : (
                        <>
                          Downloading to <b>{d.ip}</b>… {share.size ? Math.round((d.sent / share.size) * 100) : 0}%
                        </>
                      )}
                    </span>
                  </Row>
                ))}
              {ready.map((n) => (
                <Row key={n.machine_id} className="anim-fade">
                  <DeviceGlyph kind={n.device} size={30} />
                  <div className="min-w-0 flex-1">
                    <div className="text-body-strong">{n.name} is ready</div>
                    <div className="text-caption text-fg-2">FlowKVM is running there · {n.address}</div>
                  </div>
                  <Button
                    variant="accent"
                    onClick={() => {
                      onClose();
                      connect(n);
                    }}
                  >
                    Connect
                  </Button>
                </Row>
              ))}
            </div>
            <p className="text-caption text-fg-3">
              The link works while this window is open. Windows may say “Windows protected your PC” on the other PC: click More info, then Run anyway.
            </p>
          </>
        )}
      </div>
    </Dialog>
  );
}

function Step({ n, title, children }: { n: number; title: string; children?: React.ReactNode }) {
  return (
    <div className="flex gap-3">
      <span className="mt-px flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-accent-soft text-caption font-semibold text-accent-text">{n}</span>
      <div className="min-w-0 flex-1">
        <div className="text-body">{title}</div>
        {children}
      </div>
    </div>
  );
}

function Row({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn("flex min-h-[56px] items-center gap-3 border-b border-divider px-4 py-2.5 last:border-b-0", className)}>{children}</div>;
}
