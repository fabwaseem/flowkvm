import { DeviceBadges } from "@/components/DeviceBadges";
import {
  ArrowDataTransferHorizontalIcon,
  Cursor01Icon,
  Delete02Icon,
  Link04Icon,
  MoreHorizontalIcon,
  PowerSocket01Icon,
  RefreshIcon,
  Unlink04Icon,
} from "@hugeicons/core-free-icons";
import { useState } from "react";
import { CommitText, EdgeRule } from "@/views/Settings";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { NearbyList } from "@/components/NearbyList";
import { Phones } from "@/components/Phones";
import { PowerAllMenu } from "@/components/PowerAll";
import {
  Button,
  CodeDisplay,
  CodeInput,
  Dialog,
  Dot,
  Expander,
  Ico,
  InfoBar,
  Menu,
  MenuItem,
  MenuSeparator,
  ProgressRing,
  SectionTitle,
  NumberBox,
  Select,
  Stack,
  SubRow,
  TextBox,
  Toggle,
} from "@/components/ui/fluent";
import { api, errorText, type Config, type PairingView, type PcSettings, type StatusSnapshot } from "@/lib/api";
import { availableDevices, deviceLabel, deviceState, deviceStatusText, myDevices, relationText, swapLabel, type MyDevice } from "@/lib/describe";
import { useConfig, type Push } from "@/lib/hooks";
import { fmtDuration, fmtUs } from "@/lib/utils";

