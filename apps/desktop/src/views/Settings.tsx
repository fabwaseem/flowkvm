import { FolderOpenIcon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Badge, Card, CardBody, CardHeader, Input, Label, NativeSelect, Switch } from "@/components/ui/primitives";
import { api, errorText, type Config, type StatusSnapshot } from "@/lib/api";
import type { Toast } from "@/lib/hooks";
import { UpdatesCard } from "@/components/Updates";

type Push = (k: Toast["kind"], t: string) => void;

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="grid grid-cols-[220px_1fr] items-center gap-4 py-2">
      <div>
        <Label className="text-[13px] text-foreground">{label}</Label>
        {hint && <p className="mt-0.5 text-[11px] text-subtle">{hint}</p>}
      </div>
      <div className="max-w-[360px]">{children}</div>
    </div>
  );
}

function Toggle({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) {
  return <Switch checked={checked} onCheckedChange={onChange} />;
}

export function Settings({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const [saved, setSaved] = useState<Config | null>(null);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    api.config().then((c) => {
      setSaved(c);
      setCfg(structuredClone(c));
    });
  }, []);

  if (!cfg || !saved) return <div className="text-muted-foreground">Loading…</div>;
  const dirty = JSON.stringify(cfg) !== JSON.stringify(saved);
  const roleChanged = cfg.role !== saved.role;
  const set = (f: (c: Config) => void) =>
    setCfg((c) => {
      const n = structuredClone(c!);
      f(n);
      return n;
    });
  const num = (v: string, fallback: number) => {
    const n = parseInt(v, 10);
    return Number.isFinite(n) ? n : fallback;
  };

  const save = async () => {
    setSaving(true);
    try {
      await api.saveConfig(cfg);
      const fresh = await api.config();
      setSaved(fresh);
      setCfg(structuredClone(fresh));
      push("success", roleChanged ? `Role changed to ${cfg.role}; networking restarted` : "Settings saved");
      refresh();
    } catch (e) {
      push("error", errorText(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mx-auto max-w-[920px] space-y-4 pb-16">
      <UpdatesCard
        autoCheck={cfg.app.auto_check_updates}
        onAutoCheck={(v) => set((c) => (c.app.auto_check_updates = v))}
      />
      <Card>
        <CardHeader title="Role" description="The host owns the physical keyboard and mouse; clients receive input." />
        <CardBody>
          <Field label="This machine is the" hint="Changing the role restarts networking">
            <NativeSelect value={cfg.role} onChange={(e) => set((c) => (c.role = e.target.value as Config["role"]))}>
              <option value="host">Host (has the mouse & keyboard)</option>
              <option value="client">Client (laptop being controlled)</option>
            </NativeSelect>
          </Field>
          <Field label="Display name" hint="Empty uses the computer name">
            <Input value={cfg.machine_name} placeholder={status.machine_name} onChange={(e) => set((c) => (c.machine_name = e.target.value))} />
          </Field>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Application" />
        <CardBody>
          <Field label="Start with Windows">
            <Toggle checked={cfg.app.start_with_windows} onChange={(v) => set((c) => (c.app.start_with_windows = v))} />
          </Field>
          <Field label="Close to tray" hint="Closing the window keeps the engine running">
            <Toggle checked={cfg.app.minimize_to_tray} onChange={(v) => set((c) => (c.app.minimize_to_tray = v))} />
          </Field>
          <Field label="Log level">
            <NativeSelect value={cfg.app.log_level} onChange={(e) => set((c) => (c.app.log_level = e.target.value))}>
              {["error", "warn", "info", "debug", "trace"].map((l) => (
                <option key={l}>{l}</option>
              ))}
            </NativeSelect>
          </Field>
          <Field label="Data & logs" hint="Config, identity, paired devices and log files">
            <Button size="sm" variant="secondary" onClick={() => api.openConfigDir()}>
              <HugeiconsIcon icon={FolderOpenIcon} size={14} /> Open folder
            </Button>
          </Field>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Network" description="FlowKVM only talks to paired devices over mutually-authenticated TLS 1.3." />
        <CardBody>
          {cfg.role === "host" ? (
            <Field label="Network interface" hint="Where the host listens and announces">
              <NativeSelect value={cfg.network.bind_address} onChange={(e) => set((c) => (c.network.bind_address = e.target.value))}>
                <option value="0.0.0.0">All interfaces</option>
                {status.interfaces.map((i) => (
                  <option key={i.ip} value={i.ip}>
                    {i.name} — {i.ip}/{i.prefix_len}
                  </option>
                ))}
              </NativeSelect>
            </Field>
          ) : (
            <Field label="Host address" hint="Optional. Overrides discovery, e.g. 192.168.1.20">
              <Input
                value={cfg.network.host_address}
                placeholder="automatic (discovery)"
                onChange={(e) => set((c) => (c.network.host_address = e.target.value))}
              />
            </Field>
          )}
          <Field label="TCP port">
            <Input type="number" value={cfg.network.port} onChange={(e) => set((c) => (c.network.port = num(e.target.value, c.network.port)))} />
          </Field>
          <Field label="Discovery (UDP)" hint={`Port ${cfg.network.discovery_port}`}>
            <Toggle checked={cfg.network.discovery} onChange={(v) => set((c) => (c.network.discovery = v))} />
          </Field>
          <Field label="Automatic reconnect">
            <Toggle checked={cfg.network.auto_reconnect} onChange={(v) => set((c) => (c.network.auto_reconnect = v))} />
          </Field>
          <Field label="Wi-Fi low-latency mode" hint="While connected: disables Wi-Fi power saving and background scans (uses a little more battery)">
            <Toggle checked={cfg.network.wifi_low_latency} onChange={(v) => set((c) => (c.network.wifi_low_latency = v))} />
          </Field>
          <Field label="Heartbeat (ms)" hint="Liveness probe interval">
            <Input type="number" value={cfg.network.heartbeat_ms} onChange={(e) => set((c) => (c.network.heartbeat_ms = num(e.target.value, c.network.heartbeat_ms)))} />
          </Field>
          <Field label="Session timeout (ms)" hint="Silence before a session is dropped">
            <Input type="number" value={cfg.network.session_timeout_ms} onChange={(e) => set((c) => (c.network.session_timeout_ms = num(e.target.value, c.network.session_timeout_ms)))} />
          </Field>
          <Field label="Client watchdog (ms)" hint="Silence before the client releases every held key">
            <Input type="number" value={cfg.network.watchdog_ms} onChange={(e) => set((c) => (c.network.watchdog_ms = num(e.target.value, c.network.watchdog_ms)))} />
          </Field>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Input" />
        <CardBody>
          <Field label="Emergency hotkey" hint="Restores local control and releases all remote keys">
            <Input className="font-mono" value={cfg.input.emergency_hotkey} onChange={(e) => set((c) => (c.input.emergency_hotkey = e.target.value))} />
          </Field>
          <Field label="Mouse mode" hint="Absolute is exact; relative suits games reading raw input">
            <NativeSelect value={cfg.input.mouse_mode} onChange={(e) => set((c) => (c.input.mouse_mode = e.target.value as "absolute" | "relative"))}>
              <option value="absolute">Absolute (recommended)</option>
              <option value="relative">Relative</option>
            </NativeSelect>
          </Field>
          <Field label="Block switching while a button is held" hint="Prevents dragging off the screen by accident">
            <Toggle checked={cfg.input.lock_while_button_held} onChange={(v) => set((c) => (c.input.lock_while_button_held = v))} />
          </Field>
          <Field label="Corner dead zone (px)" hint="No switching this close to a corner">
            <Input type="number" value={cfg.input.corner_dead_zone_px} onChange={(e) => set((c) => (c.input.corner_dead_zone_px = num(e.target.value, 0)))} />
          </Field>
          <Field label="Switch cooldown (ms)" hint="Minimum time between switches">
            <Input type="number" value={cfg.input.switch_cooldown_ms} onChange={(e) => set((c) => (c.input.switch_cooldown_ms = num(e.target.value, 0)))} />
          </Field>
          <Field label="Edge tolerance (px)" hint="Gap still treated as touching screens">
            <Input type="number" value={cfg.input.adjacency_tolerance_px} onChange={(e) => set((c) => (c.input.adjacency_tolerance_px = num(e.target.value, 8)))} />
          </Field>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Clipboard" description="Text only. Sent over the same encrypted connection." />
        <CardBody>
          <Field label="Synchronize clipboard">
            <Toggle checked={cfg.clipboard.enabled} onChange={(v) => set((c) => (c.clipboard.enabled = v))} />
          </Field>
          <Field label="Maximum size (KB)">
            <Input
              type="number"
              value={Math.round(cfg.clipboard.max_bytes / 1024)}
              onChange={(e) => set((c) => (c.clipboard.max_bytes = num(e.target.value, 256) * 1024))}
            />
          </Field>
        </CardBody>
      </Card>

      {dirty && (
        <div className="fixed right-6 bottom-5 left-[224px] z-10 mx-auto flex max-w-[920px] items-center gap-3 rounded-lg border border-border-strong bg-elevated px-4 py-2.5 shadow-xl shadow-black/50">
          <Badge tone="warn">Unsaved changes</Badge>
          {roleChanged && <span className="text-xs text-muted-foreground">Role change restarts networking and drops sessions.</span>}
          <div className="ml-auto flex gap-2">
            <Button size="sm" variant="ghost" onClick={() => setCfg(structuredClone(saved))}>
              Discard
            </Button>
            <Button size="sm" onClick={save} disabled={saving}>
              {saving ? "Saving…" : "Save"}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
