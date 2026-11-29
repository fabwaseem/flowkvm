import {
  ComputerIcon,
  Copy01Icon,
  Download04Icon,
  FolderOpenIcon,
  InformationCircleIcon,
  KeyboardIcon,
  Mouse01Icon,
  RefreshIcon,
  Shield01Icon,
  Wifi01Icon,
} from "@hugeicons/core-free-icons";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import {
  Button,
  Expander,
  Ico,
  InfoBar,
  NumberBox,
  ProgressRing,
  SectionTitle,
  Select,
  SettingsCard,
  Stack,
  SubRow,
  TextBox,
  Toggle,
} from "@/components/ui/fluent";
import { api, errorText, type StatusSnapshot, type UpdateInfo } from "@/lib/api";
import { useConfig, type Push } from "@/lib/hooks";

export function Settings({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const { cfg, update } = useConfig(push, refresh);
  if (!cfg)
    return (
      <div className="flex items-center gap-3 text-fg-2">
        <ProgressRing /> Loading settings…
      </div>
    );

  return (
    <div>
      <UpdatesSection autoCheck={cfg.app.auto_check_updates} onAutoCheck={(v) => update((c) => (c.app.auto_check_updates = v))} />

      <SectionTitle>This PC</SectionTitle>
      <Stack>
        <SettingsCard icon={ComputerIcon} title="Name" description="How this PC appears on your other PCs">
          <CommitText value={cfg.machine_name} placeholder={status.machine_name} onCommit={(v) => update((c) => (c.machine_name = v))} />
        </SettingsCard>
        <SettingsCard icon={RefreshIcon} title="Start with Windows" description="Start minimised in the system tray so your PCs reconnect after a restart">
          <Toggle checked={cfg.app.start_with_windows} onChange={(v) => update((c) => (c.app.start_with_windows = v))} label="Start with Windows" />
        </SettingsCard>
        <SettingsCard icon={Download04Icon} title="Keep running when closed" description="Closing the window leaves FlowKVM in the system tray, still sharing">
          <Toggle checked={cfg.app.minimize_to_tray} onChange={(v) => update((c) => (c.app.minimize_to_tray = v))} label="Keep running when closed" />
        </SettingsCard>
      </Stack>

      <SectionTitle>Keyboard and mouse</SectionTitle>
      <Stack>
        <SettingsCard icon={KeyboardIcon} title="Release shortcut" description="Brings the pointer back to this PC and releases every key, from anywhere">
          <CommitText value={cfg.input.emergency_hotkey} className="w-[200px] font-mono" onCommit={(v) => update((c) => (c.input.emergency_hotkey = v))} />
        </SettingsCard>
        <SettingsCard icon={Mouse01Icon} title="Pointer movement" description="Absolute is precise for desktop work; relative suits games that read raw mouse input">
          <Select
            value={cfg.input.mouse_mode}
            onChange={(v) => update((c) => (c.input.mouse_mode = v as "absolute" | "relative"))}
            options={[
              { value: "absolute", label: "Absolute (recommended)" },
              { value: "relative", label: "Relative" },
            ]}
          />
        </SettingsCard>
        <Expander icon={Mouse01Icon} title="Screen edge switching" description="When the pointer crosses to another PC">
          <SubRow title="Don't switch while a mouse button is held" description="Stops drags and window moves from crossing over by accident">
            <Toggle checked={cfg.input.lock_while_button_held} onChange={(v) => update((c) => (c.input.lock_while_button_held = v))} label="Lock while button held" />
          </SubRow>
          <SubRow title="Corner dead zone" description="Corners stay on this PC, so Start and window buttons are easy to hit">
            <NumberBox value={cfg.input.corner_dead_zone_px} min={0} max={500} suffix="px" onCommit={(v) => update((c) => (c.input.corner_dead_zone_px = v))} />
          </SubRow>
          <SubRow title="Switch cooldown" description="Minimum time between two switches">
            <NumberBox value={cfg.input.switch_cooldown_ms} min={0} max={5000} suffix="ms" onCommit={(v) => update((c) => (c.input.switch_cooldown_ms = v))} />
          </SubRow>
          <SubRow title="Edge tolerance" description="Gap between screens that still counts as touching">
            <NumberBox value={cfg.input.adjacency_tolerance_px} min={0} max={200} suffix="px" onCommit={(v) => update((c) => (c.input.adjacency_tolerance_px = v))} />
          </SubRow>
        </Expander>
      </Stack>

      <SectionTitle>Clipboard</SectionTitle>
      <Stack>
        <Expander
          icon={Copy01Icon}
          title="Shared clipboard"
          description="Copy text on one PC and paste it on the other. Sent over the encrypted connection."
          header={<Toggle checked={cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.enabled = v))} label="Shared clipboard" />}
        >
          <SubRow title="Largest text to share">
            <NumberBox value={Math.round(cfg.clipboard.max_bytes / 1024)} min={1} max={16384} suffix="KB" onCommit={(v) => update((c) => (c.clipboard.max_bytes = v * 1024))} />
          </SubRow>
        </Expander>
      </Stack>

      <SectionTitle>Network</SectionTitle>
      <Stack>
        <SettingsCard
          icon={Wifi01Icon}
          title="Wi-Fi low latency"
          description="While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery."
        >
          <Toggle checked={cfg.network.wifi_low_latency} onChange={(v) => update((c) => (c.network.wifi_low_latency = v))} label="Wi-Fi low latency" />
        </SettingsCard>
        <SettingsCard icon={RefreshIcon} title="Reconnect automatically" description="Reconnect paired PCs after sleep, network changes or restarts">
          <Toggle checked={cfg.network.auto_reconnect} onChange={(v) => update((c) => (c.network.auto_reconnect = v))} label="Reconnect automatically" />
        </SettingsCard>
        <Expander icon={Shield01Icon} title="Advanced network settings" description="Ports, discovery and timeouts. Changing these restarts networking.">
          <SubRow title="Network adapter" description="Where FlowKVM listens and announces this PC">
            <Select
              className="w-[300px]"
              value={cfg.network.bind_address}
              onChange={(v) => update((c) => (c.network.bind_address = v))}
              options={[{ value: "0.0.0.0", label: "All adapters" }, ...status.interfaces.map((i) => ({ value: i.ip, label: `${i.name} (${i.ip})` }))]}
            />
          </SubRow>
          <SubRow title="Find PCs automatically" description={`UDP port ${cfg.network.discovery_port}. Turn off only if you connect by address.`}>
            <Toggle checked={cfg.network.discovery} onChange={(v) => update((c) => (c.network.discovery = v))} label="Discovery" />
          </SubRow>
          <SubRow title="Connection port" description="TCP. Must match on both PCs.">
            <NumberBox value={cfg.network.port} min={1024} max={65535} onCommit={(v) => update((c) => (c.network.port = v))} />
          </SubRow>
          <SubRow title="Fixed address of the other PC" description="Optional. Connect to this address instead of discovering it.">
            <CommitText value={cfg.network.host_address} placeholder="Automatic" onCommit={(v) => update((c) => (c.network.host_address = v))} />
          </SubRow>
          <SubRow title="Heartbeat interval">
            <NumberBox value={cfg.network.heartbeat_ms} min={50} max={10000} suffix="ms" onCommit={(v) => update((c) => (c.network.heartbeat_ms = v))} />
          </SubRow>
          <SubRow title="Connection timeout" description="Silence before a connection counts as lost">
            <NumberBox value={cfg.network.session_timeout_ms} min={200} max={60000} suffix="ms" onCommit={(v) => update((c) => (c.network.session_timeout_ms = v))} />
          </SubRow>
          <SubRow title="Key release safety" description="Silence before a controlled PC releases every held key">
            <NumberBox value={cfg.network.watchdog_ms} min={100} max={60000} suffix="ms" onCommit={(v) => update((c) => (c.network.watchdog_ms = v))} />
          </SubRow>
        </Expander>
      </Stack>

      <SectionTitle>About</SectionTitle>
      <Stack>
        <Expander icon={InformationCircleIcon} title="FlowKVM" description={`Version ${status.app_version} · ${status.os}`}>
          <SubRow title="Security fingerprint" description="Other PCs show this for this PC under Devices">
            <span className="font-mono text-caption selectable">{status.fingerprint}</span>
          </SubRow>
          <SubRow title="Running as administrator" description="Needed to control windows of apps that run as administrator">
            {status.elevated ? "Yes" : "No"}
          </SubRow>
          <SubRow title="Log detail">
            <Select
              className="w-[160px]"
              value={cfg.app.log_level}
              onChange={(v) => update((c) => (c.app.log_level = v))}
              options={["error", "warn", "info", "debug", "trace"].map((l) => ({ value: l, label: l[0].toUpperCase() + l.slice(1) }))}
            />
          </SubRow>
          <SubRow title="Settings and logs" description={status.config_dir}>
            <Button onClick={() => api.openConfigDir()}>
              <Ico icon={FolderOpenIcon} size={16} /> Open folder
            </Button>
          </SubRow>
          <SubRow title="License" description="Open source under the MIT license · github.com/fabwaseem/flowkvm" />
        </Expander>
      </Stack>
    </div>
  );
}

