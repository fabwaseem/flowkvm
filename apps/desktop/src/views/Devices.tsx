import { ArrowDataTransferHorizontalIcon, Delete02Icon, Link04Icon, MoreHorizontalIcon, RefreshIcon, Unlink04Icon } from "@hugeicons/core-free-icons";
import { useState } from "react";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { NearbyList } from "@/components/NearbyList";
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
  Stack,
  SubRow,
  TextBox,
} from "@/components/ui/fluent";
import { api, errorText, type PairingView, type StatusSnapshot } from "@/lib/api";
import { availableDevices, deviceLabel, deviceState, myDevices, relationText, swapLabel, type MyDevice } from "@/lib/describe";
import type { Push } from "@/lib/hooks";
import { fmtDuration, fmtUs } from "@/lib/utils";

export function Devices({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const devices = myDevices(status);
  const [forget, setForget] = useState<MyDevice | null>(null);

  return (
    <div>
      <SectionTitle className="mt-0">Paired PCs</SectionTitle>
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
          <SubRow title="FlowKVM version">{d.version ?? "—"}</SubRow>
        </>
      )}
      <SubRow title="Security fingerprint" description="Compare with Settings → About on that PC to verify it">
        <span className="font-mono text-caption selectable">{d.fingerprint}</span>
      </SubRow>
      <SubRow title="Paired">{d.paired_at ? new Date(d.paired_at * 1000).toLocaleDateString() : "—"}</SubRow>
    </Expander>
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
          On the PC whose keyboard and mouse you want to use, show a code. On the other PC, enter that PC's address and the code.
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
            <TextBox placeholder="Address of the other PC, e.g. 192.168.1.20" value={address} onChange={(e) => setAddress(e.target.value)} />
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
