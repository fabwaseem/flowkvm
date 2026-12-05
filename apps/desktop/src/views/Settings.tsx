import {
  ArrowDataTransferHorizontalIcon,
  Cancel01Icon,
  ComputerIcon,
  Copy01Icon,
  Cursor01Icon,
  Download04Icon,
  DragDropIcon,
  EyeIcon,
  FileZipIcon,
  FolderOpenIcon,
  GameController01Icon,
  InformationCircleIcon,
  KeyboardIcon,
  LanguageSquareIcon,
  LockIcon,
  Mouse01Icon,
  PinIcon,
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
import {
  api,
  errorText,
  type Config,
  type EdgeConfig,
  type StatusSnapshot,
} from "@/lib/api";
import { useConfig, type Push } from "@/lib/hooks";
import { LANGUAGES, setLanguage, t } from "@/lib/i18n";
import { useOs } from "@/lib/os";

export function Settings({
  status,
  refresh,
  push,
}: {
  status: StatusSnapshot;
  refresh: () => void;
  push: Push;
}) {
  const { cfg, update } = useConfig(push, refresh);
  const os = useOs();
  const [query, setQuery] = useState("");
  const startTitle =
    os === "macos"
      ? "Open at login"
      : os === "linux"
        ? "Start at login"
        : "Start with Windows";
  if (!cfg)
    return (
      <div className="flex items-center gap-3 text-fg-2">
        <ProgressRing /> Loading settings…
      </div>
    );
  // Options that work across PCs are set on the PC that shares its keyboard and mouse; a PC it
  // controls shows them as set there.
  const controlled = status.role === "client";
  const sharer =
    status.sessions[0]?.name ?? "the PC that shares its keyboard and mouse";
  const bothNote = controlled
    ? ` Set on ${sharer}: this PC follows it.`
    : " Set it here only: the PCs this one controls follow it.";

  return (
    <SearchContext.Provider value={query}>
      <div className="mb-4">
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

      {controlled && status.sessions.length > 0 && !query && (
        <InfoBar
          severity="info"
          title={`Settings follow ${sharer}`}
          className="mb-4"
        >
          Pointer, clipboard and app options start from {sharer}'s settings when
          you connect and when they change there. You can still change them
          here.
        </InfoBar>
      )}

      {status.managed.length > 0 && !query && (
        <InfoBar
          severity="info"
          title="Some settings are managed by your organization"
          className="mb-4"
        >
          {status.managed.join(", ")}. Changes to them don't stick.
        </InfoBar>
      )}
      <UpdatesSection
        autoCheck={cfg.app.auto_check_updates}
        onAutoCheck={(v) => update((c) => (c.app.auto_check_updates = v))}
      />

      <Section title="This PC">
        <SettingsCard
          icon={ComputerIcon}
          title="Name"
          description="How this PC appears on your other PCs"
          keywords="computer rename"
        >
          <CommitText
            value={cfg.machine_name}
            placeholder={status.machine_name}
            onCommit={(v) => update((c) => (c.machine_name = v))}
          />
        </SettingsCard>
        <SettingsCard
          icon={LanguageSquareIcon}
          title="Language"
          description="The app's language"
          keywords="english deutsch español translate"
        >
          <Select
            className="w-[200px]"
            value={cfg.app.language}
            onChange={(v) => {
              update((c) => (c.app.language = v));
              setLanguage(v);
              window.setTimeout(() => window.location.reload(), 300);
            }}
            options={LANGUAGES.map((l) => ({
              value: l.value,
              label: l.value ? l.label : t(l.label),
            }))}
          />
        </SettingsCard>
        <SettingsCard
          icon={RefreshIcon}
          title={startTitle}
          description={`Start minimised in the ${os === "macos" ? "menu bar" : "system tray"} so your PCs reconnect after a restart`}
          keywords="startup autostart boot"
        >
          <Toggle
            checked={cfg.app.start_with_windows}
            onChange={(v) => update((c) => (c.app.start_with_windows = v))}
            label={startTitle}
          />
        </SettingsCard>
        <SettingsCard
          icon={Download04Icon}
          title="Keep running when closed"
          description="Closing the window leaves FlowKVM in the system tray, still sharing"
          keywords="tray minimise background"
        >
          <Toggle
            checked={cfg.app.minimize_to_tray}
            onChange={(v) => update((c) => (c.app.minimize_to_tray = v))}
            label="Keep running when closed"
          />
        </SettingsCard>
      </Section>

      <Section title="Moving between PCs">
        <Expander
          icon={Cursor01Icon}
          title="Screen edge switching"
          description="What it takes for the pointer to cross to another PC"
          keywords="edge push rest hold key corner dead zone cooldown tolerance drag button"
        >
          <SubRow
            title="To cross to another PC"
            description="Fewer accidental switches. Each PC can have its own rule under Devices."
          >
            <EdgeRule
              value={cfg.input.edge}
              onChange={(e) => update((c) => (c.input.edge = e))}
            />
          </SubRow>
          <SubRow
            title="Don't switch while a mouse button is held"
            description="Stops drags and window moves from crossing over by accident. Dragged files can still be dropped on the other PC."
          >
            <Toggle
              checked={cfg.input.lock_while_button_held}
              onChange={(v) =>
                update((c) => (c.input.lock_while_button_held = v))
              }
              label="Lock while button held"
            />
          </SubRow>
          <SubRow
            title="Corner dead zone"
            description="Corners stay on this PC, so Start and window buttons are easy to hit"
          >
            <NumberBox
              value={cfg.input.corner_dead_zone_px}
              min={0}
              max={500}
              suffix="px"
              onCommit={(v) => update((c) => (c.input.corner_dead_zone_px = v))}
            />
          </SubRow>
          <SubRow
            title="Switch cooldown"
            description="Minimum time between two switches"
          >
            <NumberBox
              value={cfg.input.switch_cooldown_ms}
              min={0}
              max={5000}
              suffix="ms"
              onCommit={(v) => update((c) => (c.input.switch_cooldown_ms = v))}
            />
          </SubRow>
          <SubRow
            title="Edge tolerance"
            description="Gap between screens that still counts as touching"
          >
            <NumberBox
              value={cfg.input.adjacency_tolerance_px}
              min={0}
              max={200}
              suffix="px"
              onCommit={(v) =>
                update((c) => (c.input.adjacency_tolerance_px = v))
              }
            />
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
              {
                value: "Ctrl+Win",
                label: `${os === "macos" ? "Ctrl+Cmd" : "Ctrl+Win"}+1…9`,
              },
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
          header={
            <Toggle
              checked={status.stay}
              onChange={(v) => api.setStay(v).then(refresh)}
              label="Stay on this PC"
            />
          }
          keywords="lock pin game full-screen fullscreen shortcut"
        >
          <SubRow
            title="Shortcut"
            description="Turns it on and off from anywhere. Leave empty for none."
          >
            <CommitText
              value={cfg.input.stay_hotkey}
              className="w-[200px] font-mono"
              placeholder="None"
              onCommit={(v) => update((c) => (c.input.stay_hotkey = v))}
            />
          </SubRow>
          <SubRow
            title="While a full-screen app is in front"
            description={
              os === "linux"
                ? "Games, videos and presentations keep the pointer on this PC (X11)"
                : "Games, videos and presentations keep the pointer on this PC"
            }
          >
            <Toggle
              checked={cfg.input.stay_in_fullscreen}
              onChange={(v) => update((c) => (c.input.stay_in_fullscreen = v))}
              label="Stay during full-screen apps"
            />
          </SubRow>
          <SubRow
            title="While one of these apps is in front"
            description={
              os === "linux"
                ? "App names, separated by commas (X11 only)"
                : "App names, separated by commas, for example photoshop, blender"
            }
          >
            <CommitText
              value={cfg.input.stay_apps.join(", ")}
              className="w-[260px]"
              placeholder="None"
              onCommit={(v) =>
                update(
                  (c) =>
                    (c.input.stay_apps = v
                      .split(",")
                      .map((s) => s.trim())
                      .filter(Boolean)),
                )
              }
            />
          </SubRow>
        </Expander>
        <SettingsCard
          icon={EyeIcon}
          title="Highlight the pointer"
          description="A brief ring shows where the pointer is when it arrives on this PC from another one"
          keywords="find cursor ring"
        >
          <Toggle
            checked={cfg.input.highlight_pointer}
            onChange={(v) => update((c) => (c.input.highlight_pointer = v))}
            label="Highlight the pointer"
          />
        </SettingsCard>
        <SettingsCard
          icon={EyeIcon}
          title="Show where the pointer will go"
          description="Near a screen edge that leads to another PC, a small label shows that PC's name"
          keywords="edge label name preview arrive cross"
        >
          <Toggle
            checked={cfg.input.edge_hint}
            onChange={(v) => update((c) => (c.input.edge_hint = v))}
            label="Show where the pointer will go"
          />
        </SettingsCard>
        <SettingsCard
          icon={EyeIcon}
          title="Find my pointer"
          description="Shake the mouse hard: the screens dim and a ring follows the pointer, on whichever PC has it"
          keywords="find locate cursor shake spotlight sonar"
        >
          <Toggle
            checked={cfg.input.find_pointer}
            onChange={(v) => update((c) => (c.input.find_pointer = v))}
            label="Find my pointer"
          />
        </SettingsCard>
        <SettingsCard
          icon={EyeIcon}
          title="Dim the other screens"
          description="This PC's screens dim a little while the pointer is on another PC, so you always see where you are"
          keywords="dim darken inactive screen focus"
        >
          <Toggle
            checked={cfg.input.dim_other_screens}
            onChange={(v) => update((c) => (c.input.dim_other_screens = v))}
            label="Dim the other screens"
          />
        </SettingsCard>
        <Expander
          icon={Cursor01Icon}
          title="Hot corners"
          description="Push the pointer into a corner of a screen to go to the next PC, stay on this PC or lock"
          keywords="corner screen edge action lock next"
        >
          {(
            [
              ["top_left", "Top left"],
              ["top_right", "Top right"],
              ["bottom_left", "Bottom left"],
              ["bottom_right", "Bottom right"],
            ] as const
          ).map(([key, title]) => (
            <SubRow
              key={key}
              title={title}
              description="Works on whichever PC has the pointer"
            >
              <Select
                value={cfg.input.hot_corners[key]}
                onChange={(v) => update((c) => (c.input.hot_corners[key] = v))}
                options={[
                  { value: "", label: "Nothing" },
                  { value: "next_pc", label: "Next PC" },
                  { value: "stay", label: "Stay on this PC on / off" },
                  {
                    value: "lock",
                    label: "Lock (with Lock together, all PCs)",
                  },
                ]}
              />
            </SubRow>
          ))}
        </Expander>
        <Expander
          icon={KeyboardIcon}
          title="Type on all PCs"
          description="Everything you type here is typed on every connected PC too: for setting up several PCs at once"
          keywords="broadcast type all pcs same time keyboard multiple"
          header={
            <Toggle
              checked={status.broadcast}
              onChange={(v) =>
                api
                  .setBroadcast(v)
                  .then(refresh)
                  .catch((e) => push("error", errorText(e)))
              }
              label="Type on all PCs"
            />
          }
        >
          <SubRow
            title="Shortcut"
            description="Turns it on and off from anywhere. Leave empty for none."
          >
            <CommitText
              value={cfg.input.broadcast_hotkey}
              className="w-[200px] font-mono"
              placeholder="None"
              onCommit={(v) => update((c) => (c.input.broadcast_hotkey = v))}
            />
          </SubRow>
        </Expander>
        <SettingsCard
          icon={KeyboardIcon}
          title="Release shortcut"
          description="Brings the pointer back to this PC and releases every key, from anywhere"
          keywords="emergency stuck keys hotkey"
        >
          <CommitText
            value={cfg.input.emergency_hotkey}
            className="w-[200px] font-mono"
            onCommit={(v) => update((c) => (c.input.emergency_hotkey = v))}
          />
        </SettingsCard>
        <SettingsCard
          icon={Mouse01Icon}
          title="Pointer movement"
          description="Absolute is precise for desktop work; relative suits games that read raw mouse input"
          keywords="mouse mode absolute relative games"
        >
          <Select
            value={cfg.input.mouse_mode}
            onChange={(v) =>
              update((c) => (c.input.mouse_mode = v as "absolute" | "relative"))
            }
            options={[
              { value: "absolute", label: "Absolute (recommended)" },
              { value: "relative", label: "Relative" },
            ]}
          />
        </SettingsCard>
        <SettingsCard
          icon={KeyboardIcon}
          title="Ctrl and Cmd on a Mac"
          description="Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac"
          keywords="command macos modifier"
        >
          <Select
            value={cfg.input.ctrl_cmd_swap}
            onChange={(v) =>
              update(
                (c) =>
                  (c.input.ctrl_cmd_swap = v as "auto" | "always" | "never"),
              )
            }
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
          icon={ArrowDataTransferHorizontalIcon}
          both
          title="Both keyboards and mice work both ways"
          description={`Each PC's own keyboard and mouse can move over to the other PC, without swapping which one shares.${bothNote}`}
          keywords="two-way reverse control client host"
        >
          <Toggle
            disabled={controlled}
            checked={cfg.input.two_way}
            onChange={(v) => update((c) => (c.input.two_way = v))}
            label="Both keyboards and mice work both ways"
          />
        </SettingsCard>
        <SettingsCard
          icon={Sun01Icon}
          both
          title="Keep awake together"
          description={`While you use any of your PCs, the connected ones keep their screens on and don't sleep. A screen that turned off comes back as soon as you move the mouse on any PC.${bothNote}`}
          keywords="sleep screen display power awake wake"
        >
          <Toggle
            disabled={controlled}
            checked={cfg.input.keep_awake_together}
            onChange={(v) => update((c) => (c.input.keep_awake_together = v))}
            label="Keep awake together"
          />
        </SettingsCard>
        {os === "windows" && <SecureDesktopCard push={push} />}
        <SettingsCard
          icon={LockIcon}
          title="Sleep and shut down with the other PCs"
          description="Other PCs may put this one to sleep, restart or shut it down (All PCs in the tray and on Devices)"
          keywords="power sleep restart shutdown shut down all"
        >
          <Toggle
            checked={cfg.input.accept_power_actions}
            onChange={(v) => update((c) => (c.input.accept_power_actions = v))}
            label="Sleep and shut down with the other PCs"
          />
        </SettingsCard>
        <SettingsCard
          icon={LockIcon}
          both
          title="Lock together"
          description={`Locking one PC locks the connected PCs too.${bothNote}`}
          keywords="lock screen security"
        >
          <Toggle
            disabled={controlled}
            checked={cfg.input.lock_together}
            onChange={(v) => update((c) => (c.input.lock_together = v))}
            label="Lock together"
          />
        </SettingsCard>
      </Section>

      <Section title="Clipboard and files">
        <Expander
          icon={Copy01Icon}
          title="Shared clipboard"
          description="Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection."
          header={
            <Toggle
              checked={cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.enabled = v))}
              label="Shared clipboard"
            />
          }
          defaultOpen
          keywords="copy paste pictures images files folders size limit text formatting"
        >
          <SubRow title="Pictures" description="Screenshots and copied images.">
            <Toggle
              checked={cfg.clipboard.images}
              disabled={!cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.images = v))}
              label="Share pictures"
            />
          </SubRow>
          <SubRow
            title="Files and folders"
            description="Copy in Explorer or Finder, paste on the other PC. They are fetched when you paste, at any size."
          >
            <Toggle
              checked={cfg.clipboard.files}
              disabled={!cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.files = v))}
              label="Share files"
            />
          </SubRow>
          <SubRow
            title="Keep text formatting"
            description={`Bold, links and tables copied from a browser or Word keep their look.${controlled ? ` Set on ${sharer}.` : ""}`}
          >
            <Toggle
              checked={cfg.clipboard.rich_text}
              disabled={controlled || !cfg.clipboard.enabled}
              onChange={(v) => update((c) => (c.clipboard.rich_text = v))}
              label="Keep text formatting"
            />
          </SubRow>
          <SubRow
            title="Largest picture sent when copied"
            description="Only for pictures, and files copied for older FlowKVM versions. Files you paste, drag across or send are never limited."
          >
            <NumberBox
              value={cfg.clipboard.max_transfer_mb}
              min={1}
              max={65536}
              suffix="MB"
              onCommit={(v) => update((c) => (c.clipboard.max_transfer_mb = v))}
            />
          </SubRow>
          <SubRow title="Largest text">
            <NumberBox
              value={Math.round(cfg.clipboard.max_bytes / 1024)}
              min={1}
              max={1023}
              suffix="KB"
              onCommit={(v) =>
                update((c) => (c.clipboard.max_bytes = v * 1024))
              }
            />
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
                .catch((e) =>
                  push("error", `Couldn't choose a folder: ${errorText(e)}`),
                )
            }
          >
            Choose folder…
          </Button>
          {cfg.clipboard.save_to && (
            <Button onClick={() => update((c) => (c.clipboard.save_to = ""))}>
              Use Downloads
            </Button>
          )}
        </SettingsCard>
        <SettingsCard
          icon={DragDropIcon}
          title="Drag files to another PC"
          description="Drag files against the screen edge that leads to another PC: a drop zone appears there. Drop them on it to send them. Works when “Don't switch while a mouse button is held” is on."
          keywords="drag drop dropzone send"
        />
        {os === "windows" && (
          <SettingsCard
            icon={SentIcon}
            title="“Send to” in Explorer"
            description="Right-click files → Send to → FlowKVM (other PC) sends them straight to the connected PC"
            keywords="right-click context menu send"
          >
            <Toggle
              checked={cfg.app.send_to_menu}
              onChange={(v) => update((c) => (c.app.send_to_menu = v))}
              label="Send to menu"
            />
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
              ? " On macOS 14.2 and later this Mac's sound is sent as it is (macOS asks once to allow recording system audio). On older macOS, install a loopback device such as BlackHole and play through it."
              : os === "linux"
                ? " Uses PulseAudio or PipeWire (the pulseaudio-utils tools)."
                : ""
          }${bothNote}`}
          keywords="audio speakers music volume"
        >
          <Toggle
            disabled={controlled}
            checked={cfg.input.audio_follows_pointer}
            onChange={(v) => update((c) => (c.input.audio_follows_pointer = v))}
            label="Sound follows the pointer"
          />
        </SettingsCard>
        <Controllers cfg={cfg} update={update} push={push} os={os} />
      </Section>

      <Section title="Phone, scripts and automation">
        <PhoneRemote cfg={cfg} update={update} push={push} />
        <Profiles cfg={cfg} update={update} push={push} refresh={refresh} />
      </Section>

      <Section title="Network">
        <SettingsCard
          icon={Wifi01Icon}
          title="Wi-Fi low latency"
          description="While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery."
          keywords="lag wireless power saving"
        >
          <Toggle
            checked={cfg.network.wifi_low_latency}
            onChange={(v) => update((c) => (c.network.wifi_low_latency = v))}
            label="Wi-Fi low latency"
          />
        </SettingsCard>
        <SettingsCard
          icon={RefreshIcon}
          title="Reconnect automatically"
          description="Reconnect paired PCs after sleep, network changes or restarts"
          keywords="auto reconnect"
        >
          <Toggle
            checked={cfg.network.auto_reconnect}
            onChange={(v) => update((c) => (c.network.auto_reconnect = v))}
            label="Reconnect automatically"
          />
        </SettingsCard>
        <Expander
          icon={Shield01Icon}
          title="Advanced network settings"
          description="Ports, discovery and timeouts. Changing these restarts networking."
          keywords="port adapter discovery address heartbeat timeout watchdog"
        >
          <SubRow
            title="Network adapter"
            description="Where FlowKVM listens and announces this PC"
          >
            <Select
              className="w-[300px]"
              value={cfg.network.bind_address}
              onChange={(v) => update((c) => (c.network.bind_address = v))}
              options={[
                { value: "0.0.0.0", label: "All adapters" },
                ...status.interfaces.map((i) => ({
                  value: i.ip,
                  label: `${i.name} (${i.ip})`,
                })),
              ]}
            />
          </SubRow>
          <SubRow
            title="Find PCs automatically"
            description={`UDP port ${cfg.network.discovery_port}. Turn off only if you connect by address.`}
          >
            <Toggle
              checked={cfg.network.discovery}
              onChange={(v) => update((c) => (c.network.discovery = v))}
              label="Discovery"
            />
          </SubRow>
          <SubRow
            title="Connection port"
            description="TCP. Must match on both PCs."
          >
            <NumberBox
              value={cfg.network.port}
              min={1024}
              max={65535}
              onCommit={(v) => update((c) => (c.network.port = v))}
            />
          </SubRow>
          <SubRow
            title="Address of the other PC"
            description="Optional. An address or a name (desk.tailnet.ts.net, optionally :port), used instead of finding it on the network."
          >
            <CommitText
              value={cfg.network.host_address}
              placeholder="Automatic"
              onCommit={(v) => update((c) => (c.network.host_address = v))}
            />
          </SubRow>
          <SubRow title="Heartbeat interval">
            <NumberBox
              value={cfg.network.heartbeat_ms}
              min={50}
              max={10000}
              suffix="ms"
              onCommit={(v) => update((c) => (c.network.heartbeat_ms = v))}
            />
          </SubRow>
          <SubRow
            title="Connection timeout"
            description="Silence before a connection counts as lost"
          >
            <NumberBox
              value={cfg.network.session_timeout_ms}
              min={200}
              max={60000}
              suffix="ms"
              onCommit={(v) =>
                update((c) => (c.network.session_timeout_ms = v))
              }
            />
          </SubRow>
          <SubRow
            title="Key release safety"
            description="Silence before a controlled PC releases every held key"
          >
            <NumberBox
              value={cfg.network.watchdog_ms}
              min={100}
              max={60000}
              suffix="ms"
              onCommit={(v) => update((c) => (c.network.watchdog_ms = v))}
            />
          </SubRow>
        </Expander>
      </Section>

      <Section title="About">
        <Expander
          icon={InformationCircleIcon}
          title="FlowKVM"
          description={`Version ${status.app_version} · ${status.os}`}
          keywords="version fingerprint administrator logs diagnostics bug report"
        >
          <SubRow
            title="Security fingerprint"
            description="Other PCs show this for this PC under Devices"
          >
            <span className="font-mono text-caption selectable">
              {status.fingerprint}
            </span>
          </SubRow>
          <SubRow
            title="Running as administrator"
            description="Needed to control windows of apps that run as administrator"
          >
            {status.elevated ? "Yes" : "No"}
          </SubRow>
          <SubRow title="Log detail">
            <Select
              className="w-[160px]"
              value={cfg.app.log_level}
              onChange={(v) => update((c) => (c.app.log_level = v))}
              options={["error", "warn", "info", "debug", "trace"].map((l) => ({
                value: l,
                label: l[0].toUpperCase() + l.slice(1),
              }))}
            />
          </SubRow>
          <SubRow title="Settings and logs" description={status.config_dir}>
            <Button onClick={() => api.openConfigDir()}>
              <Ico icon={FolderOpenIcon} size={16} /> Open folder
            </Button>
          </SubRow>
          <SubRow
            title="Diagnostics for a bug report"
            description="Logs, settings (no keys) and connection statistics in one zip, saved in Downloads"
          >
            <DiagnosticsButton push={push} />
          </SubRow>
          <SubRow
            title="Downloads and release notes"
            description="github.com/fabwaseem/flowkvm"
          />
        </Expander>
      </Section>
      {query && (
        <p className="mt-6 text-center text-caption text-fg-2">
          {t(
            "Not what you're looking for? Try another word, or clear the search.",
          )}
        </p>
      )}
    </SearchContext.Provider>
  );
}

/** Game controllers: share this PC's, and play other PCs' (with a one-click setup). */
function Controllers({
  cfg,
  update,
  push,
  os,
}: {
  cfg: Config;
  update: (m: (c: Config) => void) => void;
  push: Push;
  os: string;
}) {
  const [info, setInfo] = useState<[boolean, number] | null>(null);
  const [busy, setBusy] = useState(false);
  const load = () =>
    api
      .gamepadInfo()
      .then(setInfo)
      .catch(() => {});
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
      .then(
        () => (
          push("success", t("Controllers from other PCs work on this PC now.")),
          load()
        ),
      )
      .catch((e) => push("error", errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <Expander
      icon={GameController01Icon}
      title="Share game controllers"
      description="Controllers connected to this PC work on the PC that has the pointer: Xbox, PlayStation and most others. Games on this PC can still see the controller too, so pause them while you play on the other PC."
      header={
        <Toggle
          checked={cfg.input.share_gamepads}
          onChange={(v) => update((c) => (c.input.share_gamepads = v))}
          label="Share game controllers"
        />
      }
      keywords="gamepad joystick xbox playstation vigem driver"
    >
      <SubRow
        title="Connected to this PC"
        description={
          here ? undefined : "Connect a controller by USB or Bluetooth."
        }
      >
        <span className="text-caption">
          {info
            ? here
              ? `${here} ${here === 1 ? t("controller") : t("controllers")}`
              : t("None")
            : "…"}
        </span>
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
function PhoneRemote({
  cfg,
  update,
  push,
}: {
  cfg: Config;
  update: (m: (c: Config) => void) => void;
  push: Push;
}) {
  const [info, setInfo] = useState<
    [string[], { id: string; name: string }[]] | null
  >(null);
  const load = () =>
    api
      .phoneInfo()
      .then(setInfo)
      .catch(() => {});
  useEffect(() => {
    if (!cfg.app.phone_remote) return;
    load();
    // New phones appear here once accepted.
    const id = window.setInterval(load, 3000);
    return () => window.clearInterval(id);
  }, [cfg.app.phone_remote]);
  return (
    <Expander
      icon={SmartPhone01Icon}
      title="Phone remote"
      description="Use a phone as a touchpad and keyboard for whichever PC has the pointer, in its browser or the FlowKVM Remote app."
      header={
        <Toggle
          checked={cfg.app.phone_remote}
          onChange={(v) => update((c) => (c.app.phone_remote = v))}
          label="Phone remote"
        />
      }
      keywords="mobile touchpad android iphone app accept"
    >
      {cfg.app.phone_remote && info ? (
        <>
          <SubRow title="1. Connect the phone to the same Wi-Fi as this PC" />
          <SubRow
            title="2. Scan this with the phone's camera"
            description="Or open the address below in the phone's browser, or add it in the FlowKVM Remote app."
          >
            {info[0][0] && <PhoneQr url={info[0][0]} />}
          </SubRow>
          <SubRow
            title="Address"
            description={
              info[0].length > 1
                ? "Try the next one if the first doesn't open."
                : undefined
            }
          >
            <div className="flex flex-col items-end gap-1">
              {info[0].length ? (
                info[0].map((u) => (
                  <span key={u} className="selectable font-mono text-caption">
                    {u}
                  </span>
                ))
              ) : (
                <span className="text-caption text-fg-2">
                  {t("No network")}
                </span>
              )}
            </div>
          </SubRow>
          <SubRow
            title="3. Accept the phone here"
            description="The phone asks to connect; this PC shows Accept / Decline. Accepted phones connect by themselves next time."
          />
          {info[1].map((p) => (
            <SubRow
              key={p.id}
              title={p.name}
              description="Allowed to control this PC"
            >
              <Button
                variant="subtle"
                onClick={() =>
                  api
                    .phoneForget(p.id)
                    .then(load)
                    .catch((e) => push("error", errorText(e)))
                }
              >
                Remove
              </Button>
            </SubRow>
          ))}
          <SubRow
            title="If the phone can't connect"
            description="Make sure it isn't on a guest Wi-Fi that keeps devices apart. Updating FlowKVM opens the phone port in Windows Firewall; on an older install, allow FlowKVM when Windows asks."
          />
        </>
      ) : (
        <SubRow title="Off" description="Turn it on to see the address" />
      )}
      <SubRow title="Port">
        <NumberBox
          value={cfg.app.phone_port}
          min={1024}
          max={65535}
          onCommit={(v) => update((c) => (c.app.phone_port = v))}
        />
      </SubRow>
    </Expander>
  );
}

/** QR code of the phone remote address (black on white, as cameras expect). */
function PhoneQr({ url }: { url: string }) {
  const [svg, setSvg] = useState("");
  useEffect(() => {
    api
      .qrSvg(url)
      .then(setSvg)
      .catch(() => setSvg(""));
  }, [url]);
  if (!svg) return null;
  return (
    <div
      className="h-[132px] w-[132px] overflow-hidden rounded-[var(--radius-control)] bg-white p-1 [&_svg]:h-full [&_svg]:w-full"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

/** Arrangements saved per network, used by themselves on that network. */
function Profiles({
  cfg,
  update,
  push,
  refresh,
}: {
  cfg: Config;
  update: (m: (c: Config) => void) => void;
  push: Push;
  refresh: () => void;
}) {
  const [network, setNetwork] = useState<string>("");
  const [name, setName] = useState("");
  useEffect(() => {
    api
      .currentNetwork()
      .then(setNetwork)
      .catch(() => {});
  }, []);
  const act = (p: Promise<void>, done: string) =>
    p
      .then(() => (push("success", done), refresh()))
      .catch((e) => push("error", errorText(e)));
  return (
    <Expander
      icon={PinIcon}
      title="Arrangements per network"
      description={`Home desk, office… Each network can have its own arrangement of PCs. This PC is on: ${network || "…"}`}
      header={
        <Toggle
          checked={cfg.profiles.auto}
          onChange={(v) => update((c) => (c.profiles.auto = v))}
          label="Switch arrangement by network"
        />
      }
    >
      {cfg.profiles.list.map((p) => (
        <SubRow
          key={p.name}
          title={p.name}
          description={
            p.network + (p.network === network ? " · this network" : "")
          }
        >
          <div className="flex gap-2">
            <Button
              onClick={() => act(api.applyProfile(p.name), `Using “${p.name}”`)}
            >
              Use now
            </Button>
            <Button
              variant="subtle"
              onClick={() =>
                act(api.deleteProfile(p.name), `Removed “${p.name}”`)
              }
            >
              Remove
            </Button>
          </div>
        </SubRow>
      ))}
      <SubRow title="Save the current arrangement for this network">
        <div className="flex gap-2">
          <TextBox
            className="w-[160px]"
            placeholder="Name, e.g. Home"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <Button
            disabled={!name.trim()}
            onClick={() =>
              act(
                api.saveProfile(name).then(() => setName("")),
                `Saved “${name.trim()}”`,
              )
            }
          >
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
          .catch((e) =>
            push("error", `Couldn't save diagnostics: ${errorText(e)}`),
          )
          .finally(() => setBusy(false));
      }}
    >
      {busy ? <ProgressRing /> : <Ico icon={FileZipIcon} size={16} />} Save
      diagnostics
    </Button>
  );
}

