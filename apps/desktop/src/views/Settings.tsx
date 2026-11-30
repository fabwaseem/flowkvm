import {
  ArrowDataTransferHorizontalIcon,
  CommandLineIcon,
  ComputerIcon,
  GameController01Icon,
  VolumeHighIcon,
  SmartPhone01Icon,
  Copy01Icon,
  Download04Icon,
  FolderOpenIcon,
  InformationCircleIcon,
  KeyboardIcon,
  Mouse01Icon,
  RefreshIcon,
  Shield01Icon,
  SquareLock02Icon,
  Wifi01Icon,
  FileZipIcon,
  PinIcon,
} from "@hugeicons/core-free-icons";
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
import { ago, fmtBytes, ReleaseNotes, useUpdates } from "@/components/Updates";
import { api, errorText, type Config, type EdgeConfig, type StatusSnapshot } from "@/lib/api";
import { useConfig, type Push } from "@/lib/hooks";
import { LANGUAGES, setLanguage, t } from "@/lib/i18n";
import { useOs } from "@/lib/os";

export function Settings({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const { cfg, update } = useConfig(push, refresh);
  const os = useOs();
  const startTitle = os === "macos" ? "Open at login" : os === "linux" ? "Start at login" : "Start with Windows";
  if (!cfg)
    return (
      <div className="flex items-center gap-3 text-fg-2">
        <ProgressRing /> Loading settings…
      </div>
    );

  return (
    <div>
      {status.managed.length > 0 && (
        <InfoBar severity="info" title="Some settings are managed by your organization" className="mb-4">
          {status.managed.join(", ")}. Changes to them don't stick.
        </InfoBar>
      )}
      <UpdatesSection autoCheck={cfg.app.auto_check_updates} onAutoCheck={(v) => update((c) => (c.app.auto_check_updates = v))} />

      <SectionTitle>This PC</SectionTitle>
      <Stack>
        <SettingsCard icon={ComputerIcon} title="Name" description="How this PC appears on your other PCs">
          <CommitText value={cfg.machine_name} placeholder={status.machine_name} onCommit={(v) => update((c) => (c.machine_name = v))} />
        </SettingsCard>
        <SettingsCard icon={ComputerIcon} title="Language" description="The app's language">
          <Select
            className="w-[200px]"
            value={cfg.app.language}
            onChange={(v) => {
              update((c) => (c.app.language = v));
              setLanguage(v);
              window.setTimeout(() => window.location.reload(), 300);
            }}
            options={LANGUAGES.map((l) => ({ value: l.value, label: l.value ? l.label : t(l.label) }))}
          />
        </SettingsCard>
        <SettingsCard icon={RefreshIcon} title={startTitle} description={`Start minimised in the ${os === "macos" ? "menu bar" : "system tray"} so your PCs reconnect after a restart`}>
          <Toggle checked={cfg.app.start_with_windows} onChange={(v) => update((c) => (c.app.start_with_windows = v))} label={startTitle} />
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
        <SettingsCard icon={KeyboardIcon} title="Ctrl and Cmd on a Mac" description="Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac">
          <Select
            value={cfg.input.ctrl_cmd_swap}
            onChange={(v) => update((c) => (c.input.ctrl_cmd_swap = v as "auto" | "always" | "never"))}
            options={[
              { value: "auto", label: "Swap with Macs (recommended)" },
              { value: "always", label: "Always swap" },
              { value: "never", label: "Never swap" },
            ]}
          />
        </SettingsCard>
        <SettingsCard icon={Mouse01Icon} title="Highlight the pointer" description="A brief ring shows where the pointer is when it arrives on this PC from another one">
          <Toggle checked={cfg.input.highlight_pointer} onChange={(v) => update((c) => (c.input.highlight_pointer = v))} label="Highlight the pointer" />
        </SettingsCard>
        <SettingsCard
          icon={KeyboardIcon}
          title="Switch PCs with the keyboard"
          description={
            cfg.input.switch_modifiers
              ? `${cfg.input.switch_modifiers}+1, ${cfg.input.switch_modifiers}+2, … jump straight to a PC, numbered left to right as they are arranged`
              : "Off"
          }
        >
          <Select
            className="w-[160px]"
            value={cfg.input.switch_modifiers}
            onChange={(v) => update((c) => (c.input.switch_modifiers = v))}
            options={[
              { value: "Ctrl+Alt", label: "Ctrl+Alt+1…9" },
              { value: "Ctrl+Shift", label: "Ctrl+Shift+1…9" },
              { value: "Ctrl+Win", label: `${os === "macos" ? "Ctrl+Cmd" : "Ctrl+Win"}+1…9` },
              { value: "Alt+Shift", label: "Alt+Shift+1…9" },
              { value: "", label: "Off" },
            ]}
          />
        </SettingsCard>
        <Expander
          icon={PinIcon}
          title="Stay on this PC"
          description={
            status.auto_stay
              ? "On while the full-screen app is in front"
              : `Screen edges stop switching PCs (keyboard shortcuts still do)${cfg.input.stay_hotkey ? `. Shortcut: ${cfg.input.stay_hotkey}` : ""}`
          }
          header={<Toggle checked={status.stay} onChange={(v) => api.setStay(v).then(refresh)} label="Stay on this PC" />}
        >
          <SubRow title="Shortcut" description="Turns it on and off from anywhere. Leave empty for none.">
            <CommitText value={cfg.input.stay_hotkey} className="w-[200px] font-mono" placeholder="None" onCommit={(v) => update((c) => (c.input.stay_hotkey = v))} />
          </SubRow>
          {os === "windows" && (
            <SubRow title="While a full-screen app is in front" description="Games, videos and presentations keep the pointer on this PC">
              <Toggle
                checked={cfg.input.stay_in_fullscreen}
                onChange={(v) => update((c) => (c.input.stay_in_fullscreen = v))}
                label="Stay during full-screen apps"
              />
            </SubRow>
          )}
        </Expander>
        <SettingsCard
          icon={ArrowDataTransferHorizontalIcon}
          title="Both keyboards and mice work both ways"
          description="The PC being controlled can move its own pointer across to the PC that shares, and its keyboard and mouse then work there too. No swapping. Turn it on on both PCs."
        >
          <Toggle checked={cfg.input.two_way} onChange={(v) => update((c) => (c.input.two_way = v))} label="Both keyboards and mice work both ways" />
        </SettingsCard>
        {os !== "linux" && !cfg.input.two_way && (
          <SettingsCard
            icon={ArrowDataTransferHorizontalIcon}
            title="Use whichever keyboard and mouse you touch"
            description="When this PC is controlled by another one, using this PC's own keyboard or mouse makes it the one that shares (the PCs swap in about a second). Turn it on on both PCs."
          >
            <Toggle checked={cfg.input.follow_touch} onChange={(v) => update((c) => (c.input.follow_touch = v))} label="Use whichever keyboard and mouse you touch" />
          </SettingsCard>
        )}
        {os === "windows" && (
          <SettingsCard
            icon={GameController01Icon}
            title="Share game controllers"
            description="Xbox-compatible controllers on this PC work on the PC that has the pointer. That PC needs the free ViGEmBus driver on Windows; Linux works as is."
          >
            <Toggle checked={cfg.input.share_gamepads} onChange={(v) => update((c) => (c.input.share_gamepads = v))} label="Share game controllers" />
          </SettingsCard>
        )}
        {os === "windows" && (
          <SettingsCard
            icon={VolumeHighIcon}
            title="Sound follows the pointer"
            description="While this PC controls another one, what that PC plays comes out of this PC's speakers. Turn it on on both PCs (Windows)."
          >
            <Toggle checked={cfg.input.audio_follows_pointer} onChange={(v) => update((c) => (c.input.audio_follows_pointer = v))} label="Sound follows the pointer" />
          </SettingsCard>
        )}
        <SettingsCard icon={SquareLock02Icon} title="Keep awake together" description="While you use any of your PCs, the connected ones don't go to sleep or turn their screens off">
          <Toggle checked={cfg.input.keep_awake_together} onChange={(v) => update((c) => (c.input.keep_awake_together = v))} label="Keep awake together" />
        </SettingsCard>
        <SettingsCard icon={SquareLock02Icon} title="Lock together" description="Locking this PC locks the connected PCs too, and the other way round">
          <Toggle checked={cfg.input.lock_together} onChange={(v) => update((c) => (c.input.lock_together = v))} label="Lock together" />
        </SettingsCard>
        <Expander icon={Mouse01Icon} title="Screen edge switching" description="When the pointer crosses to another PC">
          <SubRow title="To cross to another PC" description="Fewer accidental switches. Each PC can have its own rule under Devices.">
            <EdgeRule value={cfg.input.edge} onChange={(e) => update((c) => (c.input.edge = e))} />
          </SubRow>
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
          description="Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection."
          header={<Toggle checked={cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.enabled = v))} label="Shared clipboard" />}
          defaultOpen
        >
          <SubRow title="Pictures" description="Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.">
            <Toggle
              checked={cfg.clipboard.images}
              disabled={!cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.images = v))}
              label="Share pictures"
            />
          </SubRow>
          <SubRow
            title="Files and folders"
            description="Copy in Explorer, paste on the other PC. Files arrive in the background; progress shows in the corner."
          >
            <Toggle
              checked={cfg.clipboard.files}
              disabled={!cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.files = v))}
              label="Share files"
            />
          </SubRow>
          <SubRow title="Largest picture or set of files" description="Bigger copies are skipped (on either PC).">
            <NumberBox
              value={cfg.clipboard.max_transfer_mb}
              min={1}
              max={65536}
              suffix="MB"
              onCommit={(v) => update((c) => (c.clipboard.max_transfer_mb = v))}
            />
          </SubRow>
          <SubRow title="Keep text formatting" description="Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.">
            <Toggle
              checked={cfg.clipboard.rich_text}
              disabled={!cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.rich_text = v))}
              label="Keep text formatting"
            />
          </SubRow>
          <SubRow title="Largest text">
            <NumberBox value={Math.round(cfg.clipboard.max_bytes / 1024)} min={1} max={1023} suffix="KB" onCommit={(v) => update((c) => (c.clipboard.max_bytes = v * 1024))} />
          </SubRow>
          <SubRow
            title="Received files"
            description={
              cfg.clipboard.save_to
                ? `Saved in ${cfg.clipboard.save_to}`
                : "Pasted where you paste them. Files sent with “Send to” go to Downloads."
            }
          >
            <div className="flex gap-2">
              <Button
                onClick={() =>
                  api
                    .pickFolder()
                    .then((f) => f && update((c) => (c.clipboard.save_to = f)))
                    .catch((e) => push("error", `Couldn't choose a folder: ${errorText(e)}`))
                }
              >
                Choose folder…
              </Button>
              {cfg.clipboard.save_to && <Button onClick={() => update((c) => (c.clipboard.save_to = ""))}>Reset</Button>}
              <Button onClick={() => api.openReceivedDir()} aria-label="Open the received files folder">
                <Ico icon={FolderOpenIcon} size={16} />
              </Button>
            </div>
          </SubRow>
          {os === "windows" && (
            <SubRow title="“Send to” in Explorer" description="Right-click files → Send to → FlowKVM (other PC) sends them straight to the connected PC">
              <Toggle checked={cfg.app.send_to_menu} onChange={(v) => update((c) => (c.app.send_to_menu = v))} label="Send to menu" />
            </SubRow>
          )}
        </Expander>
      </Stack>

      <SectionTitle>Arrangements and automation</SectionTitle>
      <Stack>
        <Profiles cfg={cfg} update={update} push={push} refresh={refresh} />
        <Expander icon={CommandLineIcon} title="Run commands" description="Run a command when the pointer moves to another PC, a PC connects or disconnects, or this PC is locked">
          <div className="space-y-2 px-[52px] py-4">
            {cfg.hooks.map((h, i) => (
              <div key={i} className="flex items-center gap-2">
                <Select
                  className="w-[170px]"
                  value={h.event}
                  onChange={(v) => update((c) => (c.hooks[i].event = v))}
                  options={HOOK_EVENTS}
                />
                <CommitText value={h.command} className="flex-1 font-mono" placeholder="Command" onCommit={(v) => update((c) => (c.hooks[i].command = v))} />
                <Button variant="subtle" onClick={() => update((c) => c.hooks.splice(i, 1))} aria-label="Remove this command">
                  Remove
                </Button>
              </div>
            ))}
            <Button onClick={() => update((c) => c.hooks.push({ event: "switch", command: "" }))}>Add a command</Button>
            <p className="text-caption text-fg-2">
              The command gets FLOWKVM_EVENT, FLOWKVM_PC (the PC involved) and FLOWKVM_REASON. It runs without a window.
            </p>
          </div>
        </Expander>
        <PhoneRemote cfg={cfg} update={update} push={push} />
        <Expander
          icon={CommandLineIcon}
          title="Local API"
          description={`For Stream Deck, AutoHotkey and scripts: http://127.0.0.1:${cfg.app.local_api_port} (this PC only). The token is in api-token in the settings folder.`}
          header={<Toggle checked={cfg.app.local_api} onChange={(v) => update((c) => (c.app.local_api = v))} label="Local API" />}
        >
          <SubRow title="Port">
            <NumberBox value={cfg.app.local_api_port} min={1024} max={65535} onCommit={(v) => update((c) => (c.app.local_api_port = v))} />
          </SubRow>
          <SubRow title="Requests" description="GET /status · POST /switch/2 · POST /switch/Laptop · POST /stay/toggle · POST /wake/Laptop">
            <Button onClick={() => api.openConfigDir()}>
              <Ico icon={FolderOpenIcon} size={16} /> Open settings folder
            </Button>
          </SubRow>
          <SubRow title="Command line" description="FlowKVM --switch 2 · --stay toggle · --wake Laptop · --send file.txt" />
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
          <SubRow title="Diagnostics for a bug report" description="Logs, settings (no keys) and connection statistics in one zip, saved in Downloads">
            <DiagnosticsButton push={push} />
          </SubRow>
          <SubRow title="Downloads and release notes" description="github.com/fabwaseem/flowkvm" />
        </Expander>
      </Stack>
    </div>
  );
}

