import { t } from "@/lib/i18n";
import {
  Activity01Icon,
  Home01Icon,
  LaptopIcon,
  DashboardSquare02Icon,
  Settings01Icon,
  UnavailableIcon,
  PinIcon,
} from "@hugeicons/core-free-icons";
import { Component, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { AddPcProvider } from "@/components/AddPc";
import { ConnectFlowProvider, useConnect } from "@/components/ConnectFlow";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { UpdatesProvider, useUpdates } from "@/components/Updates";
import { Button, Dialog, Dot, Ico, InfoBar, ProgressRing, type Icon } from "@/components/ui/fluent";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type StatusSnapshot } from "@/lib/api";
import { headline } from "@/lib/describe";
import { useEngine, useEngineEvent, type Push, type Toast } from "@/lib/hooks";
import { cn } from "@/lib/utils";
import { Arrangement } from "@/views/Arrangement";
import { Devices } from "@/views/Devices";
import { Diagnostics } from "@/views/Diagnostics";
import { Home } from "@/views/Home";
import { Settings } from "@/views/Settings";

export type View = "home" | "devices" | "layout" | "diagnostics" | "settings";

const NAV: { id: View; label: string; icon: Icon }[] = [
  { id: "home", label: "Home", icon: Home01Icon },
  { id: "devices", label: "Devices", icon: LaptopIcon },
  { id: "layout", label: "Screen layout", icon: DashboardSquare02Icon },
  { id: "diagnostics", label: "Diagnostics", icon: Activity01Icon },
  { id: "settings", label: "Settings", icon: Settings01Icon },
];

const TITLES: Record<View, string> = {
  home: "Home",
  devices: "Devices",
  layout: "Screen layout",
  diagnostics: "Diagnostics",
  settings: "Settings",
};

export default function App() {
  const [view, setView] = useState<View>("home");
  const { status, refresh, toasts, push, dismiss } = useEngine();

  useNativeFeel();

  return (
    <UpdatesProvider status={status}>
      <ConnectFlowProvider status={status} refresh={refresh} onArrange={() => setView("layout")}>
        <AddPcProvider status={status}>
          <ErrorToasts push={push} />
          <PhoneRequests />
          <div className="flex h-full">
            <Sidebar view={view} setView={setView} status={status} refresh={refresh} push={push} />
            <main className="relative min-w-0 flex-1 overflow-hidden rounded-tl-[var(--radius-overlay)] border-t border-l border-layer-stroke bg-layer">
              <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
                <div key={view} className="anim-page mx-auto max-w-[1060px] px-10 pt-7 pb-12">
                  <h1 className="mb-6 text-title">{t(TITLES[view])}</h1>
                  <UpdateBar onOpen={() => setView("settings")} hidden={view === "settings"} />
                  <ErrorBoundary>
                    {!status ? (
                      <div className="flex items-center gap-3 text-fg-2">
                        <ProgressRing size={20} /> Starting FlowKVM…
                      </div>
                    ) : view === "home" ? (
                      <Home status={status} refresh={refresh} push={push} onNavigate={setView} />
                    ) : view === "devices" ? (
                      <Devices status={status} refresh={refresh} push={push} />
                    ) : view === "layout" ? (
                      <Arrangement status={status} push={push} />
                    ) : view === "diagnostics" ? (
                      <Diagnostics status={status} push={push} />
                    ) : (
                      <Settings status={status} refresh={refresh} push={push} />
                    )}
                  </ErrorBoundary>
                </div>
              </div>
            </main>
          </div>
          <Toasts toasts={toasts} dismiss={dismiss} />
        </AddPcProvider>
      </ConnectFlowProvider>
    </UpdatesProvider>
  );
}

/* ───────────────────────────── Sidebar ───────────────────────────── */