/** Text setting applied on Enter or when focus leaves. */
function CommitText({ value, onCommit, placeholder, className }: { value: string; onCommit: (v: string) => void; placeholder?: string; className?: string }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    const v = text.trim();
    if (v !== value) onCommit(v);
  };
  return (
    <TextBox
      className={className ?? "w-[240px]"}
      value={text}
      placeholder={placeholder}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
        if (e.key === "Escape") setText(value);
      }}
    />
  );
}

/* ───────────────────────────── Updates ───────────────────────────── */

type Phase = "idle" | "checking" | "current" | "available" | "downloading" | "error";

function UpdatesSection({ autoCheck, onAutoCheck }: { autoCheck: boolean; onAutoCheck: (v: boolean) => void }) {
  const [phase, setPhase] = useState<Phase>("idle");
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number | null }>({ done: 0, total: null });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const un1 = listen<UpdateInfo>("update-available", (e) => {
      setUpdate(e.payload);
      setPhase((p) => (p === "downloading" ? p : "available"));
    });
    const un2 = listen<[number, number | null]>("update-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1] }));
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
      await api.installUpdate(); // restarts the app on success
    } catch (e) {
      setError(errorText(e));
      setPhase("error");
    }
  };
  const pct = progress.total ? progress.done / progress.total : undefined;

  return (
    <Stack>
      <SettingsCard
        icon={<span className="text-accent-text">{phase === "checking" || phase === "downloading" ? <ProgressRing size={20} value={phase === "downloading" ? pct : undefined} /> : <UpdateGlyph />}</span>}
        title={
          phase === "available" || phase === "downloading"
            ? `FlowKVM ${update?.version} is available`
            : phase === "current"
              ? "You're up to date"
              : phase === "checking"
                ? "Checking for updates…"
                : "Updates"
        }
        description={
          phase === "downloading"
            ? `Downloading${pct !== undefined ? ` · ${Math.round(pct * 100)}%` : "…"} FlowKVM restarts when it's done.`
            : "Signed releases from GitHub. Keys held on other PCs are released before restarting."
        }
      >
        {phase === "available" || phase === "downloading" ? (
          <Button variant="accent" onClick={install} disabled={phase === "downloading"}>
            Install and restart
          </Button>
        ) : (
          <Button onClick={check} disabled={phase === "checking"}>
            Check for updates
          </Button>
        )}
      </SettingsCard>
      {update?.notes && (phase === "available" || phase === "downloading") && (
        <div className="surface-card max-h-48 overflow-auto px-4 py-3 text-caption whitespace-pre-wrap text-fg-2 selectable">{update.notes}</div>
      )}
      {error && <InfoBar severity="error" title="Update failed">{error}</InfoBar>}
      <SettingsCard icon={RefreshIcon} title="Check automatically" description="Look for new versions in the background">
        <Toggle checked={autoCheck} onChange={onAutoCheck} label="Check for updates automatically" />
      </SettingsCard>
    </Stack>
  );
}

function UpdateGlyph() {
  return (
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M20 11a8 8 0 1 0-2.34 5.66" />
      <path d="M20 4v7h-7" />
    </svg>
  );
}
