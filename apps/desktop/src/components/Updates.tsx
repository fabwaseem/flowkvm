import { RefreshIcon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Badge, Card, CardBody, CardHeader, Switch } from "@/components/ui/primitives";
import { api, errorText, type UpdateInfo } from "@/lib/api";

type Phase = "idle" | "checking" | "current" | "available" | "downloading" | "error";

/** Settings → Updates. Installs signed releases from GitHub; the app restarts afterwards. */
export function UpdatesCard({
  autoCheck,
  onAutoCheck,
}: {
  autoCheck: boolean;
  onAutoCheck: (v: boolean) => void;
}) {
  const [version, setVersion] = useState("");
  const [phase, setPhase] = useState<Phase>("idle");
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number | null }>({ done: 0, total: null });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.appVersion().then(setVersion);
    const un1 = listen<UpdateInfo>("update-available", (e) => {
      setUpdate(e.payload);
      setPhase((p) => (p === "downloading" ? p : "available"));
    });
    const un2 = listen<[number, number | null]>("update-progress", (e) =>
      setProgress({ done: e.payload[0], total: e.payload[1] }),
    );
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
    };
  }, []);

  const check = async () => {
    setPhase("checking");
    setError(null);
    try {
      const u = await api.checkUpdate();
      setUpdate(u);
      setPhase(u ? "available" : "current");
    } catch (e) {
      setError(errorText(e));
      setPhase("error");
    }
  };

  const install = async () => {
    setPhase("downloading");
    setError(null);
    try {
      await api.installUpdate(); // the app restarts when this succeeds
    } catch (e) {
      setError(errorText(e));
      setPhase("error");
    }
  };

  const pct = progress.total ? Math.round((progress.done / progress.total) * 100) : null;

  return (
    <Card>
      <CardHeader
        title="Updates"
        description="Signed releases from GitHub. Installing restarts FlowKVM; remote keys are released first."
        action={<Badge>v{version}</Badge>}
      />
      <CardBody className="space-y-3">
        <div className="flex items-center gap-3">
          {phase === "available" || phase === "downloading" ? (
            <Button onClick={install} disabled={phase === "downloading"}>
              {phase === "downloading"
                ? pct !== null
                  ? `Downloading… ${pct}%`
                  : "Downloading…"
                : `Install ${update?.version} and restart`}
            </Button>
          ) : (
            <Button variant="secondary" onClick={check} disabled={phase === "checking"}>
              <HugeiconsIcon icon={RefreshIcon} size={14} />
              {phase === "checking" ? "Checking…" : "Check for updates"}
            </Button>
          )}
          {phase === "current" && <span className="text-xs text-muted-foreground">You're on the latest version.</span>}
          {phase === "available" && update && (
            <span className="text-xs text-lime">Version {update.version} is available.</span>
          )}
          <label className="ml-auto flex items-center gap-2 text-xs text-muted-foreground">
            Check automatically
            <Switch checked={autoCheck} onCheckedChange={onAutoCheck} />
          </label>
        </div>
        {update?.notes && (phase === "available" || phase === "downloading") && (
          <pre className="max-h-40 overflow-auto rounded-md border bg-background p-2.5 font-sans text-xs whitespace-pre-wrap text-muted-foreground selectable">
            {update.notes}
          </pre>
        )}
        {error && (
          <p className="rounded-md border border-destructive/30 bg-destructive/5 p-2 text-xs text-destructive selectable">
            {error}
          </p>
        )}
      </CardBody>
    </Card>
  );
}