/** Use a phone's browser as a touchpad and keyboard. */
function PhoneRemote({ cfg, update, push }: { cfg: Config; update: (m: (c: Config) => void) => void; push: Push }) {
  const [info, setInfo] = useState<[string[], string] | null>(null);
  useEffect(() => {
    if (cfg.app.phone_remote) api.phoneInfo(false).then(setInfo).catch(() => {});
  }, [cfg.app.phone_remote]);
  return (
    <Expander
      icon={SmartPhone01Icon}
      title="Phone remote"
      description="Use a phone as a touchpad and keyboard for whichever PC has the pointer. Open the address below in the phone's browser on the same network."
      header={<Toggle checked={cfg.app.phone_remote} onChange={(v) => update((c) => (c.app.phone_remote = v))} label="Phone remote" />}
    >
      {cfg.app.phone_remote && info ? (
        <>
          <SubRow title="Open on the phone">
            <span className="selectable font-mono text-caption">{info[0].join("  ·  ") || "No network"}</span>
          </SubRow>
          <SubRow title="PIN" description="The phone asks for it once">
            <div className="flex items-center gap-3">
              <span className="selectable font-mono text-body-strong tracking-widest">{info[1]}</span>
              <Button
                onClick={() =>
                  api
                    .phoneInfo(true)
                    .then(setInfo)
                    .catch((e) => push("error", errorText(e)))
                }
              >
                New PIN
              </Button>
            </div>
          </SubRow>
        </>
      ) : (
        <SubRow title="Off" description="Turn it on to see the address and PIN" />
      )}
      <SubRow title="Port">
        <NumberBox value={cfg.app.phone_port} min={1024} max={65535} onCommit={(v) => update((c) => (c.app.phone_port = v))} />
      </SubRow>
    </Expander>
  );
}