/** What it takes to cross an edge: instantly, a push, a short rest, or a held key. */
export function EdgeRule({
  value,
  onChange,
}: {
  value: EdgeConfig;
  onChange: (e: EdgeConfig) => void;
}) {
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
      {value.mode === "push" && (
        <NumberBox
          value={value.push_px}
          min={10}
          max={2000}
          suffix="px"
          onCommit={(v) => set({ push_px: v })}
        />
      )}
      {value.mode === "dwell" && (
        <NumberBox
          value={value.dwell_ms}
          min={50}
          max={3000}
          suffix="ms"
          onCommit={(v) => set({ dwell_ms: v })}
        />
      )}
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
export function CommitText({
  value,
  onCommit,
  placeholder,
  className,
}: {
  value: string;
  onCommit: (v: string) => void;
  placeholder?: string;
  className?: string;
}) {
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

function UpdatesSection({
  autoCheck,
  onAutoCheck,
}: {
  autoCheck: boolean;
  onAutoCheck: (v: boolean) => void;
}) {
  const { state, check, restart } = useUpdates();
  const [, tick] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => tick((n) => n + 1), 30_000); // refresh "x min ago"
    return () => window.clearInterval(id);
  }, []);
  const phase = state?.phase ?? "idle";
  const pct = state?.total ? state.downloaded / state.total : undefined;
  const busy =
    phase === "checking" || phase === "downloading" || phase === "installing";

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
          <span
            className={phase === "error" ? "text-danger" : "text-accent-text"}
          >
            {busy ? (
              <ProgressRing
                size={20}
                value={phase === "downloading" ? pct : undefined}
              />
            ) : (
              <UpdateGlyph />
            )}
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
          <div
            className="h-full rounded-full bg-accent transition-[width] duration-200"
            style={{ width: `${Math.round((pct ?? 0) * 100)}%` }}
          />
        </div>
      )}
      {state?.notes && (phase === "ready" || phase === "downloading") && (
        <Expander
          icon={InformationCircleIcon}
          title={`What's new in ${state.version}`}
          description="Release notes"
          defaultOpen={phase === "ready"}
        >
          <div className="max-h-72 overflow-y-auto px-[52px] py-4">
            <ReleaseNotes text={state.notes} />
          </div>
        </Expander>
      )}
      <SettingsCard
        icon={RefreshIcon}
        title="Update automatically"
        description="Check every few hours and download new versions in the background. You choose when to restart."
      >
        <Toggle
          checked={autoCheck}
          onChange={onAutoCheck}
          label="Update automatically"
        />
      </SettingsCard>
    </Stack>
  );
}

