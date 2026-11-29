import { ComputerIcon, Key01Icon, LaptopIcon, Unlink01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Badge, Card, CardBody, CardHeader, Input, Label } from "@/components/ui/primitives";
import { api, errorText, type PeerView, type StatusSnapshot } from "@/lib/api";
import type { Toast } from "@/lib/hooks";
import { fmtUs } from "@/lib/utils";

type Push = (k: Toast["kind"], t: string) => void;

function PeerList({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const [confirm, setConfirm] = useState<string | null>(null);
  const unpair = async (p: PeerView) => {
    if (confirm !== p.machine_id) {
      setConfirm(p.machine_id);
      return;
    }
    try {
      await api.unpair(p.machine_id);
      push("info", `Unpaired ${p.name}`);
      setConfirm(null);
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  return (
    <Card>
      <CardHeader
        title="Paired devices"
        description="Only these devices can connect. Keys are stored encrypted with Windows DPAPI."
      />
      <CardBody>
        {status.peers.length === 0 ? (
          <p className="text-xs text-muted-foreground">Nothing paired yet.</p>
        ) : (
          <div className="divide-y">
            {status.peers.map((p) => {
              const live = status.sessions.find((s) => s.machine_id === p.machine_id);
              return (
                <div key={p.machine_id} className="flex items-center gap-3 py-2.5">
                  <HugeiconsIcon
                    icon={p.role === "client" ? LaptopIcon : ComputerIcon}
                    size={20}
                    strokeWidth={1.5}
                    className={live ? "text-lime" : "text-muted-foreground"}
                  />
                  <div className="min-w-0">
                    <div className="font-medium">{p.name}</div>
                    <div className="font-mono text-[11px] text-subtle">
                      {p.fingerprint} · paired {new Date(p.paired_at * 1000).toLocaleDateString()}
                    </div>
                  </div>
                  <div className="ml-auto flex items-center gap-2">
                    {live ? (
                      <Badge tone="lime">online · {fmtUs(live.rtt.p50_us)}</Badge>
                    ) : (
                      <Badge>offline</Badge>
                    )}
                    <Button
                      size="sm"
                      variant={confirm === p.machine_id ? "destructive" : "ghost"}
                      onClick={() => unpair(p)}
                      onBlur={() => setConfirm(null)}
                    >
                      <HugeiconsIcon icon={Unlink01Icon} size={14} />
                      {confirm === p.machine_id ? "Confirm unpair" : "Unpair"}
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </CardBody>
    </Card>
  );
}

function HostPairing({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const p = status.pairing;
  const start = async () => {
    try {
      await api.startPairing();
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  return (
    <Card>
      <CardHeader
        title="Pair a new device"
        description="Generates a one-time code. It works once, expires after 2 minutes, and a wrong attempt invalidates it."
      />
      <CardBody>
        {p ? (
          <div className="flex items-center gap-6">
            <div className="rounded-lg border border-lime/40 bg-lime/[0.05] px-6 py-4">
              <div className="font-mono text-[34px] leading-none font-semibold tracking-[0.18em] text-lime selectable">
                {p.code}
              </div>
            </div>
            <div className="space-y-2 text-[13px]">
              <p>
                On the laptop: FlowKVM → <span className="font-medium">Devices</span> → enter this code.
              </p>
              <p className="text-xs text-muted-foreground tabular">Expires in {p.expires_in_secs}s</p>
              <Button size="sm" variant="ghost" onClick={() => api.cancelPairing().then(refresh)}>
                Cancel
              </Button>
            </div>
          </div>
        ) : (
          <div className="flex items-center gap-4">
            <Button onClick={start}>
              <HugeiconsIcon icon={Key01Icon} size={15} /> Pair new device
            </Button>
            <p className="text-xs text-muted-foreground">
              Listening on {status.listen_address || "—"} · fingerprint{" "}
              <span className="font-mono">{status.fingerprint}</span>
            </p>
          </div>
        )}
      </CardBody>
    </Card>
  );
}

function ClientPairing({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  const [codes, setCodes] = useState<Record<string, string>>({});
  const [manualAddr, setManualAddr] = useState("");
  const [manualCode, setManualCode] = useState("");
  const pair = async (code: string, target: string | null) => {
    try {
      await api.pairWith(code, target);
      push("info", "Pairing…");
      refresh();
    } catch (e) {
      push("error", errorText(e));
    }
  };
  return (
    <Card>
      <CardHeader
        title="Connect to a host"
        description="Hosts on this network announce themselves automatically. Enter the code shown on the host."
        action={
          status.pairing_in_progress ? (
            <Button size="sm" variant="ghost" onClick={() => api.cancelPairing().then(refresh)}>
              Cancel pairing
            </Button>
          ) : null
        }
      />
      <CardBody className="space-y-4">
        {status.discovered.length === 0 ? (
          <p className="text-xs text-muted-foreground">
            No host found yet. Make sure FlowKVM runs on the host in Host role, both PCs are on the same
            network, and UDP 47801 is allowed through the firewall — or use the manual address below.
          </p>
        ) : (
          <div className="divide-y rounded-md border">
            {status.discovered.map((d) => (
              <div key={d.machine_id} className="flex items-center gap-3 px-3 py-2.5">
                <HugeiconsIcon icon={ComputerIcon} size={20} strokeWidth={1.5} className="text-muted-foreground" />
                <div className="min-w-0">
                  <div className="font-medium">{d.name}</div>
                  <div className="font-mono text-[11px] text-subtle">
                    {d.address} · {d.fingerprint}
                  </div>
                </div>
                <div className="ml-auto flex items-center gap-2">
                  {d.paired ? (
                    <Badge tone="lime">paired</Badge>
                  ) : (
                    <>
                      <Input
                        className="w-[130px] font-mono uppercase"
                        placeholder="XXXX-XXXX"
                        maxLength={9}
                        value={codes[d.machine_id] ?? ""}
                        onChange={(e) => setCodes((c) => ({ ...c, [d.machine_id]: e.target.value }))}
                      />
                      <Button
                        size="sm"
                        disabled={(codes[d.machine_id] ?? "").replace(/[-\s]/g, "").length !== 8}
                        onClick={() => pair(codes[d.machine_id], d.machine_id)}
                      >
                        Pair
                      </Button>
                    </>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
        <div className="grid grid-cols-[1fr_150px_auto] items-end gap-2">
          <div className="space-y-1">
            <Label>Host address (manual)</Label>
            <Input placeholder="192.168.1.20 or 192.168.1.20:47800" value={manualAddr} onChange={(e) => setManualAddr(e.target.value)} />
          </div>
          <div className="space-y-1">
            <Label>Pairing code</Label>
            <Input className="font-mono uppercase" placeholder="XXXX-XXXX" maxLength={9} value={manualCode} onChange={(e) => setManualCode(e.target.value)} />
          </div>
          <Button
            variant="secondary"
            disabled={!manualAddr.trim() || manualCode.replace(/[-\s]/g, "").length !== 8}
            onClick={() => pair(manualCode, manualAddr.trim())}
          >
            Pair
          </Button>
        </div>
        <div className="flex gap-2">
          <Button size="sm" variant="secondary" onClick={() => api.reconnect().then(refresh)}>
            Reconnect
          </Button>
          <Button size="sm" variant="ghost" onClick={() => api.disconnect().then(refresh)}>
            Disconnect
          </Button>
        </div>
      </CardBody>
    </Card>
  );
}

export function Devices({ status, refresh, push }: { status: StatusSnapshot; refresh: () => void; push: Push }) {
  return (
    <div className="mx-auto max-w-[920px] space-y-4">
      {status.role === "host" ? (
        <HostPairing status={status} refresh={refresh} push={push} />
      ) : (
        <ClientPairing status={status} refresh={refresh} push={push} />
      )}
      <PeerList status={status} refresh={refresh} push={push} />
    </div>
  );
}