const HOOK_EVENTS = [
  { value: "switch", label: "Pointer moves" },
  { value: "connect", label: "A PC connects" },
  { value: "disconnect", label: "A PC disconnects" },
  { value: "lock", label: "This PC locks" },
  { value: "unlock", label: "This PC unlocks" },
];

/** Arrangements saved per network, used by themselves on that network. */
function Profiles({ cfg, update, push, refresh }: { cfg: Config; update: (m: (c: Config) => void) => void; push: Push; refresh: () => void }) {
  const [network, setNetwork] = useState<string>("");
  const [name, setName] = useState("");
  useEffect(() => {
    api.currentNetwork().then(setNetwork).catch(() => {});
  }, []);
  const act = (p: Promise<void>, done: string) =>
    p.then(() => (push("success", done), refresh())).catch((e) => push("error", errorText(e)));
  return (
    <Expander
      icon={PinIcon}
      title="Arrangements per network"
      description={`Home desk, office… Each network can have its own arrangement of PCs. This PC is on: ${network || "…"}`}
      header={<Toggle checked={cfg.profiles.auto} onChange={(v) => update((c) => (c.profiles.auto = v))} label="Switch arrangement by network" />}
    >
      {cfg.profiles.list.map((p) => (
        <SubRow key={p.name} title={p.name} description={p.network + (p.network === network ? " · this network" : "")}>
          <div className="flex gap-2">
            <Button onClick={() => act(api.applyProfile(p.name), `Using “${p.name}”`)}>Use now</Button>
            <Button variant="subtle" onClick={() => act(api.deleteProfile(p.name), `Removed “${p.name}”`)}>
              Remove
            </Button>
          </div>
        </SubRow>
      ))}
      <SubRow title="Save the current arrangement for this network">
        <div className="flex gap-2">
          <TextBox className="w-[160px]" placeholder="Name, e.g. Home" value={name} onChange={(e) => setName(e.target.value)} />
          <Button disabled={!name.trim()} onClick={() => act(api.saveProfile(name).then(() => setName("")), `Saved “${name.trim()}”`)}>
            Save
          </Button>
        </div>
      </SubRow>
    </Expander>
  );
}