function UpdateGlyph() {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <path d="M20 11a8 8 0 1 0-2.34 5.66" />
      <path d="M20 4v7h-7" />
    </svg>
  );
}

/** Windows: a SYSTEM helper so the other PC's mouse and keyboard work on UAC prompts and the
 * sign-in screen here (they are on a separate desktop that ordinary programs can't reach). */
function SecureDesktopCard({ push }: { push: Push }) {
  const [state, setState] = useState<[boolean, boolean] | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api
      .secureDesktopStatus()
      .then(setState)
      .catch(() => {});
  }, []);
  const set = (on: boolean) => {
    setBusy(true);
    api
      .setSecureDesktop(on)
      .then((s) => {
        setState(s);
        push(
          "success",
          on
            ? "UAC prompts and the sign-in screen can now be used from the other PCs."
            : "Removed.",
        );
      })
      .catch((e) => push("error", errorText(e)))
      .finally(() => setBusy(false));
  };
  const on = !!state?.[0];
  return (
    <SettingsCard
      icon={Shield01Icon}
      title="UAC prompts and the sign-in screen"
      description={
        on
          ? state?.[1]
            ? "On: the other PCs' mouse and keyboard work on UAC prompts and the lock screen here."
            : "Set up, but its service isn't running. Turn it off and on again."
          : "Windows puts these on a separate screen other PCs can't reach. A helper service (needs administrator, once) makes them work. Other programs you run could then also answer UAC prompts, so turn it on only if you need it."
      }
      keywords="uac admin administrator elevation prompt lock sign in login secure desktop winlogon"
    >
      {busy ? (
        <ProgressRing />
      ) : (
        <Toggle
          checked={on}
          onChange={set}
          label="UAC prompts and the sign-in screen"
        />
      )}
    </SettingsCard>
  );
}