function Sidebar({
  view,
  setView,
  status,
  refresh,
  push,
}: {
  view: View;
  setView: (v: View) => void;
  status: StatusSnapshot | null;
  refresh: () => void;
  push: Push;
}) {
  const h = status ? headline(status) : null;
  const release = async () => {
    try {
      await api.emergencyRelease();
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  return (
    <nav className="flex w-[272px] shrink-0 flex-col px-2 pt-1 pb-3" aria-label="Main">
      {/* This PC */}
      <div className="mx-1 mb-3 flex items-center gap-3 rounded-[var(--radius-card)] px-2 py-3">
        <div className="flex h-14 w-16 items-center justify-center">
          {status && <DeviceGlyph kind={status.device} size={60} active={status.role === "host" ? status.control_is_local : false} />}
        </div>
        <div className="min-w-0 flex-1">
          <div className="truncate text-body-strong">{status?.machine_name ?? "FlowKVM"}</div>
          {h && (
            <div className="mt-0.5 flex items-center gap-1.5 text-caption text-fg-2">
              <Dot tone={h.tone} pulse={h.tone === "warning"} />
              <span className="truncate">{h.title}</span>
            </div>
          )}
        </div>
      </div>

      <div
        className="flex flex-col gap-0.5"
        role="tablist"
        aria-orientation="vertical"
        aria-label="Pages"
        onKeyDown={(e) => {
          // Arrow keys move between pages, like any vertical tab list.
          const i = NAV.findIndex((n) => n.id === view);
          const next = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? NAV.length - 1 : null;
          if (next === null) return;
          e.preventDefault();
          const n = NAV[(next + NAV.length) % NAV.length];
          setView(n.id);
          document.getElementById(`tab-${n.id}`)?.focus();
        }}
      >
        {NAV.map((n) => {
          const selected = view === n.id;
          return (
            <button
              key={n.id}
              id={`tab-${n.id}`}
              role="tab"
              aria-selected={selected}
              tabIndex={selected ? 0 : -1}
              onClick={() => setView(n.id)}
              className={cn(
                "relative flex h-9 items-center gap-3.5 rounded-[var(--radius-control)] px-3 text-body transition-colors",
                selected ? "bg-subtle-hover" : "hover:bg-subtle-hover active:bg-subtle-press",
              )}
            >
              <span
                className={cn(
                  "absolute top-1/2 left-0 w-[3px] -translate-y-1/2 rounded-full bg-accent transition-all duration-200",
                  selected ? "h-4 opacity-100" : "h-2 opacity-0",
                )}
              />
              <Ico icon={n.icon} size={18} strokeWidth={1.6} className={selected ? "text-accent-text" : "text-fg"} />
              {t(n.label)}
            </button>
          );
        })}
      </div>

      <div className="mt-auto space-y-1">
        <UpdatePill onOpen={() => setView("settings")} />
        {status?.role === "host" && status.sessions.length > 0 && (
          <button
            onClick={() => api.setStay(!status.stay).then(refresh)}
            aria-pressed={status.stay}
            title="Screen edges stop switching PCs while this is on (keyboard shortcuts still switch)"
            className={cn(
              "flex h-9 w-full items-center gap-3.5 rounded-[var(--radius-control)] px-3 text-body transition-colors hover:bg-subtle-hover",
              status.stay || status.auto_stay ? "text-fg" : "text-fg-2 hover:text-fg",
            )}
          >
            <Ico icon={PinIcon} size={18} strokeWidth={1.6} className={status.stay || status.auto_stay ? "text-accent-text" : undefined} />
            <span className="flex-1 truncate text-left whitespace-nowrap">
              {status.auto_stay && !status.stay ? "Staying here (full screen)" : status.stay ? "Staying on this PC" : "Stay on this PC"}
            </span>
          </button>
        )}
        <button
          onClick={release}
          title={status ? `Return the pointer to this PC and release all keys (${status.emergency_hotkey})` : undefined}
          className="flex h-9 w-full items-center gap-3.5 rounded-[var(--radius-control)] px-3 text-body text-fg-2 transition-colors hover:bg-subtle-hover hover:text-fg"
        >
          <Ico icon={UnavailableIcon} size={18} strokeWidth={1.6} />
          <span className="flex-1 truncate text-left whitespace-nowrap">Release control</span>
        </button>
      </div>
    </nav>
  );
}

/* ───────────────────────────── Update banner ───────────────────────────── */

function UpdateBar({ onOpen, hidden }: { onOpen: () => void; hidden: boolean }) {
  const { state, restart } = useUpdates();
  const [dismissed, setDismissed] = useState<string | null>(null);
  if (hidden || state?.phase !== "ready" || !state.version || dismissed === state.version) return null;
  return (
    <InfoBar
      severity="success"
      title={`FlowKVM ${state.version} is ready`}
      className="mb-5"
      onClose={() => setDismissed(state.version)}
      action={
        <div className="flex gap-2">
          <Button size="compact" variant="subtle" onClick={onOpen}>
            What's new
          </Button>
          <Button size="compact" variant="accent" onClick={restart}>
            Restart to update
          </Button>
        </div>
      }
    >
      Downloaded and verified. Restarting takes a few seconds.
    </InfoBar>
  );
}

/** Sidebar status for downloads and ready updates (like the badge other desktop apps show). */
function UpdatePill({ onOpen }: { onOpen: () => void }) {
  const { state, restart } = useUpdates();
  if (state?.phase === "downloading") {
    const pct = state.total ? Math.round((state.downloaded / state.total) * 100) : null;
    return (
      <button onClick={onOpen} className="flex h-9 w-full items-center gap-3.5 rounded-[var(--radius-control)] px-3 text-body text-fg-2 hover:bg-subtle-hover">
        <ProgressRing size={18} value={pct !== null ? pct / 100 : undefined} />
        <span className="flex-1 truncate text-left">Downloading update{pct !== null ? ` · ${pct}%` : "…"}</span>
      </button>
    );
  }
  if (state?.phase === "ready") {
    return (
      <button
        onClick={restart}
        title={`FlowKVM ${state.version} is downloaded. Restart to finish updating.`}
        className="anim-fade flex h-9 w-full items-center gap-3.5 rounded-[var(--radius-control)] bg-accent-soft px-3 text-body font-semibold text-accent-text transition-colors hover:bg-accent/20"
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
          <path d="M20 11a8 8 0 1 0-2.34 5.66" />
          <path d="M20 4v7h-7" />
        </svg>
        <span className="flex-1 truncate text-left">Restart to update</span>
        <span className="text-caption font-normal">{state.version}</span>
      </button>
    );
  }
  return null;
}

/* ───────────────────────────── Notifications ───────────────────────────── */

/** Engine errors as toasts, except while the connect dialog shows them itself. */
/** A phone asks to control this PC: Accept / Decline, like connecting two PCs. */
function PhoneRequests() {
  const [req, setReq] = useState<{ id: string; name: string } | null>(null);
  useEffect(() => {
    const a = listen<{ id: string; name: string }>("phone-request", (e) => setReq(e.payload));
    const b = listen<{ id: string }>("phone-request-done", (e) => setReq((r) => (r && r.id === e.payload.id ? null : r)));
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  }, []);
  const answer = (accept: boolean) => {
    if (req) api.phoneDecide(req.id, accept).catch(() => {});
    setReq(null);
  };
  return (
    <Dialog
      open={!!req}
      onOpenChange={(o) => !o && answer(false)}
      title={t("Allow this phone to control this PC?")}
      footer={
        <>
          <Button variant="accent" onClick={() => answer(true)}>
            {t("Accept")}
          </Button>
          <Button onClick={() => answer(false)}>{t("Decline")}</Button>
        </>
      }
    >
      <p className="text-body">
        <b>{req?.name}</b> {t("wants to use this PC as a touchpad and keyboard. Accept only if it's your phone.")}
      </p>
    </Dialog>
  );
}

function ErrorToasts({ push }: { push: Push }) {
  const { busy } = useConnect();
  const busyRef = useRef(busy);
  busyRef.current = busy;
  useEngineEvent((ev) => {
    if (ev.type === "error" && !busyRef.current) push("error", ev.message);
  });
  return null;
}

function Toasts({ toasts, dismiss }: { toasts: Toast[]; dismiss: (id: number) => void }) {
  return (
    <div className="pointer-events-none fixed right-5 bottom-5 z-30 flex w-[380px] flex-col gap-2" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className="anim-toast pointer-events-auto rounded-[var(--radius-card)] bg-flyout shadow-flyout">
          <InfoBar
            severity={t.kind === "error" ? "error" : t.kind === "success" ? "success" : "info"}
            onClose={() => dismiss(t.id)}
            className="border-0"
          >
            {t.text}
          </InfoBar>
        </div>
      ))}
    </div>
  );
}

