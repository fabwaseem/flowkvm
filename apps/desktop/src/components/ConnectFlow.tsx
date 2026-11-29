// The connection flow. Users never pick "host" or "client" and never type a code: they pick
// whose keyboard and mouse to use, and the other PC asks its user to accept with one click.
// Roles are assigned by the engine. One dialog covers both directions and incoming requests.
import { ArrowRight02Icon, KeyboardIcon, Shield01Icon } from "@hugeicons/core-free-icons";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { Button, Dialog, Ico, InfoBar, ProgressRing } from "@/components/ui/fluent";
import { api, errorText, type DeviceKind, type InviteView, type NearbyView, type StatusSnapshot } from "@/lib/api";
import { useEngineEvent } from "@/lib/hooks";
import { cn } from "@/lib/utils";

interface Peer {
  machine_id: string;
  name: string;
  device: DeviceKind;
}

type Phase =
  | { step: "choose"; peer: Peer; legacy: boolean; choice: Choice }
  /** We invited; waiting for the other PC's user. `sharing`: this PC's keyboard is shared. */
  | { step: "waiting"; peer: Peer; sharing: boolean; since: number }
  /** The other PC invited this one. `sharing`: the other PC offers its keyboard. */
  | { step: "incoming"; peer: Peer; offer: boolean; security: string }
  | { step: "joining"; peer: Peer }
  | { step: "done"; peer: Peer; sharing: boolean }
  | { step: "declined"; peer: Peer; retry: () => void }
  | { step: "failed"; peer: Peer; message: string; retry?: () => void };

interface Ctx {
  connect: (d: NearbyView) => void;
  /** True while the dialog is open (global error toasts are suppressed meanwhile). */
  busy: boolean;
}

const ConnectCtx = createContext<Ctx>({ connect: () => {}, busy: false });
export const useConnect = () => useContext(ConnectCtx);

