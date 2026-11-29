// The connection flow. Users never pick "host" or "client": they pick which PC's keyboard and
// mouse to use, and the engine assigns roles. One dialog covers both directions and incoming
// invites from other PCs.
import { ArrowRight02Icon, Alert02Icon, KeyboardIcon } from "@hugeicons/core-free-icons";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { DeviceGlyph } from "@/components/DeviceGlyph";
import { Button, CodeDisplay, CodeInput, Dialog, Ico, InfoBar, ProgressRing } from "@/components/ui/fluent";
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
  | { step: "share"; peer: Peer; code: string; expiresAt: number; ttl: number }
  | { step: "requested"; peer: Peer }
  | { step: "allow"; peer: Peer }
  | { step: "enter"; peer: Peer; incoming: boolean; error?: string }
  | { step: "joining"; peer: Peer; code: string }
  | { step: "done"; peer: Peer; sharing: boolean }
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
  const [code, setCode] = useState("");
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const statusRef = useRef(status);
  statusRef.current = status;
  /** Invites this dialog already opened (so closing it does not reopen it). */
  const seenInvites = useRef(new Set<string>());

  const close = useCallback(() => {
    setPhase(null);
    setCode("");
    setWorking(false);
  }, []);

  const connect = useCallback((d: NearbyView) => {
    setCode("");
    setPhase({ step: "choose", peer: d, legacy: d.legacy, choice: recommend(me(statusRef.current), d) });
  }, []);

  // Incoming invites open the dialog by themselves.
  const invites = status?.invites;
  useEffect(() => {
    if (!invites?.length) return;
    const cur = phaseRef.current;
    for (const inv of invites) {
      const key = `${inv.machine_id}:${inv.nonce}`;
      if (seenInvites.current.has(key)) continue;
      // Answer to our own request: go straight to code entry.
      if (cur?.step === "requested" && inv.machine_id === cur.peer.machine_id && inv.kind === "offer") {
        seenInvites.current.add(key);
        setCode("");
        setPhase({ step: "enter", peer: cur.peer, incoming: false });
        return;
      }
      if (cur && cur.step !== "done" && cur.step !== "failed") continue; // busy; the invite waits
      seenInvites.current.add(key);
      setCode("");
      setPhase(openInvite(inv));
      return;
    }
  }, [invites]);

  // Watch the engine for the end of each step.
  useEngineEvent((ev) => {
    const cur = phaseRef.current;
    if (!cur) return;
    if (ev.type === "paired" && (cur.step === "share" || cur.step === "joining")) {
      setPhase({ step: "done", peer: cur.peer, sharing: cur.step === "share" });
      refresh();
    }
    // A code works once: after a wrong code both sides need a fresh one.
    if (ev.type === "error" && cur.step === "joining") {
      setCode("");
      setPhase({
        step: "failed",
        peer: cur.peer,
        message: `${friendly(ev.message)} Each code works once: on ${cur.peer.name}, click "Try again" to get a new code. This window will ask for it.`,
      });
    }
    if (ev.type === "error" && cur.step === "share") {
      setPhase({
        step: "failed",
        peer: cur.peer,
        message: `${cur.peer.name} entered a wrong code. Each code works once.`,
        retry: () => startShare(cur.peer),
      });
    }
  });

  // Expiry / cancellation from the other side.
  useEffect(() => {
    if (!status || !phase) return;
    if (phase.step === "share" && !status.pairing && Date.now() > phase.expiresAt - 1000) {
      setPhase({ step: "failed", peer: phase.peer, message: "The code expired before it was entered.", retry: () => startShare(phase.peer) });
    }
    if (phase.step === "requested" && !status.outgoing) {
      setPhase({ step: "failed", peer: phase.peer, message: `${phase.peer.name} didn't answer. Make sure FlowKVM is open there.`, retry: () => startRequest(phase.peer) });
    }
    // The other PC cancelled (or its invite expired) while we were asked.
    if ((phase.step === "allow" || phase.step === "enter") && !working && !status.invites.some((i) => i.machine_id === phase.peer.machine_id)) {
      setPhase({ step: "failed", peer: phase.peer, message: `${phase.peer.name} stopped connecting. Start again from either PC.` });
    }
    if (phase.step === "joining" && status.state === "connected" && status.sessions.some((s) => s.machine_id === phase.peer.machine_id)) {
      setPhase({ step: "done", peer: phase.peer, sharing: false });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status, phase]);

  const startShare = async (peer: Peer) => {
    setWorking(true);
    try {
      const p = await api.connectDevice(peer.machine_id, true);
      if (!p) throw new Error("no code returned");
      setPhase({ step: "share", peer, code: p.code, expiresAt: Date.now() + p.expires_in_secs * 1000, ttl: p.expires_in_secs });
      refresh();
    } catch (e) {
      setPhase({ step: "failed", peer, message: errorText(e) });
    } finally {
      setWorking(false);
    }
  };

  const startRequest = async (peer: Peer) => {
    setWorking(true);
    try {
      await api.connectDevice(peer.machine_id, false);
      setPhase({ step: "requested", peer });
      refresh();
    } catch (e) {
      setPhase({ step: "failed", peer, message: errorText(e) });
    } finally {
      setWorking(false);
    }
  };

  const submitCode = async (peer: Peer, value: string) => {
    if (value.length !== 8 || working) return;
    setWorking(true);
    try {
      await api.acceptInvite(peer.machine_id, value);
      setPhase({ step: "joining", peer, code: value });
      refresh();
    } catch (e) {
      setPhase({ step: "enter", peer, incoming: true, error: errorText(e) });
      setCode("");
    } finally {
      setWorking(false);
    }
  };

  const allow = async (peer: Peer) => {
    setWorking(true);
    try {
      const p = await api.acceptInvite(peer.machine_id, null);
      if (!p) throw new Error("no code returned");
      setPhase({ step: "share", peer, code: p.code, expiresAt: Date.now() + p.expires_in_secs * 1000, ttl: p.expires_in_secs });
      refresh();
    } catch (e) {
      setPhase({ step: "failed", peer, message: errorText(e) });
    } finally {
      setWorking(false);
    }
  };

  const cancel = async () => {
    const cur = phaseRef.current;
    close();
    if (!cur) return;
    try {
      if (cur.step === "share" || cur.step === "requested") await api.cancelConnect();
      if (cur.step === "allow" || (cur.step === "enter" && cur.incoming)) await api.declineInvite(cur.peer.machine_id);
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
          code={code}
          setCode={setCode}
          working={working}
          onCancel={cancel}
          onClose={close}
          onChoose={(c) => setPhase((p) => (p?.step === "choose" ? { ...p, choice: c } : p))}
          onShare={startShare}
          onRequest={startRequest}
          onSubmit={submitCode}
          onAllow={allow}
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
  const peer = { machine_id: inv.machine_id, name: inv.name, device: inv.device };
  return inv.kind === "offer" ? { step: "enter", peer, incoming: !inv.answers_ours } : { step: "allow", peer };
}

function friendly(msg: string) {
  const m = msg.replace(/^Pairing failed: /, "");
  return /wrong code/i.test(m) ? "That code was wrong." : m;
}

/* ───────────────────────────── Dialog content ───────────────────────────── */

function FlowDialog(props: {
  phase: Phase;
  status: StatusSnapshot;
  code: string;
  setCode: (c: string) => void;
  working: boolean;
  onCancel: () => void;
  onClose: () => void;
  onChoose: (c: Choice) => void;
  onShare: (p: Peer) => void;
  onRequest: (p: Peer) => void;
  onSubmit: (p: Peer, code: string) => void;
  onAllow: (p: Peer) => void;
  onArrange: () => void;
}) {
  const { phase, status, working } = props;
  const me: Peer = { machine_id: status.machine_id, name: status.machine_name, device: status.device };
  const p = phase.peer;
  let title: string;
  let body: React.ReactNode;
  let footer: React.ReactNode;

  switch (phase.step) {
    case "choose": {
      title = `Connect to ${p.name}`;
      body = <ChooseBody me={me} peer={p} status={status} legacy={phase.legacy} choice={phase.choice} onChange={props.onChoose} />;
      footer = (
        <>
          <Button
            variant="accent"
            disabled={working || phase.legacy}
            onClick={() => (phase.choice === "share" ? props.onShare(p) : props.onRequest(p))}
          >
            {working ? <ProgressRing size={16} /> : "Continue"}
          </Button>
          <Button onClick={props.onCancel}>Cancel</Button>
        </>
      );
      break;
    }
    case "share":
      title = `Enter this code on ${p.name}`;
      body = <ShareBody phase={phase} me={me} />;
      footer = <Button onClick={props.onCancel}>Cancel</Button>;
      break;
    case "requested":
      title = `Waiting for ${p.name}`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="in" waiting />
          <p className="text-body text-fg-2">
            A request appeared on <b className="text-fg">{p.name}</b>. Click <b className="text-fg">Allow</b> there, then enter the code it shows here.
          </p>
          <div className="flex items-center gap-3 text-body text-fg-2">
            <ProgressRing size={16} /> Waiting for an answer…
          </div>
        </div>
      );
      footer = <Button onClick={props.onCancel}>Cancel</Button>;
      break;
    case "allow":
      title = `${p.name} wants to connect`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="out" />
          <p className="text-body text-fg-2">
            <b className="text-fg">{p.name}</b> asks to use this PC's keyboard and mouse. If you allow it, you'll move the pointer off the edge of this screen to control {p.name}.
          </p>
          <RoleWarning status={status} becoming="host" />
        </div>
      );
      footer = (
        <>
          <Button variant="accent" disabled={working} onClick={() => props.onAllow(p)}>
            {working ? <ProgressRing size={16} /> : "Allow"}
          </Button>
          <Button onClick={props.onCancel}>Decline</Button>
        </>
      );
      break;
    case "enter":
      title = phase.incoming ? `Connect to ${p.name}?` : `Enter the code from ${p.name}`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="in" />
          <p className="text-body text-fg-2">
            {phase.incoming ? (
              <>
                <b className="text-fg">{p.name}</b> wants to share its keyboard and mouse with this PC. To accept, type the code shown on {p.name}.
              </>
            ) : (
              <>Type the code shown on {p.name}.</>
            )}
          </p>
          <CodeInput value={props.code} onChange={props.setCode} onComplete={(c) => props.onSubmit(p, c)} autoFocus error={!!phase.error} disabled={working} />
          {phase.error && <InfoBar severity="error">{phase.error}</InfoBar>}
          <RoleWarning status={status} becoming="client" />
        </div>
      );
      footer = (
        <>
          <Button variant="accent" disabled={working || props.code.length !== 8} onClick={() => props.onSubmit(p, props.code)}>
            {working ? <ProgressRing size={16} /> : "Connect"}
          </Button>
          <Button onClick={props.onCancel}>{phase.incoming ? "Decline" : "Cancel"}</Button>
        </>
      );
      break;
    case "joining":
      title = `Connecting to ${p.name}`;
      body = (
        <div className="space-y-5">
          <Pair me={me} peer={p} direction="in" waiting />
          <div className="flex items-center gap-3 text-body text-fg-2">
            <ProgressRing size={16} /> Checking the code and setting up an encrypted connection…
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

function ShareBody({ phase, me }: { phase: Extract<Phase, { step: "share" }>; me: Peer }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(id);
  }, []);
  const left = Math.max(0, Math.round((phase.expiresAt - now) / 1000));
  return (
    <div className="space-y-5">
      <Pair me={me} peer={phase.peer} direction="out" waiting />
      <p className="text-body text-fg-2">
        A prompt has appeared on <b className="text-fg">{phase.peer.name}</b>. Type this code there to connect.
      </p>
      <CodeDisplay code={phase.code} />
      <div className="flex items-center justify-center gap-2.5 text-caption text-fg-2">
        <ProgressRing size={16} value={left / phase.ttl} />
        <span className="tabular">
          Waiting for {phase.peer.name} · code valid for {Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}
        </span>
      </div>
      <p className="flex items-start gap-2 text-caption text-fg-3">
        <Ico icon={Alert02Icon} size={14} className="mt-0.5" />
        The code proves both PCs are yours. Never type it on a PC you don't recognise.
      </p>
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