export function Devices({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const devices = myDevices(status);
  const [forget, setForget] = useState<MyDevice | null>(null);

  return (
    <div>
      <div className="flex items-center justify-between">
        <SectionTitle className="mt-0">Paired PCs</SectionTitle>
        {devices.length > 0 && <PowerAllMenu />}
      </div>
      {devices.length === 0 ? (
        <div className="surface-card px-4 py-5 text-body text-fg-2">
          No paired PCs yet. Connect one below. Once paired, PCs reconnect by themselves whenever FlowKVM runs on both.
        </div>
      ) : (
        <Stack>
          {devices.map((d) => (
            <DeviceCard key={d.machine_id} d={d} status={status} refresh={refresh} push={push} onForget={() => setForget(d)} />
          ))}
        </Stack>
      )}

      <Phones push={push} />

      <SectionTitle>Available on your network</SectionTitle>
      <NearbyList status={status} devices={availableDevices(status)} emptyHint />

      <SectionTitle>Advanced</SectionTitle>
      <ManualConnect status={status} refresh={refresh} push={push} />

      <Dialog
        open={!!forget}
        onOpenChange={(o) => !o && setForget(null)}
        title={`Forget ${forget?.name}?`}
        footer={
          <>
            <Button
              variant="danger"
              onClick={async () => {
                if (!forget) return;
                try {
                  await api.unpair(forget.machine_id);
                  push("success", `${forget.name} was removed`);
                  refresh();
                } catch (e) {
                  push("error", errorText(e));
                }
                setForget(null);
              }}
            >
              Forget
            </Button>
            <Button onClick={() => setForget(null)}>Cancel</Button>
          </>
        }
      >
        <p className="text-body text-fg-2">
          The connection closes and both PCs forget each other ({forget?.name} is told now, or the next time it comes online). To use it again, connect them again from Home.
        </p>
      </Dialog>
    </div>
  );
}

function DeviceCard({ d, status, refresh, push, onForget }: { d: MyDevice; status: StatusSnapshot; refresh: () => void; push: Push; onForget: () => void }) {
  const isClient = status.role === "client";
  const run = (f: () => Promise<void>) => async () => {
    try {
      await f();
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  const st = deviceState(d);
  return (
    <Expander
      title={
        <span className="flex items-center gap-3">
          <DeviceGlyph kind={d.device} size={28} active={d.connected} offline={!d.online} />
          <span className="flex flex-col">
            <span>{d.name}</span>
            <span className="text-caption text-fg-2">
              {d.disconnected
                ? d.relation === "controlled"
                  ? `Disconnected · reconnect from ${d.name}`
                  : "Disconnected · use Reconnect now to connect again"
                : relationText(d)}
            </span>
          </span>
        </span>
      }
      header={
        <>
          <span className="flex items-center gap-2 text-caption text-fg-2">
            <Dot tone={st.tone} pulse={st.pulse} />
            {d.connected && d.rtt_us !== null ? `Connected · ${fmtUs(d.rtt_us)}` : st.text}
          </span>
          <DeviceBadges status={d.status} />
          {d.connected && d.switch_number !== null && (
            <Button
              size="compact"
              onClick={run(() => api.switchTo(d.machine_id))}
              title={status.switch_order.length > 1 ? `Shortcut: number ${d.switch_number}` : undefined}
            >
              <Ico icon={Cursor01Icon} size={14} /> Switch here
            </Button>
          )}
          {d.wakeable && (
            <Button
              size="compact"
              onClick={run(async () => {
                await api.wakePc(d.machine_id);
                push("info", `Wake-up sent to ${d.name}. It reconnects once it's awake.`);
              })}
            >
              <Ico icon={PowerSocket01Icon} size={14} /> Wake
            </Button>
          )}
          <Menu
            trigger={
              <Button variant="subtle" size="icon" aria-label={`More options for ${d.name}`}>
                <Ico icon={MoreHorizontalIcon} size={16} />
              </Button>
            }
          >
            {d.connected && d.can_swap && (
              <MenuItem
                icon={ArrowDataTransferHorizontalIcon}
                onSelect={run(async () => {
                  await api.reverseConnection();
                  push("info", "Swapping… both PCs reconnect in a moment.");
                })}
              >
                {swapLabel(d)}
              </MenuItem>
            )}
            {isClient && d.connected && <MenuItem icon={Unlink04Icon} onSelect={run(api.disconnect)}>Disconnect</MenuItem>}
            {isClient && !d.connected && <MenuItem icon={RefreshIcon} onSelect={run(api.reconnect)}>Reconnect now</MenuItem>}
            {!isClient && d.connected && <MenuItem icon={Unlink04Icon} onSelect={run(api.disconnect)}>Disconnect all</MenuItem>}
            <MenuSeparator />
            <MenuItem icon={Delete02Icon} danger onSelect={onForget}>
              Forget this PC
            </MenuItem>
          </Menu>
        </>
      }
    >
      <SubRow title="Type">{deviceLabel(d.device)}</SubRow>
      <SubRow title="Address">
        <span className="selectable tabular">{d.address ?? "—"}</span>
      </SubRow>
      {d.connected && (
        <>
          <SubRow title="Connected for">{d.connected_secs !== null ? fmtDuration(d.connected_secs) : "—"}</SubRow>
          <SubRow title="Network round trip" description="Median over recent heartbeats">
            {d.rtt_us !== null ? fmtUs(d.rtt_us) : "measuring…"}
          </SubRow>
          {deviceStatusText(d.status).length > 0 && <SubRow title="Battery and Wi-Fi">{deviceStatusText(d.status).join(" · ")}</SubRow>}
          <SubRow title="FlowKVM version">{d.version ?? "—"}</SubRow>
        </>
      )}
      <SubRow title="Security fingerprint" description="Compare with Settings → About on that PC to verify it">
        <span className="font-mono text-caption selectable">{d.fingerprint}</span>
      </SubRow>
      <SubRow title="Paired">{d.paired_at ? new Date(d.paired_at * 1000).toLocaleDateString() : "—"}</SubRow>
      {!isClient && d.relation === "controlled" && <PcTuning id={d.machine_id} status={status} refresh={refresh} push={push} />}
    </Expander>
  );
}

const DEFAULT_PC: Omit<PcSettings, "machine_id"> = { pointer_speed: 1, scroll_speed: 1, invert_scroll: false, edge: null };

/** Pointer, scroll and edge settings for one PC this one controls. */
function PcTuning({ id, status, refresh, push }: { id: string; status: StatusSnapshot; refresh: () => void; push: Push }) {
  const { cfg, reload } = useConfig(push);
  if (!cfg) return null;
  // Several PCs' cards can be open: save on top of the latest settings, not this card's copy.
  const update = (mutate: (c: Config) => void) =>
    api
      .config()
      .then(async (fresh) => {
        mutate(fresh);
        await api.saveConfig(fresh);
        await reload();
        refresh();
      })
      .catch((e) => push("error", errorText(e)));
  const pc = cfg.input.per_pc.find((p) => p.machine_id === id) ?? { machine_id: id, ...DEFAULT_PC };
  const set = (patch: Partial<PcSettings>) =>
    update((c) => {
      const next = { ...pc, ...patch };
      const rest = c.input.per_pc.filter((p) => p.machine_id !== id);
      const isDefault = next.pointer_speed === 1 && next.scroll_speed === 1 && !next.invert_scroll && !next.edge && !next.key_map?.length;
      c.input.per_pc = isDefault ? rest : [...rest, next];
    });
  const pct = (v: number) => Math.round(v * 100);
  return (
    <>
      <SubRow title="Pointer speed on this PC">
        <NumberBox value={pct(pc.pointer_speed)} min={20} max={500} suffix="%" onCommit={(v) => set({ pointer_speed: v / 100 })} />
      </SubRow>
      <SubRow title="Scroll speed on this PC">
        <NumberBox value={pct(pc.scroll_speed)} min={20} max={1000} suffix="%" onCommit={(v) => set({ scroll_speed: v / 100 })} />
      </SubRow>
      <SubRow
        title="Use its microphone on this PC"
        description={
          status.virtual_mic
            ? `In Zoom, Teams and other apps here, choose “${status.virtual_mic}” as the microphone`
            : "Needs a free virtual audio cable on this PC (VB-CABLE) to show up as a microphone"
        }
      >
        <div className="flex items-center gap-2">
          {!status.virtual_mic && (
            <Button size="compact" variant="subtle" onClick={() => api.openUrl("https://vb-audio.com/Cable/").catch(() => {})}>
              Get VB-CABLE
            </Button>
          )}
          <Toggle
            disabled={!status.virtual_mic}
            checked={cfg.input.mic_from === id}
            onChange={(v) => update((c) => (c.input.mic_from = v ? id : c.input.mic_from === id ? "" : c.input.mic_from))}
            label="Use its microphone on this PC"
          />
        </div>
      </SubRow>
      <SubRow
        title="Use its camera on this PC"
        description={
          status.virtual_cam
            ? `In Zoom, Teams and other apps here, choose “${status.virtual_cam}” as the camera (while OBS's own virtual camera is off)`
            : "Needs OBS Studio on this PC: its virtual camera shows the other PC's camera"
        }
      >
        <div className="flex items-center gap-2">
          {!status.virtual_cam && (
            <Button size="compact" variant="subtle" onClick={() => api.openUrl("https://obsproject.com/").catch(() => {})}>
              Get OBS Studio
            </Button>
          )}
          <Toggle
            disabled={!status.virtual_cam}
            checked={cfg.input.cam_from === id}
            onChange={(v) => update((c) => (c.input.cam_from = v ? id : c.input.cam_from === id ? "" : c.input.cam_from))}
            label="Use its camera on this PC"
          />
        </div>
      </SubRow>
      <SubRow title="Key mappings" description="Keys that type as other keys on this PC, for example CapsLock=Ctrl, RightAlt=Win">
        <CommitText
          value={(pc.key_map ?? []).map((m) => `${m.from}=${m.to}`).join(", ")}
          className="w-[260px] font-mono"
          placeholder="None"
          onCommit={(v) =>
            set({
              key_map: v
                .split(",")
                .map((p) => p.split("=").map((s) => s.trim()))
                .filter((p) => p.length === 2 && p[0] && p[1])
                .map(([from, to]) => ({ from, to })),
            })
          }
        />
      </SubRow>
      <SubRow title="Reverse scrolling" description="Natural scrolling, like a touchpad">
        <Toggle checked={pc.invert_scroll} onChange={(v) => set({ invert_scroll: v })} label="Reverse scrolling" />
      </SubRow>
      <SubRow title="To cross onto this PC">
        <div className="flex items-center gap-2">
          <Select
            className="w-[150px]"
            value={pc.edge ? "own" : "general"}
            onChange={(v) => set({ edge: v === "own" ? { ...cfg.input.edge } : null })}
            options={[
              { value: "general", label: "Same as Settings" },
              { value: "own", label: "Its own rule" },
            ]}
          />
          {pc.edge && <EdgeRule value={pc.edge} onChange={(e) => set({ edge: e })} />}
        </div>
      </SubRow>
    </>
  );
}

/** For networks that block discovery: classic code + address pairing. */
function ManualConnect({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const [code, setCode] = useState("");
  const [address, setAddress] = useState("");
  const [shown, setShown] = useState<PairingView | null>(null);
  const [busy, setBusy] = useState(false);
  const pairing = status.pairing ?? shown;

  const showCode = async () => {
    setBusy(true);
    try {
      setShown(await api.startPairing());
      refresh();
    } catch (e) {
      push("error", errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const join = async () => {
    setBusy(true);
    try {
      await api.pairWith(code, address.trim() || null);
      push("info", "Connecting…");
      setCode("");
      refresh();
    } catch (e) {
      push("error", errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Expander icon={Link04Icon} title="Connect manually" description="When PCs can't find each other automatically (VPNs, guest or segmented networks)">
      <div className="space-y-4 px-[52px] py-4">
        <InfoBar severity="info">
          On the PC whose keyboard and mouse you want to use, show a code. On the other PC, enter that PC's address and the code. Works across networks too: put both PCs on
          a private network such as Tailscale or WireGuard (or forward TCP port 47800) and enter the other PC's name or address, e.g. desk.tailnet.ts.net.
        </InfoBar>
        <div className="grid grid-cols-2 gap-6">
          <div className="space-y-3">
            <div className="text-body-strong">Share this PC's keyboard and mouse</div>
            <p className="text-caption text-fg-2">
              This PC's address: <span className="selectable font-medium text-fg">{status.interfaces.map((i) => i.ip).join(", ") || "—"}</span>
            </p>
            {pairing && status.pairing ? (
              <div className="space-y-2">
                <CodeDisplay code={pairing.code} />
                <div className="flex items-center justify-between text-caption text-fg-2">
                  <span>Valid for {status.pairing.expires_in_secs}s</span>
                  <Button size="compact" variant="subtle" onClick={() => api.cancelPairing().then(() => (setShown(null), refresh()))}>
                    Cancel
                  </Button>
                </div>
              </div>
            ) : (
              <Button onClick={showCode} disabled={busy}>
                Show a code
              </Button>
            )}
          </div>
          <div className="space-y-3">
            <div className="text-body-strong">Use another PC's keyboard and mouse</div>
            <TextBox placeholder="Address or name, e.g. 192.168.1.20 or desk.tailnet.ts.net" value={address} onChange={(e) => setAddress(e.target.value)} />
            <CodeInput value={code} onChange={setCode} />
            <Button variant="accent" onClick={join} disabled={busy || code.length !== 8}>
              {busy ? <ProgressRing size={16} /> : "Connect"}
            </Button>
          </div>
        </div>
      </div>
    </Expander>
  );
}