export function ConnectFlowProvider({
  status,
  refresh,
  onArrange,
  children,
}: {
  status: StatusSnapshot | null;
  refresh: () => void;
  onArrange: () => void;
  children: React.ReactNode;
}) {
  const [phase, setPhase] = useState<Phase | null>(null);
  const [working, setWorking] = useState(false);
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const statusRef = useRef(status);
  statusRef.current = status;
  /** Invites this dialog already handled (so closing it does not reopen it). */
  const seenInvites = useRef(new Set<string>());

  const close = useCallback(() => {
    setPhase(null);
    setWorking(false);
  }, []);

  const connect = useCallback((d: NearbyView) => {
    setPhase({ step: "choose", peer: d, legacy: d.legacy, choice: recommend(me(statusRef.current), d) });
  }, []);

  const invite = async (peer: Peer, sharing: boolean) => {
    setWorking(true);
    try {
      await api.connectDevice(peer.machine_id, sharing);
      setPhase({ step: "waiting", peer, sharing, since: Date.now() });
      refresh();
    } catch (e) {
      setPhase({ step: "failed", peer, message: errorText(e) });
    } finally {
      setWorking(false);
    }
  };

  const accept = async (peer: Peer, offer: boolean) => {
    setWorking(true);
    try {
      await api.acceptInvite(peer.machine_id);
      // Accepting an offer pairs now; accepting a request makes this PC offer back, and the
      // other PC accepts that by itself.
      setPhase(offer ? { step: "joining", peer } : { step: "waiting", peer, sharing: true, since: Date.now() });
      refresh();
    } catch (e) {
      setPhase({ step: "failed", peer, message: errorText(e) });
    } finally {
      setWorking(false);
    }
  };

  // Incoming invites open the dialog by themselves; the answer to our own request is
  // accepted automatically (the user already chose on this PC).
  const invites = status?.invites;
  useEffect(() => {
    if (!invites?.length) return;
    const cur = phaseRef.current;
    for (const inv of invites) {
      const key = `${inv.machine_id}:${inv.nonce}`;
      if (seenInvites.current.has(key)) continue;
      if (cur?.step === "waiting" && !cur.sharing && inv.machine_id === cur.peer.machine_id && inv.kind === "offer") {
        seenInvites.current.add(key);
        accept(cur.peer, true);
        return;
      }
      if (cur && cur.step !== "done" && cur.step !== "failed" && cur.step !== "declined") continue; // busy
      seenInvites.current.add(key);
      setPhase(openInvite(inv));
      return;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [invites]);

  // Watch the engine for the end of each step.
  useEngineEvent((ev) => {
    const cur = phaseRef.current;
    if (!cur) return;
    if (ev.type === "paired" && (cur.step === "waiting" || cur.step === "joining")) {
      setPhase({ step: "done", peer: cur.peer, sharing: cur.step === "waiting" });
      refresh();
    }
    if (ev.type === "declined" && cur.step === "waiting") {
      const { peer, sharing } = cur;
      setPhase({ step: "declined", peer, retry: () => invite(peer, sharing) });
    }
    if (ev.type === "error" && cur.step === "joining") {
      setPhase({ step: "failed", peer: cur.peer, message: ev.message });
    }
  });

  // Expiry or cancellation on the other side.
  useEffect(() => {
    if (!status || !phase) return;
    if (phase.step === "waiting" && !status.outgoing && !working && Date.now() - phase.since > 3000) {
      const { peer, sharing } = phase;
      setPhase({
        step: "failed",
        peer,
        message: `${peer.name} didn't answer in time. Make sure FlowKVM is open there.`,
        retry: () => invite(peer, sharing),
      });
    }
    if (phase.step === "incoming" && !working && !status.invites.some((i) => i.machine_id === phase.peer.machine_id)) {
      setPhase({ step: "failed", peer: phase.peer, message: `${phase.peer.name} stopped connecting.` });
    }
    if (phase.step === "joining" && status.state === "connected" && status.sessions.some((s) => s.machine_id === phase.peer.machine_id)) {
      setPhase({ step: "done", peer: phase.peer, sharing: false });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status, phase]);

  const cancel = async () => {
    const cur = phaseRef.current;
    close();
    if (!cur) return;
    try {
      if (cur.step === "waiting") await api.cancelConnect();
      if (cur.step === "incoming") await api.declineInvite(cur.peer.machine_id);
      if (cur.step === "joining") await api.cancelPairing();
    } catch {
      /* best effort */
    }
    refresh();
  };

  const value = useMemo(() => ({ connect, busy: phase !== null }), [connect, phase]);

  return (
    <ConnectCtx.Provider value={value}>
      {children}
      {phase && status && (
        <FlowDialog
          phase={phase}
          status={status}
          working={working}
          onCancel={cancel}
          onClose={close}
          onChoose={(c) => setPhase((p) => (p?.step === "choose" ? { ...p, choice: c } : p))}
          onInvite={invite}
          onAccept={accept}
          onArrange={() => {
            close();
            onArrange();
          }}
        />
      )}
    </ConnectCtx.Provider>
  );
}

function openInvite(inv: InviteView): Phase {
  return {
    step: "incoming",
    peer: { machine_id: inv.machine_id, name: inv.name, device: inv.device },
    offer: inv.kind === "offer",
    security: inv.security,
  };
}

/* ───────────────────────────── Dialog content ───────────────────────────── */

function FlowDialog(props: {
  phase: Phase;
  status: StatusSnapshot;
  working: boolean;
  onCancel: () => void;
  onClose: () => void;
  onChoose: (c: Choice) => void;
  onInvite: (p: Peer, sharing: boolean) => void;
  onAccept: (p: Peer, offer: boolean) => void;
  onArrange: () => void;
}) {
  const { phase, status, working } = props;
  const me: Peer = { machine_id: status.machine_id, name: status.machine_name, device: status.device };
  const p = phase.peer;
  let title: string;
  let body: React.ReactNode;
  let footer: React.ReactNode;

  switch (phase.step) {
    case "choose":
      title = `Connect to ${p.name}`;
      body = <ChooseBody me={me} peer={p} status={status} legacy={phase.legacy} choice={phase.choice} onChange={props.onChoose} />;
      footer = (
        <>
          <Button variant="accent" disabled={working || phase.legacy} onClick={() => props.onInvite(p, phase.choice === "share")}>
            {working ? <ProgressRing size={16} /> : "Connect"}
          </Button>
          <Button onClick={props.onCancel}>Cancel</Button>
        </>
      );
      break;
    case "waiting": {
      const security = status.outgoing?.machine_id === p.machine_id ? status.outgoing.security : "";
      title = `Waiting for ${p.name}`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction={phase.sharing ? "out" : "in"} waiting />
          <div className="flex items-center gap-3 text-body text-fg-2">
            <ProgressRing size={16} />
            <span>
              A request appeared on <b className="text-fg">{p.name}</b>. Click <b className="text-fg">{phase.sharing ? "Accept" : "Allow"}</b> there to connect.
            </span>
          </div>
          {security && <SecurityNumber value={security} other={p.name} />}
        </div>
      );
      footer = <Button onClick={props.onCancel}>Cancel</Button>;
      break;
    }
    case "incoming":
      title = phase.offer ? `${p.name} wants to connect` : `${p.name} wants to use this PC's keyboard`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction={phase.offer ? "in" : "out"} />
          <p className="text-body text-fg-2">
            {phase.offer ? (
              <>
                Use <b className="text-fg">{p.name}</b>'s keyboard and mouse on this PC. Its pointer crosses over at the screen edge.
              </>
            ) : (
              <>
                Let <b className="text-fg">{p.name}</b> be controlled with this PC's keyboard and mouse. You'll move the pointer off the edge of this screen to cross over.
              </>
            )}
          </p>
          <SecurityNumber value={phase.security} other={p.name} />
          <RoleWarning status={status} becoming={phase.offer ? "client" : "host"} />
        </div>
      );
      footer = (
        <>
          <Button variant="accent" disabled={working} onClick={() => props.onAccept(p, phase.offer)}>
            {working ? <ProgressRing size={16} /> : phase.offer ? "Accept" : "Allow"}
          </Button>
          <Button disabled={working} onClick={props.onCancel}>
            Decline
          </Button>
        </>
      );
      break;
    case "joining":
      title = `Connecting to ${p.name}`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="in" waiting />
          <div className="flex items-center gap-3 text-body text-fg-2">
            <ProgressRing size={16} /> Setting up an encrypted connection…
          </div>
        </div>
      );
      footer = <Button onClick={props.onCancel}>Cancel</Button>;
      break;
    case "done":
      title = "You're connected";
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction={phase.sharing ? "out" : "in"} connected />
          <div className="flex items-start gap-3">
            <SuccessMark />
            <p className="text-body text-fg-2">
              {phase.sharing ? (
                <>
                  This PC's keyboard and mouse now control <b className="text-fg">{p.name}</b>. Move the pointer off the screen edge to cross over. Next, place {p.name} where it sits on your desk.
                </>
              ) : (
                <>
                  <b className="text-fg">{p.name}</b> now controls this PC. Its pointer crosses over at the edge set on {p.name}.
                </>
              )}
            </p>
          </div>
        </div>
      );
      footer = phase.sharing ? (
        <>
          <Button variant="accent" onClick={props.onArrange}>
            Arrange screens
          </Button>
          <Button onClick={props.onClose}>Done</Button>
        </>
      ) : (
        <Button variant="accent" onClick={props.onClose}>
          Done
        </Button>
      );
      break;
    case "declined":
      title = `${p.name} declined`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="out" />
          <p className="text-body text-fg-2">
            Someone at <b className="text-fg">{p.name}</b> clicked Decline, so nothing was connected.
          </p>
        </div>
      );
      footer = (
        <>
          <Button variant="accent" onClick={phase.retry}>
            Ask again
          </Button>
          <Button onClick={props.onClose}>Close</Button>
        </>
      );
      break;
    case "failed":
      title = "Couldn't connect";
      body = <InfoBar severity="error">{phase.message}</InfoBar>;
      footer = (
        <>
          {phase.retry && (
            <Button variant="accent" onClick={phase.retry}>
              Try again
            </Button>
          )}
          <Button onClick={props.onClose}>Close</Button>
        </>
      );
      break;
  }

  return (
    <Dialog open onOpenChange={(o) => !o && props.onCancel()} title={title} footer={footer} width={phase.step === "choose" ? 580 : 540}>
      {body}
    </Dialog>
  );
}

