import {
  Activity01Icon,
  Alert02Icon,
  DashboardSquare01Icon,
  DragDropIcon,
  Link01Icon,
  Settings02Icon,
} from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import lockup from "@/assets/flowkvm-lockup.svg";
import { StatePill } from "@/components/status";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/primitives";
import { api, errorText } from "@/lib/api";
import { useEngine } from "@/lib/hooks";
import { cn } from "@/lib/utils";
import { Arrangement } from "@/views/Arrangement";
import { Dashboard } from "@/views/Dashboard";
import { Devices } from "@/views/Devices";
import { Diagnostics } from "@/views/Diagnostics";
import { Settings } from "@/views/Settings";

type View = "dashboard" | "arrangement" | "devices" | "diagnostics" | "settings";

const NAV: { id: View; label: string; icon: typeof DashboardSquare01Icon }[] = [
  { id: "dashboard", label: "Dashboard", icon: DashboardSquare01Icon },
  { id: "arrangement", label: "Arrangement", icon: DragDropIcon },
  { id: "devices", label: "Devices", icon: Link01Icon },
  { id: "diagnostics", label: "Diagnostics", icon: Activity01Icon },
  { id: "settings", label: "Settings", icon: Settings02Icon },
];

export default function App() {
  const [view, setView] = useState<View>("dashboard");
  const { status, refresh, toasts, push } = useEngine();
  const [updateVersion, setUpdateVersion] = useState<string | null>(null);
  useEffect(() => {
    const un = listen<{ version: string }>("update-available", (e) => setUpdateVersion(e.payload.version));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const toggleSharing = async (on: boolean) => {
    try {
      await api.setSharing(on);
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };

  return (
    <div className="flex h-full">
      <aside className="flex w-[200px] shrink-0 flex-col border-r bg-card">
        <div className="flex h-14 items-center px-4">
          <img src={lockup} alt="FlowKVM" className="h-7 w-auto" draggable={false} />
        </div>
        <nav className="flex flex-col gap-0.5 px-2">
          {NAV.map((n) => (
            <button
              key={n.id}
              onClick={() => setView(n.id)}
              className={cn(
                "flex h-8 items-center gap-2.5 rounded-md px-2.5 text-[13px] transition-colors",
                view === n.id
                  ? "bg-accent text-foreground"
                  : "text-muted-foreground hover:bg-accent/60 hover:text-foreground",
              )}
            >
              <HugeiconsIcon
                icon={n.icon}
                size={16}
                strokeWidth={1.6}
                className={view === n.id ? "text-lime" : undefined}
              />
              {n.label}
            </button>
          ))}
        </nav>
        <div className="mt-auto space-y-1 border-t px-4 py-3 text-[11px] text-subtle">
          <div className="truncate text-muted-foreground">{status?.machine_name ?? "…"}</div>
          <div>
            {status ? (status.role === "host" ? "Host · shares input" : "Client · receives input") : ""}
          </div>
          <div>v{status?.app_version ?? ""}</div>
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center gap-3 border-b px-5">
          <h1 className="font-display text-[15px] font-semibold capitalize">{view}</h1>
          <div className="ml-auto flex items-center gap-3">
            {status && <StatePill state={status.state} />}
            {status?.role === "host" && (
              <label className="flex h-7 items-center gap-2 rounded-md border border-border-strong bg-elevated px-2.5 text-xs">
                <span className="text-muted-foreground">Sharing</span>
                <Switch checked={status.sharing_enabled} onCheckedChange={toggleSharing} />
              </label>
            )}
            <Button
              variant="destructive"
              size="sm"
              title={status ? `Emergency release (${status.emergency_hotkey})` : "Emergency release"}
              onClick={async () => {
                await api.emergencyRelease();
                refresh();
              }}
            >
              <HugeiconsIcon icon={Alert02Icon} size={14} strokeWidth={1.8} />
              Release
            </Button>
          </div>
        </header>

        {updateVersion && view !== "settings" && (
          <div className="flex items-center gap-3 border-b border-lime/30 bg-lime/[0.06] px-5 py-2 text-[13px]">
            <span>
              FlowKVM <span className="font-medium text-lime">{updateVersion}</span> is available.
            </span>
            <Button size="sm" className="ml-auto" onClick={() => setView("settings")}>
              Update
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setUpdateVersion(null)}>
              Later
            </Button>
          </div>
        )}
        <main className="min-h-0 flex-1 overflow-y-auto p-5">
          {!status ? (
            <div className="text-muted-foreground">Starting engine…</div>
          ) : view === "dashboard" ? (
            <Dashboard status={status} onNavigate={setView} />
          ) : view === "arrangement" ? (
            <Arrangement status={status} push={push} />
          ) : view === "devices" ? (
            <Devices status={status} refresh={refresh} push={push} />
          ) : view === "diagnostics" ? (
            <Diagnostics status={status} />
          ) : (
            <Settings status={status} refresh={refresh} push={push} />
          )}
        </main>
      </div>

      <div className="pointer-events-none fixed right-4 bottom-4 flex w-[340px] flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            className={cn(
              "pointer-events-auto rounded-md border bg-elevated px-3 py-2.5 text-[13px] shadow-lg shadow-black/40",
              t.kind === "error" && "border-destructive/50",
              t.kind === "success" && "border-lime/50",
            )}
          >
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}