/** A one-click zip of logs and settings for bug reports. */
export function DiagnosticsButton({ push }: { push: Push }) {
  const [busy, setBusy] = useState(false);
  return (
    <Button
      disabled={busy}
      onClick={() => {
        setBusy(true);
        api
          .diagnosticsBundle()
          .then((p) => push("success", `Diagnostics saved: ${p}`))
          .catch((e) => push("error", `Couldn't save diagnostics: ${errorText(e)}`))
          .finally(() => setBusy(false));
      }}
    >
      {busy ? <ProgressRing /> : <Ico icon={FileZipIcon} size={16} />} Save diagnostics
    </Button>
  );
}

/** What it takes to cross an edge: instantly, a push, a short rest, or a held key. */
export function EdgeRule({ value, onChange }: { value: EdgeConfig; onChange: (e: EdgeConfig) => void }) {
  const set = (p: Partial<EdgeConfig>) => onChange({ ...value, ...p });
  return (
    <div className="flex items-center gap-2">
      <Select
        className="w-[200px]"
        value={value.mode}
        onChange={(v) => set({ mode: v as EdgeConfig["mode"] })}
        options={[
          { value: "instant", label: "Just reach the edge" },
          { value: "push", label: "Push past the edge" },
          { value: "dwell", label: "Rest at the edge" },
          { value: "modifier", label: "Hold a key" },
        ]}
      />
      {value.mode === "push" && <NumberBox value={value.push_px} min={10} max={2000} suffix="px" onCommit={(v) => set({ push_px: v })} />}
      {value.mode === "dwell" && <NumberBox value={value.dwell_ms} min={50} max={3000} suffix="ms" onCommit={(v) => set({ dwell_ms: v })} />}
      {value.mode === "modifier" && (
        <Select
          className="w-[110px]"
          value={value.modifier}
          onChange={(v) => set({ modifier: v as EdgeConfig["modifier"] })}
          options={[
            { value: "ctrl", label: "Ctrl" },
            { value: "alt", label: "Alt" },
            { value: "shift", label: "Shift" },
            { value: "win", label: "Win / Cmd" },
          ]}
        />
      )}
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

function UpdatesSection({ autoCheck, onAutoCheck }: { autoCheck: boolean; onAutoCheck: (v: boolean) => void }) {
  const { state, check, restart } = useUpdates();
  const [, tick] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => tick((n) => n + 1), 30_000); // refresh "x min ago"
    return () => window.clearInterval(id);
  }, []);
  const phase = state?.phase ?? "idle";
  const pct = state?.total ? state.downloaded / state.total : undefined;
  const busy = phase === "checking" || phase === "downloading" || phase === "installing";

  const title =
    phase === "managed"
      ? `FlowKVM ${state?.version} is available`
      : phase === "ready"
      ? `FlowKVM ${state?.version} is ready to install`
      : phase === "downloading"
        ? `Downloading FlowKVM ${state?.version}`
        : phase === "checking"
          ? "Checking for updates…"
          : phase === "installing"
            ? "Installing…"
            : phase === "up_to_date"
              ? "You're up to date"
              : phase === "error"
                ? "Couldn't check for updates"
                : "Updates";
  const description =
    phase === "managed"
      ? `Installed with ${state?.managed_by}: update it there with "scoop update flowkvm".`
      : phase === "ready"
      ? "Downloaded and verified. Restart FlowKVM to finish; it takes a few seconds."
      : phase === "downloading"
        ? `${state?.total ? `${fmtBytes(state.downloaded)} of ${fmtBytes(state.total)}` : "Starting download…"} · Installs with one click when done`
        : phase === "error"
          ? (state?.error ?? "Unknown error")
          : `Version ${state?.current_version ?? ""} · Last checked ${ago(state?.last_checked ?? null)}`;

  return (
    <Stack>
      <SettingsCard
        icon={
          <span className={phase === "error" ? "text-danger" : "text-accent-text"}>
            {busy ? <ProgressRing size={20} value={phase === "downloading" ? pct : undefined} /> : <UpdateGlyph />}
          </span>
        }
        title={title}
        description={description}
      >
        {phase === "ready" ? (
          <Button variant="accent" onClick={restart}>
            Restart to update
          </Button>
        ) : (
          <Button onClick={check} disabled={busy}>
            {phase === "error" ? "Try again" : "Check for updates"}
          </Button>
        )}
      </SettingsCard>
      {phase === "downloading" && (
        <div className="h-1 overflow-hidden rounded-full bg-divider">
          <div className="h-full rounded-full bg-accent transition-[width] duration-200" style={{ width: `${Math.round((pct ?? 0) * 100)}%` }} />
        </div>
      )}
      {state?.notes && (phase === "ready" || phase === "downloading") && (
        <Expander icon={InformationCircleIcon} title={`What's new in ${state.version}`} description="Release notes" defaultOpen={phase === "ready"}>
          <div className="max-h-72 overflow-y-auto px-[52px] py-4">
            <ReleaseNotes text={state.notes} />
          </div>
        </Expander>
      )}
      <SettingsCard icon={RefreshIcon} title="Update automatically" description="Check every few hours and download new versions in the background. You choose when to restart.">
        <Toggle checked={autoCheck} onChange={onAutoCheck} label="Update automatically" />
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