/** Same six digits on both PCs; a mismatch means something else answered. */
function SecurityNumber({ value, other }: { value: string; other: string }) {
  if (!value) return null;
  return (
    <div className="flex items-center gap-3 rounded-[var(--radius-card)] border border-card-stroke bg-card px-4 py-3">
      <Ico icon={Shield01Icon} size={20} className="text-accent-text" />
      <div className="min-w-0 flex-1 text-caption text-fg-2">
        Security check: {other} shows the same number.
      </div>
      <span className="font-mono text-[18px] font-semibold tracking-wider tabular selectable">{value}</span>
    </div>
  );
}

/* ───────────────────────────── Choose direction ───────────────────────────── */

type Choice = "share" | "receive";

function recommend(me: Peer, peer: Peer): Choice {
  // The usual setup: the desktop's keyboard and mouse drive the laptop.
  if (me.device === "laptop" && peer.device === "desktop") return "receive";
  return "share";
}

function ChooseBody({ me, peer, status, legacy, choice, onChange: setChoice }: { me: Peer; peer: Peer; status: StatusSnapshot; legacy: boolean; choice: Choice; onChange: (c: Choice) => void }) {
  const rec = recommend(me, peer);
  return (
    <div className="space-y-3">
      <p className="mb-4 text-body text-fg-2">Which keyboard and mouse do you want to use?</p>
      <Option selected={choice === "share"} onSelect={() => setChoice("share")} recommended={rec === "share"} title="This PC's keyboard and mouse" description={`Control ${peer.name} from here. Move the pointer off the edge of this screen to cross over.`}>
        <MiniPair from={me} to={peer} />
      </Option>
      <Option selected={choice === "receive"} onSelect={() => setChoice("receive")} recommended={rec === "receive"} title={`${peer.name}'s keyboard and mouse`} description={`Control this PC from ${peer.name}. You'll confirm on ${peer.name}.`}>
        <MiniPair from={peer} to={me} />
      </Option>
      {legacy && (
        <InfoBar severity="warning" title="Update needed">
          {peer.name} runs an older FlowKVM. Update it there (Settings → Updates), then connect.
        </InfoBar>
      )}
      <RoleWarning status={status} becoming={choice === "share" ? "host" : "client"} />
    </div>
  );
}

