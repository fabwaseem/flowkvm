import {
  ArrowDataTransferHorizontalIcon,
  Cancel01Icon,
  CodeIcon,
  CommandLineIcon,
  ComputerIcon,
  Copy01Icon,
  Cursor01Icon,
  Download04Icon,
  DragDropIcon,
  EyeIcon,
  FileZipIcon,
  FolderOpenIcon,
  GameController01Icon,
  Globe02Icon,
  InformationCircleIcon,
  Key01Icon,
  KeyboardIcon,
  LanguageSquareIcon,
  Link01Icon,
  LockIcon,
  Mouse01Icon,
  PinIcon,
  PlayIcon,
  RefreshIcon,
  Search01Icon,
  SentIcon,
  Shield01Icon,
  SmartPhone01Icon,
  Sun01Icon,
  VolumeHighIcon,
  Wifi01Icon,
} from "@hugeicons/core-free-icons";
import { useEffect, useState } from "react";
import {
  Button,
  Expander,
  Ico,
  InfoBar,
  NumberBox,
  ProgressRing,
  SearchContext,
  Section,
  Stack,
  Select,
  SettingsCard,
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
  const [query, setQuery] = useState("");
  const startTitle = os === "macos" ? "Open at login" : os === "linux" ? "Start at login" : "Start with Windows";
  if (!cfg)
    return (
      <div className="flex items-center gap-3 text-fg-2">
        <ProgressRing /> Loading settings…
      </div>
    );
  const others = status.sessions.map((s) => s.name);
  const bothNote = cfg.app.sync_shared_settings
    ? others.length
      ? ` Changing it here changes it on ${others.join(", ")} too.`
      : " Changing it here changes it on your other PCs too when they connect with FlowKVM 0.7.1 or later."
    : " Turn it on on each PC.";

  return (
    <SearchContext.Provider value={query}>
      <div className="sticky top-0 z-10 -mx-1 mb-2 bg-[var(--bg-mica,transparent)] px-1 pt-1 pb-2 backdrop-blur">
        <div className="relative">
          <span className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-fg-2">
            <Ico icon={Search01Icon} size={16} />
          </span>
          <TextBox
            className="w-full pl-9"
            placeholder={t("Find a setting")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
            aria-label={t("Find a setting")}
          />
          {query && (
            <button
              onClick={() => setQuery("")}
              aria-label={t("Clear the search")}
              className="absolute top-1/2 right-2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-[var(--radius-control)] text-fg-2 hover:bg-subtle-hover"
            >
              <Ico icon={Cancel01Icon} size={13} />
            </button>
          )}
        </div>
      </div>

      {status.managed.length > 0 && !query && (
        <InfoBar severity="info" title="Some settings are managed by your organization" className="mb-4">
          {status.managed.join(", ")}. Changes to them don't stick.
        </InfoBar>
      )}
      <UpdatesSection autoCheck={cfg.app.auto_check_updates} onAutoCheck={(v) => update((c) => (c.app.auto_check_updates = v))} />

      <Section title="This PC">
        <SettingsCard icon={ComputerIcon} title="Name" description="How this PC appears on your other PCs" keywords="computer rename">
          <CommitText value={cfg.machine_name} placeholder={status.machine_name} onCommit={(v) => update((c) => (c.machine_name = v))} />
        </SettingsCard>
        <SettingsCard icon={LanguageSquareIcon} title="Language" description="The app's language" keywords="english deutsch español translate">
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
        <SettingsCard icon={RefreshIcon} title={startTitle} description={`Start minimised in the ${os === "macos" ? "menu bar" : "system tray"} so your PCs reconnect after a restart`} keywords="startup autostart boot">
          <Toggle checked={cfg.app.start_with_windows} onChange={(v) => update((c) => (c.app.start_with_windows = v))} label={startTitle} />
        </SettingsCard>
        <SettingsCard icon={Download04Icon} title="Keep running when closed" description="Closing the window leaves FlowKVM in the system tray, still sharing" keywords="tray minimise background">
          <Toggle checked={cfg.app.minimize_to_tray} onChange={(v) => update((c) => (c.app.minimize_to_tray = v))} label="Keep running when closed" />
        </SettingsCard>
      </Section>

      <Section title="Moving between PCs">
        <Expander icon={Cursor01Icon} title="Screen edge switching" description="What it takes for the pointer to cross to another PC" keywords="edge push rest hold key corner dead zone cooldown tolerance drag button">
          <SubRow title="To cross to another PC" description="Fewer accidental switches. Each PC can have its own rule under Devices.">
            <EdgeRule value={cfg.input.edge} onChange={(e) => update((c) => (c.input.edge = e))} />
          </SubRow>
          <SubRow title="Don't switch while a mouse button is held" description="Stops drags and window moves from crossing over by accident. Dragged files can still be dropped on the other PC.">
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
        <SettingsCard
          icon={KeyboardIcon}
          title="Switch PCs with the keyboard"
          description={
            cfg.input.switch_modifiers
              ? `${cfg.input.switch_modifiers}+1, ${cfg.input.switch_modifiers}+2, … jump straight to a PC, numbered left to right as they are arranged`
              : "Off"
          }
          keywords="hotkey shortcut jump number"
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
          keywords="lock pin game full-screen fullscreen shortcut"
        >
          <SubRow title="Shortcut" description="Turns it on and off from anywhere. Leave empty for none.">
            <CommitText value={cfg.input.stay_hotkey} className="w-[200px] font-mono" placeholder="None" onCommit={(v) => update((c) => (c.input.stay_hotkey = v))} />
          </SubRow>
          {os !== "macos" && (
            <SubRow title="While a full-screen app is in front" description="Games, videos and presentations keep the pointer on this PC">
              <Toggle checked={cfg.input.stay_in_fullscreen} onChange={(v) => update((c) => (c.input.stay_in_fullscreen = v))} label="Stay during full-screen apps" />
            </SubRow>
          )}
        </Expander>
        <SettingsCard icon={EyeIcon} title="Highlight the pointer" description="A brief ring shows where the pointer is when it arrives on this PC from another one" keywords="find cursor ring">
          <Toggle checked={cfg.input.highlight_pointer} onChange={(v) => update((c) => (c.input.highlight_pointer = v))} label="Highlight the pointer" />
        </SettingsCard>
        <SettingsCard icon={KeyboardIcon} title="Release shortcut" description="Brings the pointer back to this PC and releases every key, from anywhere" keywords="emergency stuck keys hotkey">
          <CommitText value={cfg.input.emergency_hotkey} className="w-[200px] font-mono" onCommit={(v) => update((c) => (c.input.emergency_hotkey = v))} />
        </SettingsCard>
        <SettingsCard icon={Mouse01Icon} title="Pointer movement" description="Absolute is precise for desktop work; relative suits games that read raw mouse input" keywords="mouse mode absolute relative games">
          <Select
            value={cfg.input.mouse_mode}
            onChange={(v) => update((c) => (c.input.mouse_mode = v as "absolute" | "relative"))}
            options={[
              { value: "absolute", label: "Absolute (recommended)" },
              { value: "relative", label: "Relative" },
            ]}
          />
        </SettingsCard>
        <SettingsCard icon={KeyboardIcon} title="Ctrl and Cmd on a Mac" description="Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac" keywords="command macos modifier">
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
      </Section>

      <Section title="Working across PCs">
        <SettingsCard
          icon={Link01Icon}
          title="Keep these options the same on connected PCs"
          description="Options marked “Both PCs” only work when the PCs agree. With this on, changing one here changes it on the connected PCs (and the other way round), so you set it once."
          keywords="sync both pcs match"
        >
          <Toggle checked={cfg.app.sync_shared_settings} onChange={(v) => update((c) => (c.app.sync_shared_settings = v))} label="Keep shared options the same" />
        </SettingsCard>
        <SettingsCard
          icon={ArrowDataTransferHorizontalIcon}
          both
          title="Both keyboards and mice work both ways"
          description={`Each PC's own keyboard and mouse can move over to the other PC, without swapping which one shares.${bothNote}`}
          keywords="two-way reverse control client host"
        >
          <Toggle checked={cfg.input.two_way} onChange={(v) => update((c) => (c.input.two_way = v))} label="Both keyboards and mice work both ways" />
        </SettingsCard>
        {os !== "linux" && !cfg.input.two_way && (
          <SettingsCard
            icon={ArrowDataTransferHorizontalIcon}
            both
            title="Use whichever keyboard and mouse you touch"
            description={`When this PC is controlled by another one, using this PC's own keyboard or mouse makes it the one that shares (the PCs swap in about a second).${bothNote}`}
            keywords="follow touch swap automatic"
          >
            <Toggle checked={cfg.input.follow_touch} onChange={(v) => update((c) => (c.input.follow_touch = v))} label="Use whichever keyboard and mouse you touch" />
          </SettingsCard>
        )}
        <SettingsCard
          icon={Sun01Icon}
          both
          title="Keep awake together"
          description={`While you use any of your PCs, the connected ones keep their screens on and don't sleep. A screen that turned off comes back as soon as you move the mouse on any PC.${bothNote}`}
          keywords="sleep screen display power awake wake"
        >
          <Toggle checked={cfg.input.keep_awake_together} onChange={(v) => update((c) => (c.input.keep_awake_together = v))} label="Keep awake together" />
        </SettingsCard>
        <SettingsCard icon={LockIcon} both title="Lock together" description={`Locking one PC locks the connected PCs too.${bothNote}`} keywords="lock screen security">
          <Toggle checked={cfg.input.lock_together} onChange={(v) => update((c) => (c.input.lock_together = v))} label="Lock together" />
        </SettingsCard>
      </Section>

      <Section title="Clipboard and files">
        <Expander
          icon={Copy01Icon}
          title="Shared clipboard"
          description="Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection."
          header={<Toggle checked={cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.enabled = v))} label="Shared clipboard" />}
          defaultOpen
          keywords="copy paste pictures images files folders size limit text formatting"
        >
          <SubRow title="Pictures" description="Screenshots and copied images.">
            <Toggle checked={cfg.clipboard.images} disabled={!cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.images = v))} label="Share pictures" />
          </SubRow>
          <SubRow title="Files and folders" description="Copy in Explorer or Finder, paste on the other PC. They are fetched when you paste, at any size.">
            <Toggle checked={cfg.clipboard.files} disabled={!cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.files = v))} label="Share files" />
          </SubRow>
          <SubRow
            title="Keep text formatting"
            description={`Bold, links and tables copied from a browser or Word keep their look.${cfg.app.sync_shared_settings ? " Kept the same on connected PCs." : ""}`}
          >
            <Toggle checked={cfg.clipboard.rich_text} disabled={!cfg.clipboard.enabled} onChange={(v) => update((c) => (c.clipboard.rich_text = v))} label="Keep text formatting" />
          </SubRow>
          <SubRow title="Largest picture sent when copied" description="Only for pictures, and files copied for older FlowKVM versions. Files you paste, drag across or send are never limited.">
            <NumberBox value={cfg.clipboard.max_transfer_mb} min={1} max={65536} suffix="MB" onCommit={(v) => update((c) => (c.clipboard.max_transfer_mb = v))} />
          </SubRow>
          <SubRow title="Largest text">
            <NumberBox value={Math.round(cfg.clipboard.max_bytes / 1024)} min={1} max={1023} suffix="KB" onCommit={(v) => update((c) => (c.clipboard.max_bytes = v * 1024))} />
          </SubRow>
        </Expander>
        <SettingsCard
          icon={FolderOpenIcon}
          title="Received files"
          description={
            cfg.clipboard.save_to
              ? `Files sent or dragged here are saved in ${cfg.clipboard.save_to}`
              : "Files sent or dragged here are saved in Downloads. Copied files go where you paste them."
          }
          keywords="downloads folder save location"
        >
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
          {cfg.clipboard.save_to && <Button onClick={() => update((c) => (c.clipboard.save_to = ""))}>Use Downloads</Button>}
        </SettingsCard>
        <SettingsCard
          icon={DragDropIcon}
          title="Drag files to another PC"
          description="Drag files against the screen edge that leads to another PC: a drop zone appears there. Drop them on it to send them. Works when “Don't switch while a mouse button is held” is on."
          keywords="drag drop dropzone send"
        />
        {os === "windows" && (
          <SettingsCard icon={SentIcon} title="“Send to” in Explorer" description="Right-click files → Send to → FlowKVM (other PC) sends them straight to the connected PC" keywords="right-click context menu send">
            <Toggle checked={cfg.app.send_to_menu} onChange={(v) => update((c) => (c.app.send_to_menu = v))} label="Send to menu" />
          </SettingsCard>
        )}
      </Section>

      <Section title="Sound and game controllers">
        <SettingsCard
          icon={VolumeHighIcon}
          both
          title="Sound follows the pointer"
          description={`While the pointer is on another PC, what that PC plays comes out of this PC's speakers.${
            os === "macos"
              ? " To send this Mac's own sound to other PCs, install a free loopback device such as BlackHole and play through it; other PCs' sound plays here without it."
              : os === "linux"
                ? " Uses PulseAudio or PipeWire (the pulseaudio-utils tools)."
                : ""
          }${bothNote}`}
          keywords="audio speakers music volume"
        >
          <Toggle checked={cfg.input.audio_follows_pointer} onChange={(v) => update((c) => (c.input.audio_follows_pointer = v))} label="Sound follows the pointer" />
        </SettingsCard>
        <Controllers cfg={cfg} update={update} push={push} os={os} />
      </Section>

      <Section title="Phone, scripts and automation">
        <PhoneRemote cfg={cfg} update={update} push={push} />
        <Profiles cfg={cfg} update={update} push={push} refresh={refresh} />
        <RunCommands cfg={cfg} update={update} os={os} />
        <LocalApi cfg={cfg} update={update} push={push} />
      </Section>

      <Section title="Network">
        <SettingsCard
          icon={Wifi01Icon}
          title="Wi-Fi low latency"
          description="While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery."
          keywords="lag wireless power saving"
        >
          <Toggle checked={cfg.network.wifi_low_latency} onChange={(v) => update((c) => (c.network.wifi_low_latency = v))} label="Wi-Fi low latency" />
        </SettingsCard>
        <SettingsCard icon={RefreshIcon} title="Reconnect automatically" description="Reconnect paired PCs after sleep, network changes or restarts" keywords="auto reconnect">
          <Toggle checked={cfg.network.auto_reconnect} onChange={(v) => update((c) => (c.network.auto_reconnect = v))} label="Reconnect automatically" />
        </SettingsCard>
        <Expander
          icon={Globe02Icon}
          title="PCs on other networks"
          description={
            cfg.network.relay
              ? `Through the relay ${cfg.network.relay} when the other PC isn't on this network`
              : "Home and office, or anywhere: through a relay server, or a private network such as Tailscale"
          }
          keywords="internet remote vpn tailscale zerotier relay across networks token"
        >
          <SubRow
            title="Relay server"
            description="Both PCs connect out to it, so no router settings are needed. It only passes along their encrypted connection and can't read it. Set the same relay on both PCs; they must have been connected once on the same network (or by address) first."
          >
            <CommitText value={cfg.network.relay} placeholder="relay.example.com" onCommit={(v) => update((c) => (c.network.relay = v))} />
          </SubRow>
          <SubRow title="Relay token" description="Only if the relay asks for one">
            <CommitText value={cfg.network.relay_token} placeholder="None" onCommit={(v) => update((c) => (c.network.relay_token = v))} />
          </SubRow>
          <SubRow
            title="Or use a private network"
            description="With Tailscale or ZeroTier on both PCs, enter the other PC's name (for example desk.tailnet.ts.net) under Advanced network settings → Address of the other PC."
          />
          <SubRow
            title="Run your own relay"
            description="flowkvm-relay runs on any small server: flowkvm-relay --token SECRET (port 47900). See docs/RELAY.md."
          />
        </Expander>
        <Expander icon={Shield01Icon} title="Advanced network settings" description="Ports, discovery and timeouts. Changing these restarts networking." keywords="port adapter discovery address heartbeat timeout watchdog">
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
          <SubRow title="Address of the other PC" description="Optional. An address or a name (desk.tailnet.ts.net, optionally :port), used instead of finding it on the network.">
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
      </Section>

      <Section title="About">
        <Expander icon={InformationCircleIcon} title="FlowKVM" description={`Version ${status.app_version} · ${status.os}`} keywords="version fingerprint administrator logs diagnostics bug report">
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
      </Section>
      {query && (
        <p className="mt-6 text-center text-caption text-fg-2">
          {t("Not what you're looking for? Try another word, or clear the search.")}
        </p>
      )}
    </SearchContext.Provider>
  );
}

