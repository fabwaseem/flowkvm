import { InformationCircleIcon, PlusSignIcon, RefreshIcon, Search01Icon } from "@hugeicons/core-free-icons";
import { useEffect, useState } from "react";
import { useAddPc } from "@/components/AddPc";
import { useConnect } from "@/components/ConnectFlow";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { Button, Expander, Ico, ProgressRing, SettingsCard, Stack, SubRow, Tag } from "@/components/ui/fluent";
import type { NearbyView, StatusSnapshot } from "@/lib/api";
import { deviceLabel } from "@/lib/describe";
import { useOs } from "@/lib/os";

/** Unpaired FlowKVM PCs on the network, each with a Connect button. */
export function NearbyList({ status, devices, emptyHint }: { status: StatusSnapshot; devices: NearbyView[]; emptyHint?: boolean }) {
  const { connect } = useConnect();
  const addPc = useAddPc();
  const os = useOs();
  // Discovery keeps listening in the background (new PCs still appear); the spinner only
  // shows while actively looking, for a short while after opening the page or "Look again".
  const [searchUntil, setSearchUntil] = useState(() => Date.now() + SEARCH_MS);
  const [now, setNow] = useState(Date.now());
  const searching = now < searchUntil;
  useEffect(() => {
    if (!searching) return;
    const t = setTimeout(() => setNow(Date.now()), Math.max(0, searchUntil - Date.now()) + 50);
    return () => clearTimeout(t);
  }, [searching, searchUntil]);
  const lookAgain = () => {
    setSearchUntil(Date.now() + SEARCH_MS);
    setNow(Date.now());
  };
  return (
    <Stack>
      {devices.map((d) => (
        <SettingsCard
          key={d.machine_id}
          icon={<DeviceGlyph kind={d.device} size={22} />}
          title={
            <span className="flex items-center gap-2">
              {d.name}
              {d.legacy && <Tag tone="warning">Needs update</Tag>}
            </span>
          }
          description={describe(d)}
        >
          <Button variant="accent" onClick={() => connect(d)} disabled={!!status.outgoing}>
            Connect
          </Button>
        </SettingsCard>
      ))}
      <div className="surface-card flex min-h-[60px] items-center gap-4 px-4 py-3">
        <span className="flex w-5 justify-center">{searching ? <ProgressRing size={18} /> : <Ico icon={Search01Icon} size={18} className="text-fg-2" />}</span>
        <div className="min-w-0 flex-1">
          <div className="text-body">
            {searching
              ? devices.length
                ? "Looking for more PCs…"
                : "Looking for PCs on your network…"
              : devices.length
                ? `Found ${devices.length} PC${devices.length === 1 ? "" : "s"} on your network`
                : "No other PCs found on your network"}
          </div>
          <div className="mt-0.5 text-caption text-fg-2">
            {searching
              ? emptyHint
                ? "Any PC on this network running FlowKVM appears here."
                : "PCs running FlowKVM on this network appear here within a few seconds."
              : "PCs that start FlowKVM later still appear here by themselves."}
          </div>
        </div>
        {!searching && (
          <Button onClick={lookAgain}>
            <Ico icon={RefreshIcon} size={16} /> Look again
          </Button>
        )}
      </div>
      <SettingsCard
        icon={PlusSignIcon}
        title="Install FlowKVM on another PC"
        description="Get a link to open on the other PC. It downloads straight from this PC; no internet needed."
      >
        <Button onClick={addPc.open}>
          <Ico icon={PlusSignIcon} size={16} /> Add a PC
        </Button>
      </SettingsCard>
      <Expander icon={InformationCircleIcon} title="Don't see your PC?" description="Things to check">
        <SubRow title="Same network" description="Both PCs must be on the same local network (Wi-Fi or cable). Guest networks often block PCs from seeing each other." />
        <SubRow title="FlowKVM open on both" description="It can stay minimised in the system tray, but it has to be running." />
        {os === "windows" && (
          <>
            <SubRow title="Network type is Private" description="Windows blocks discovery on Public networks. Settings → Network & internet → your network → Private network." />
            <SubRow title="Firewall" description="Allow FlowKVM when Windows Firewall asks. Ports: TCP 47800 and 47802, UDP 47801." />
          </>
        )}
        {os === "macos" && (
          <SubRow title="Local Network access" description="Turn on FlowKVM in System Settings → Privacy & Security → Local Network, and allow incoming connections if the firewall asks." />
        )}
        {os === "linux" && (
          <SubRow title="Firewall" description="If a firewall is on (ufw, firewalld), allow TCP 47800 and 47802 and UDP 47801, e.g. sudo ufw allow 47800:47802/tcp && sudo ufw allow 47801/udp." />
        )}
        <SubRow title={`This PC: ${status.interfaces.map((i) => i.ip).join(", ") || "no network"}`} description="Devices → Connect manually works when discovery is blocked." />
      </Expander>
    </Stack>
  );
}

/** How long the list shows that it is actively looking. */
const SEARCH_MS = 15_000;

function describe(d: NearbyView) {
  const kind = deviceLabel(d.device);
  if (d.legacy) return `${kind} · ${d.address} · runs an older FlowKVM`;
  if (d.role === "client" && d.sessions > 0) return `${kind} · ${d.address} · controlled by another PC`;
  if (d.role === "host" && d.sessions > 0) return `${kind} · ${d.address} · sharing with ${d.sessions} PC${d.sessions > 1 ? "s" : ""}`;
  return `${kind} · ${d.address} · ready to connect`;
}