function Option({ selected, onSelect, recommended, title, description, children }: { selected: boolean; onSelect: () => void; recommended: boolean; title: string; description: string; children: React.ReactNode }) {
  return (
    <button
      role="radio"
      aria-checked={selected}
      onClick={onSelect}
      className={cn(
        "flex w-full items-center gap-4 rounded-[var(--radius-card)] border p-4 text-left transition-colors",
        selected ? "border-accent-text/70 bg-accent-soft" : "border-card-stroke bg-card hover:bg-card-hover",
      )}
    >
      <span className={cn("flex h-5 w-5 shrink-0 items-center justify-center rounded-full border", selected ? "border-accent bg-accent" : "border-control-strong")}>
        {selected && <span className="h-2 w-2 rounded-full bg-on-accent" />}
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 text-body-strong">
          {title}
          {recommended && <span className="rounded-full bg-accent-soft px-2 text-caption font-medium text-accent-text">Recommended</span>}
        </div>
        <div className="mt-0.5 text-caption text-fg-2">{description}</div>
      </div>
      {children}
    </button>
  );
}

function MiniPair({ from, to }: { from: Peer; to: Peer }) {
  return (
    <div className="flex shrink-0 items-center gap-1.5 text-fg-3">
      <DeviceGlyph kind={from.device} size={38} active />
      <Ico icon={ArrowRight02Icon} size={14} />
      <DeviceGlyph kind={to.device} size={38} />
    </div>
  );
}

/** Warn when accepting will drop existing connections (role change). */
function RoleWarning({ status, becoming }: { status: StatusSnapshot; becoming: "host" | "client" }) {
  if (status.sessions.length === 0 || status.role === becoming) return null;
  const names = status.sessions.map((s) => s.name).join(", ");
  return (
    <InfoBar severity="warning">
      {status.role === "client" ? `This PC is controlled by ${names} right now. Continuing disconnects it.` : `This PC is sharing with ${names} right now. Continuing disconnects ${status.sessions.length > 1 ? "them" : "it"}.`}
    </InfoBar>
  );
}

/* ───────────────────────────── Visual pieces ───────────────────────────── */

function Pair({ me, peer, direction, waiting, connected }: { me: Peer; peer: Peer; direction: "out" | "in"; waiting?: boolean; connected?: boolean }) {
  // "out": this PC's keyboard drives the peer.
  const left = direction === "out" ? me : peer;
  const right = direction === "out" ? peer : me;
  return (
    <div className="flex items-end justify-center gap-4 rounded-[var(--radius-card)] bg-card px-4 pt-5 pb-3">
      <Machine peer={left} you={left.machine_id === me.machine_id} active />
      <div className="mb-10 flex w-28 flex-col items-center gap-1 text-accent-text">
        <Ico icon={KeyboardIcon} size={18} />
        <svg width="112" height="10" viewBox="0 0 112 10" className="overflow-visible">
          <line x1="2" y1="5" x2="104" y2="5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeDasharray={connected ? undefined : "4 8"} style={waiting ? { animation: "fk-dash 0.8s linear infinite" } : undefined} opacity={connected ? 1 : 0.8} />
          <path d="M102 1 L108 5 L102 9" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </div>
      <Machine peer={right} you={right.machine_id === me.machine_id} />
    </div>
  );
}

function Machine({ peer, you, active }: { peer: Peer; you: boolean; active?: boolean }) {
  return (
    <div className="flex w-32 flex-col items-center gap-1.5">
      <DeviceGlyph kind={peer.device} size={92} active={active} />
      <div className="max-w-full truncate text-caption font-semibold">{peer.name}</div>
      <div className="-mt-1 text-caption text-fg-3">{you ? "This PC" : peer.device === "laptop" ? "Laptop" : "Desktop"}</div>
    </div>
  );
}

function SuccessMark() {
  return (
    <svg width="32" height="32" viewBox="0 0 32 32" className="anim-pop shrink-0" aria-hidden>
      <circle cx="16" cy="16" r="15" fill="var(--accent)" />
      <path d="M9.5 16.5 L14 21 L22.5 11.5" fill="none" stroke="var(--on-accent)" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" strokeDasharray="30" style={{ animation: "fk-check 0.45s 0.15s ease-out both" }} />
    </svg>
  );
}

function me(s: StatusSnapshot | null): Peer {
  return { machine_id: s?.machine_id ?? "", name: s?.machine_name ?? "This PC", device: s?.device ?? "desktop" };
}