/** Copy text, with a short confirmation. */
function CopyButton({ text, push, label = "Copy" }: { text: string; push: Push; label?: string }) {
  return (
    <Button
      onClick={() =>
        navigator.clipboard
          .writeText(text)
          .then(() => push("success", t("Copied")))
          .catch(() => push("error", t("Couldn't copy")))
      }
    >
      <Ico icon={Copy01Icon} size={16} /> {label}
    </Button>
  );
}

/** Game controllers: share this PC's, and play other PCs' (with a one-click setup). */
function Controllers({ cfg, update, push, os }: { cfg: Config; update: (m: (c: Config) => void) => void; push: Push; os: string }) {
  const [info, setInfo] = useState<[boolean, number] | null>(null);
  const [busy, setBusy] = useState(false);
  const load = () => api.gamepadInfo().then(setInfo).catch(() => {});
  useEffect(() => {
    load();
    const id = window.setInterval(load, 5000);
    return () => window.clearInterval(id);
  }, []);
  const [ready, here] = info ?? [false, 0];
  const setup = () => {
    setBusy(true);
    api
      .setupGamepads()
      .then(() => (push("success", t("Controllers from other PCs work on this PC now.")), load()))
      .catch((e) => push("error", errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <Expander
      icon={GameController01Icon}
      title="Share game controllers"
      description="Controllers connected to this PC work on the PC that has the pointer: Xbox, PlayStation and most others."
      header={<Toggle checked={cfg.input.share_gamepads} onChange={(v) => update((c) => (c.input.share_gamepads = v))} label="Share game controllers" />}
      keywords="gamepad joystick xbox playstation vigem driver"
    >
      <SubRow title="Connected to this PC" description={here ? undefined : "Connect a controller by USB or Bluetooth."}>
        <span className="text-caption">{info ? (here ? `${here} ${here === 1 ? t("controller") : t("controllers")}` : t("None")) : "…"}</span>
      </SubRow>
      <SubRow
        title="Play controllers from other PCs here"
        description={
          os === "macos"
            ? "Not possible on a Mac: macOS can't add virtual controllers. This Mac's controllers still work on other PCs."
            : ready
              ? "Ready."
              : os === "windows"
                ? "Needs the free ViGEmBus controller driver. Set it up once: FlowKVM downloads it from its publisher and Windows asks for permission."
                : "Needs access to virtual controllers (uinput). Set it up once: you'll be asked for your password."
        }
      >
        {os !== "macos" &&
          (ready ? (
            <span className="text-caption text-success">{t("Ready")}</span>
          ) : (
            <Button variant="accent" disabled={busy} onClick={setup}>
              {busy ? <ProgressRing /> : null} {t("Set up")}
            </Button>
          ))}
      </SubRow>
    </Expander>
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
      description="Use a phone as a touchpad and keyboard for whichever PC has the pointer. Nothing to install on the phone."
      header={<Toggle checked={cfg.app.phone_remote} onChange={(v) => update((c) => (c.app.phone_remote = v))} label="Phone remote" />}
      keywords="mobile touchpad android iphone pin"
    >
      {cfg.app.phone_remote && info ? (
        <>
          <SubRow title="1. Connect the phone to the same Wi-Fi as this PC" />
          <SubRow title="2. Scan this with the phone's camera" description="Or type the address below in the phone's browser.">
            {info[0][0] && <PhoneQr url={info[0][0]} />}
          </SubRow>
          <SubRow title="Address" description={info[0].length > 1 ? "Try the next one if the first doesn't open." : undefined}>
            <div className="flex flex-col items-end gap-1">
              {info[0].length ? (
                info[0].map((u) => (
                  <span key={u} className="selectable font-mono text-caption">
                    {u}
                  </span>
                ))
              ) : (
                <span className="text-caption text-fg-2">{t("No network")}</span>
              )}
            </div>
          </SubRow>
          <SubRow title="3. Enter this PIN on the phone" description="Asked once. A new PIN signs every phone out.">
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
          <SubRow
            title="If the page doesn't open"
            description="Allow FlowKVM through the firewall on this PC when asked, and make sure the phone isn't on a guest Wi-Fi that keeps devices apart."
          />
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

/** QR code of the phone remote address (black on white, as cameras expect). */
function PhoneQr({ url }: { url: string }) {
  const [svg, setSvg] = useState("");
  useEffect(() => {
    api.qrSvg(url).then(setSvg).catch(() => setSvg(""));
  }, [url]);
  if (!svg) return null;
  return <div className="h-[132px] w-[132px] overflow-hidden rounded-[var(--radius-control)] bg-white p-1 [&_svg]:h-full [&_svg]:w-full" dangerouslySetInnerHTML={{ __html: svg }} />;
}

/** Example commands for each system. */
function exampleCommands(os: string): { label: string; command: string }[] {
  if (os === "windows")
    return [
      { label: "Show a notification", command: 'powershell -c "New-BurntToastNotification -Text \\"Pointer on %FLOWKVM_PC%\\""' },
      { label: "Write to a log file", command: "echo %DATE% %TIME% %FLOWKVM_EVENT% %FLOWKVM_PC% >> %USERPROFILE%\\flowkvm-events.txt" },
      { label: "Mute when the pointer leaves", command: "nircmd mutesysvolume 1" },
    ];
  if (os === "macos")
    return [
      { label: "Show a notification", command: 'osascript -e "display notification \\"Pointer on $FLOWKVM_PC\\" with title \\"FlowKVM\\""' },
      { label: "Write to a log file", command: 'echo "$(date) $FLOWKVM_EVENT $FLOWKVM_PC" >> ~/flowkvm-events.txt' },
    ];
  return [
    { label: "Show a notification", command: 'notify-send FlowKVM "Pointer on $FLOWKVM_PC"' },
    { label: "Write to a log file", command: 'echo "$(date) $FLOWKVM_EVENT $FLOWKVM_PC" >> ~/flowkvm-events.txt' },
  ];
}

/** Commands run on events, each with a Test button. */
function RunCommands({ cfg, update, os }: { cfg: Config; update: (m: (c: Config) => void) => void; os: string }) {
  const [results, setResults] = useState<Record<number, string>>({});
  const [testing, setTesting] = useState<number | null>(null);
  const test = (i: number) => {
    const h = cfg.hooks[i];
    setTesting(i);
    api
      .testHook(h.event, h.command)
      .then((r) => setResults((x) => ({ ...x, [i]: r })))
      .catch((e) => setResults((x) => ({ ...x, [i]: errorText(e) })))
      .finally(() => setTesting(null));
  };
  const v = os === "windows" ? "%FLOWKVM_PC%" : "$FLOWKVM_PC";
  return (
    <Expander
      icon={CommandLineIcon}
      title="Run commands"
      description="Run a command or script when the pointer moves to another PC, a PC connects or disconnects, or this PC locks or unlocks"
      keywords="hooks script automation events test"
    >
      <div className="space-y-3 px-[52px] py-4">
        {cfg.hooks.map((h, i) => (
          <div key={i} className="space-y-1">
            <div className="flex items-center gap-2">
              <Select className="w-[170px]" value={h.event} onChange={(v) => update((c) => (c.hooks[i].event = v))} options={HOOK_EVENTS} />
              <CommitText value={h.command} className="flex-1 font-mono" placeholder="Command" onCommit={(v) => update((c) => (c.hooks[i].command = v))} />
              <Button disabled={!h.command.trim() || testing !== null} onClick={() => test(i)} aria-label="Run this command now">
                {testing === i ? <ProgressRing /> : <Ico icon={PlayIcon} size={14} />} {t("Test")}
              </Button>
              <Button variant="subtle" onClick={() => update((c) => c.hooks.splice(i, 1))} aria-label="Remove this command">
                Remove
              </Button>
            </div>
            {results[i] && <p className="pl-[178px] text-caption text-fg-2 selectable">{results[i]}</p>}
          </div>
        ))}
        <div className="flex flex-wrap items-center gap-2">
          <Button onClick={() => update((c) => c.hooks.push({ event: "switch", command: "" }))}>Add a command</Button>
          {exampleCommands(os).map((e) => (
            <Button key={e.label} variant="subtle" onClick={() => update((c) => c.hooks.push({ event: "switch", command: e.command }))}>
              + {t(e.label)}
            </Button>
          ))}
        </div>
        <p className="text-caption text-fg-2">
          {t("Each command runs through the system shell without a window and gets these variables:")} <span className="font-mono">FLOWKVM_EVENT</span> (switch,
          connect, disconnect, lock, unlock), <span className="font-mono">FLOWKVM_PC</span> ({t("the PC involved, e.g.")} <span className="font-mono">{v}</span>),{" "}
          <span className="font-mono">FLOWKVM_REASON</span>. {t("“Test” runs it now with this PC's name, so you can check it works.")}
        </p>
      </div>
    </Expander>
  );
}

/** Local API for Stream Deck, AutoHotkey and scripts: address, token and ready-to-copy examples. */
function LocalApi({ cfg, update, push }: { cfg: Config; update: (m: (c: Config) => void) => void; push: Push }) {
  const [info, setInfo] = useState<[string, string] | null>(null);
  const [show, setShow] = useState(false);
  useEffect(() => {
    if (cfg.app.local_api) api.localApiInfo(false).then(setInfo).catch(() => {});
  }, [cfg.app.local_api, cfg.app.local_api_port]);
  const [url, token] = info ?? [`http://127.0.0.1:${cfg.app.local_api_port}`, ""];
  const curl = `curl -X POST -H "Authorization: Bearer ${token}" ${url}/switch/2`;
  const ps = `Invoke-RestMethod -Method Post -Headers @{Authorization="Bearer ${token}"} ${url}/stay/toggle`;
  const browser = `${url}/status?token=${token}`;
  return (
    <Expander
      icon={CodeIcon}
      title="Local API"
      description="Control FlowKVM from Stream Deck, AutoHotkey or your own scripts. Only programs on this PC can use it, with the token below."
      header={<Toggle checked={cfg.app.local_api} onChange={(v) => update((c) => (c.app.local_api = v))} label="Local API" />}
      keywords="api token stream deck autohotkey http curl script command line cli"
    >
      {cfg.app.local_api && info ? (
        <>
          <SubRow title="Address">
            <span className="selectable font-mono text-caption">{url}</span>
            <CopyButton text={url} push={push} />
          </SubRow>
          <SubRow title="Token" description="Send it as “Authorization: Bearer <token>”, or add ?token=<token> to the address.">
            <span className="selectable max-w-[220px] truncate font-mono text-caption">{show ? token : "•".repeat(16)}</span>
            <Button variant="subtle" onClick={() => setShow((s) => !s)} aria-label={show ? "Hide the token" : "Show the token"}>
              <Ico icon={Key01Icon} size={14} /> {show ? t("Hide") : t("Show")}
            </Button>
            <CopyButton text={token} push={push} />
            <Button
              variant="subtle"
              onClick={() =>
                api
                  .localApiInfo(true)
                  .then((x) => (setInfo(x), push("success", t("New token made. Update your scripts."))))
                  .catch((e) => push("error", errorText(e)))
              }
            >
              {t("New token")}
            </Button>
          </SubRow>
          <SubRow
            title="What it can do"
            description="GET /status (who has the pointer, PCs and their numbers) · POST /switch/2, /switch/Laptop or /switch/this · POST /stay/on, /stay/off or /stay/toggle · POST /wake/Laptop"
          />
          <SubRow title="Try it in a browser" description="Shows the status as text.">
            <CopyButton text={browser} push={push} label={t("Copy link")} />
          </SubRow>
          <SubRow title="From a script" description={<span className="font-mono">{"curl -X POST -H \"Authorization: Bearer …\" " + url + "/switch/2"}</span>}>
            <CopyButton text={curl} push={push} label="curl" />
            <CopyButton text={ps} push={push} label="PowerShell" />
          </SubRow>
          <SubRow title="Stream Deck" description="Use a “Website” or “Open” action with the browser link above, changed to the request you want (for example /switch/2?token=…). POST requests also accept GET from a browser." />
        </>
      ) : (
        <SubRow title="Off" description="Turn it on to see the address and token" />
      )}
      <SubRow title="Port">
        <NumberBox value={cfg.app.local_api_port} min={1024} max={65535} onCommit={(v) => update((c) => (c.app.local_api_port = v))} />
      </SubRow>
      <SubRow title="Command line" description="FlowKVM --switch 2 · --stay toggle · --wake Laptop · --send file.txt (no token needed)" />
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