/* ───────────────────────────── Native behaviour ───────────────────────────── */

/** Behave like a desktop app, not a web page. */
function useNativeFeel() {
  const apply = useCallback(async () => {
    try {
      const info = await api.uiInfo();
      document.documentElement.classList.toggle("mica", info.mica);
    } catch {
      /* not in Tauri */
    }
  }, []);
  useEffect(() => {
    apply();
    const noMenu = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (!t.closest("input, textarea, .selectable")) e.preventDefault();
    };
    const keys = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      const blocked =
        (!import.meta.env.DEV && (k === "f5" || ((e.ctrlKey || e.metaKey) && k === "r"))) ||
        ((e.ctrlKey || e.metaKey) && ["p", "f", "g", "u", "j", "s"].includes(k)) ||
        k === "f3" ||
        k === "f7" ||
        (e.altKey && (k === "arrowleft" || k === "arrowright"));
      if (blocked) e.preventDefault();
    };
    const noDrop = (e: DragEvent) => e.preventDefault();
    window.addEventListener("contextmenu", noMenu);
    window.addEventListener("keydown", keys);
    window.addEventListener("dragover", noDrop);
    window.addEventListener("drop", noDrop);
    return () => {
      window.removeEventListener("contextmenu", noMenu);
      window.removeEventListener("keydown", keys);
      window.removeEventListener("dragover", noDrop);
      window.removeEventListener("drop", noDrop);
    };
  }, [apply]);
}

export class ErrorBoundary extends Component<{ children: ReactNode; root?: boolean }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    if (this.state.error && this.props.root)
      return (
        <div className="flex h-full items-center justify-center p-10">
          <InfoBar
            severity="error"
            title="FlowKVM hit a problem"
            className="max-w-[560px]"
            action={
              <Button size="compact" onClick={() => window.location.reload()}>
                Reload
              </Button>
            }
          >
            {this.state.error.message}. Input sharing keeps running; reloading only restarts this window.
          </InfoBar>
        </div>
      );
    if (this.state.error)
      return (
        <InfoBar
          severity="error"
          title="This page hit a problem"
          action={
            <Button size="compact" onClick={() => this.setState({ error: null })}>
              Retry
            </Button>
          }
        >
          {this.state.error.message}
        </InfoBar>
      );
    return this.props.children;
  }
}
