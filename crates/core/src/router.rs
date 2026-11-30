//! Host input router. Runs on the hook thread; decides for every captured event whether it is
//! handled locally (pass through) or forwarded to a client (suppressed locally).
//!
//! Platform independent: Windows specifics are behind [`RouterIo`], so the full switching
//! logic is unit tested without hooks.

use crate::hotkey::{Hotkey, Modifiers};
use flowkvm_diagnostics::{Counter, LatencyWindow};
use flowkvm_input_windows::{RawKey, RawMouse};
use flowkvm_protocol::{
    InputEvent, KeyCode, KeyEvent, Message, MouseButtonEvent, MouseMove, MouseWheel, MoveMode,
    StateSnapshot,
};
use flowkvm_screen_layout::{Layout, MachineIdx, Transition, WorldMove, HOST};
use flowkvm_state::{OwnershipTracker, LOCAL_OWNER};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const MAX_TARGETS: usize = 16;

/// Right after a switch, going straight back to the PC the pointer came from needs a
/// deliberate push: the small backward twitch of a mouse when the hand stops must not bounce
/// the pointer home.
const RETURN_GUARD: Duration = Duration::from_millis(300);
/// How far (pixels of motion toward home) that push must go within the guard time.
const RETURN_PUSH: i32 = 12;

/// What the router queues for a session writer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutMsg {
    Input(InputEvent),
    ReleaseAll,
    Snapshot(StateSnapshot),
    /// Caps/Num/Scroll lock state the client should match (sent on entry).
    LockState(u8),
}

impl OutMsg {
    pub fn to_message(&self) -> Message {
        match self {
            OutMsg::Input(e) => (*e).into(),
            OutMsg::ReleaseAll => Message::ReleaseAll,
            OutMsg::Snapshot(s) => Message::StateSnapshot(*s),
            OutMsg::LockState(b) => Message::LockState(*b),
        }
    }
}

/// Queue item with its capture timestamp (for capture→send latency).
#[derive(Debug, Clone, Copy)]
pub struct Outgoing {
    pub msg: OutMsg,
    pub captured: Instant,
}

pub type TargetTx = mpsc::Sender<Outgoing>;

/// Bounded capacity of each session's outgoing queue.
pub const SESSION_QUEUE: usize = 4096;

pub trait RouterIo {
    fn set_cursor(&mut self, x: i32, y: i32);
    fn now(&self) -> Instant {
        Instant::now()
    }
    /// Current Caps/Num/Scroll lock state ([`flowkvm_protocol::keys::lock`] bits), if the
    /// platform can read it reliably.
    fn lock_state(&self) -> Option<u8> {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RouterOptions {
    pub sharing_enabled: bool,
    pub switch_cooldown: Duration,
    pub lock_while_button_held: bool,
    pub mouse_mode: MoveMode,
    pub hotkey: Hotkey,
}

pub enum RouterCommand {
    SetLayout(Layout),
    /// `generation` identifies the session (its id) so a stale TargetDown cannot remove a newer one.
    TargetUp {
        idx: MachineIdx,
        generation: u64,
        tx: TargetTx,
    },
    TargetDown {
        idx: MachineIdx,
        generation: u64,
    },
    ForceLocal,
    EmergencyRelease,
    SetOptions(RouterOptions),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchReason {
    Edge,
    Emergency,
    TargetLost,
    QueueOverflow,
    SharingDisabled,
    Requested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterEvent {
    Switched {
        from: MachineIdx,
        to: MachineIdx,
        reason: SwitchReason,
        /// Where the pointer is now, in the new owner's local coordinates.
        at: (i32, i32),
    },
}

/// Counters shared with the engine/UI.
pub struct RouterShared {
    pub owner: AtomicU8,
    pub sharing: AtomicBool,
    pub switches: Counter,
    pub emergencies: Counter,
    pub overflow_aborts: Counter,
    pub dropped_moves: Counter,
    pub forwarded: Counter,
    /// Router decision time per event (hook callback work), µs.
    pub route_latency: LatencyWindow,
}

impl Default for RouterShared {
    fn default() -> Self {
        Self {
            owner: AtomicU8::new(LOCAL_OWNER),
            sharing: AtomicBool::new(true),
            switches: Counter::new(),
            emergencies: Counter::new(),
            overflow_aborts: Counter::new(),
            dropped_moves: Counter::new(),
            forwarded: Counter::new(),
            route_latency: LatencyWindow::new(4096),
        }
    }
}

pub struct Router<IO: RouterIo> {
    io: IO,
    layout: Layout,
    targets: Vec<Option<(u64, TargetTx)>>,
    owner: MachineIdx,
    remote_pos: (i32, i32),
    /// The remote cursor in world coordinates (what motion is applied to).
    remote_world: (i32, i32),
    park: (i32, i32),
    last_local: (i32, i32),
    last_switch: Option<Instant>,
    /// The PC the pointer came from at the last switch, and motion pushed back toward it.
    came_from: MachineIdx,
    push_back: i32,
    last_snapshot: Instant,
    ownership: OwnershipTracker,
    mods: Modifiers,
    opts: RouterOptions,
    shared: Arc<RouterShared>,
    events: Option<mpsc::UnboundedSender<RouterEvent>>,
}

impl<IO: RouterIo> Router<IO> {
    pub fn new(
        io: IO,
        layout: Layout,
        opts: RouterOptions,
        shared: Arc<RouterShared>,
        events: Option<mpsc::UnboundedSender<RouterEvent>>,
    ) -> Self {
        let now = io.now();
        shared.sharing.store(opts.sharing_enabled, Relaxed);
        Self {
            io,
            layout,
            targets: (0..MAX_TARGETS).map(|_| None).collect(),
            owner: LOCAL_OWNER,
            remote_pos: (0, 0),
            remote_world: (0, 0),
            park: (0, 0),
            last_local: (0, 0),
            last_switch: None,
            came_from: LOCAL_OWNER,
            push_back: 0,
            last_snapshot: now,
            ownership: OwnershipTracker::new(),
            mods: Modifiers::default(),
            opts,
            shared,
            events,
        }
    }

    pub fn owner(&self) -> MachineIdx {
        self.owner
    }

    pub fn remote_pos(&self) -> (i32, i32) {
        self.remote_pos
    }

    pub fn io(&self) -> &IO {
        &self.io
    }

    fn alive(&self, idx: MachineIdx) -> bool {
        self.targets
            .get(idx as usize)
            .and_then(|t| t.as_ref())
            .is_some_and(|(_, t)| !t.is_closed())
    }

    fn send(&mut self, idx: MachineIdx, msg: OutMsg, captured: Instant) -> bool {
        let Some(Some((_, tx))) = self.targets.get(idx as usize) else {
            return false;
        };
        match tx.try_send(Outgoing { msg, captured }) {
            Ok(()) => {
                self.shared.forwarded.inc();
                true
            }
            Err(_) => false,
        }
    }

    fn in_cooldown(&self, now: Instant) -> bool {
        self.last_switch
            .is_some_and(|t| now.duration_since(t) < self.opts.switch_cooldown)
    }

    /// A transition back to the PC the pointer just left: allowed once the push is deliberate.
    fn guard_return(&mut self, to: MachineIdx, now: Instant, push: i32) -> bool {
        let fresh = self
            .last_switch
            .is_some_and(|t| now.duration_since(t) < RETURN_GUARD);
        if !fresh || to != self.came_from {
            return true;
        }
        self.push_back = self.push_back.saturating_add(push.abs());
        self.push_back >= RETURN_PUSH
    }

    fn notify(&mut self, from: MachineIdx, to: MachineIdx, reason: SwitchReason) {
        self.came_from = from;
        self.push_back = 0;
        self.shared.owner.store(to, Relaxed);
        self.shared.switches.inc();
        if let Some(tx) = &self.events {
            let at = if to == LOCAL_OWNER {
                self.last_local
            } else {
                self.remote_pos
            };
            let _ = tx.send(RouterEvent::Switched {
                from,
                to,
                reason,
                at,
            });
        }
    }

    fn enter_remote(&mut self, t: Transition, now: Instant) {
        let from = self.owner;
        if from == LOCAL_OWNER {
            self.park = self.layout.primary_center(HOST).unwrap_or(self.last_local);
            self.io.set_cursor(self.park.0, self.park.1);
        }
        self.owner = t.to_machine;
        self.remote_pos = (t.x, t.y);
        self.remote_world = (t.wx, t.wy);
        self.last_switch = Some(now);
        // Entry position is always absolute so the client cursor lands exactly on the edge.
        let ok = self.send(
            t.to_machine,
            OutMsg::Input(InputEvent::Move(MouseMove {
                mode: MoveMode::Absolute,
                x: t.x,
                y: t.y,
            })),
            now,
        );
        if !ok {
            self.shared.dropped_moves.inc();
        }
        // Typing continues with the same Caps/Num Lock as on this PC.
        if let Some(bits) = self.io.lock_state() {
            let _ = self.send(t.to_machine, OutMsg::LockState(bits), now);
        }
        self.notify(from, t.to_machine, SwitchReason::Edge);
    }

    fn leave_to_local(&mut self, x: i32, y: i32, now: Instant, reason: SwitchReason) {
        let from = self.owner;
        if from == LOCAL_OWNER {
            return;
        }
        self.io.set_cursor(x, y);
        self.last_local = (x, y);
        self.owner = LOCAL_OWNER;
        self.last_switch = Some(now);
        // Let the client reconcile immediately with what it should still be holding.
        let snap = self.ownership.snapshot_for(from);
        let _ = self.send(from, OutMsg::Snapshot(snap), now);
        self.notify(from, LOCAL_OWNER, reason);
    }

    /// Return control to the host immediately and release everything the previous owner held.
    pub fn force_local(&mut self, reason: SwitchReason) {
        let now = self.io.now();
        let prev = self.owner;
        if prev != LOCAL_OWNER {
            let _ = self.send(prev, OutMsg::ReleaseAll, now);
            self.ownership.clear_owner(prev);
            self.owner = LOCAL_OWNER;
            self.last_switch = Some(now);
            let (x, y) = self.last_local;
            self.io.set_cursor(x, y);
            if reason == SwitchReason::QueueOverflow {
                self.shared.overflow_aborts.inc();
            }
            self.notify(prev, LOCAL_OWNER, reason);
        }
    }

    /// Emergency: local control plus release-all on every client that holds anything.
    pub fn emergency(&mut self) {
        self.shared.emergencies.inc();
        self.force_local(SwitchReason::Emergency);
        let now = self.io.now();
        for idx in 1..MAX_TARGETS as u8 {
            if self.alive(idx) {
                let _ = self.send(idx, OutMsg::ReleaseAll, now);
            }
            self.ownership.clear_owner(idx);
        }
    }

    /// Self-heal: if the owning session died without telling us, never keep swallowing input.
    #[inline]
    fn check_owner_alive(&mut self) {
        if self.owner != LOCAL_OWNER && !self.alive(self.owner) {
            self.force_local(SwitchReason::TargetLost);
        }
    }

    pub fn on_mouse(&mut self, ev: RawMouse) -> bool {
        let now = self.io.now();
        self.check_owner_alive();
        let r = match ev {
            RawMouse::Move { x, y } => self.on_move(x, y, now),
            RawMouse::Button { button, down, .. } => {
                let b = MouseButtonEvent { button, down };
                let to = self.ownership.route_button(&b, self.owner);
                if to == LOCAL_OWNER {
                    false
                } else {
                    if self.alive(to) && !self.send(to, OutMsg::Input(InputEvent::Button(b)), now) {
                        self.force_local(SwitchReason::QueueOverflow);
                    }
                    true
                }
            }
            RawMouse::Wheel { axis, delta, .. } => {
                if self.owner == LOCAL_OWNER {
                    false
                } else {
                    let owner = self.owner;
                    if !self.send(
                        owner,
                        OutMsg::Input(InputEvent::Wheel(MouseWheel {
                            axis,
                            delta,
                            continuous: false,
                        })),
                        now,
                    ) {
                        self.shared.dropped_moves.inc();
                    }
                    true
                }
            }
        };
        self.shared
            .route_latency
            .record(self.io.now().duration_since(now));
        r
    }

    fn on_move(&mut self, x: i32, y: i32, now: Instant) -> bool {
        let button_lock = self.opts.lock_while_button_held && self.ownership.any_button_held();
        if self.owner == LOCAL_OWNER {
            let prev = self.last_local;
            self.last_local = (x, y);
            if !self.opts.sharing_enabled || button_lock || self.in_cooldown(now) {
                return false;
            }
            if let Some(t) = self.layout.local_edge_transition(HOST, prev, (x, y)) {
                let push = (x - prev.0).abs() + (y - prev.1).abs();
                if !self.guard_return(t.to_machine, now, push.max(1)) {
                    return false;
                }
                if self.alive(t.to_machine) {
                    self.enter_remote(t, now);
                    return true;
                }
            }
            return false;
        }

        let (dx, dy) = (x - self.park.0, y - self.park.1);
        if dx == 0 && dy == 0 {
            return true;
        }
        match self
            .layout
            .move_remote_world(self.owner, self.remote_world, (dx, dy))
        {
            WorldMove::Moved {
                x: nx,
                y: ny,
                wx,
                wy,
            } => {
                self.remote_world = (wx, wy);
                if (nx, ny) == self.remote_pos && self.opts.mouse_mode == MoveMode::Absolute {
                    return true; // pinned against a wall, or a sub-pixel step: nothing to send
                }
                self.remote_pos = (nx, ny);
                let mv = match self.opts.mouse_mode {
                    MoveMode::Absolute => MouseMove {
                        mode: MoveMode::Absolute,
                        x: nx,
                        y: ny,
                    },
                    MoveMode::Relative => MouseMove {
                        mode: MoveMode::Relative,
                        x: dx,
                        y: dy,
                    },
                };
                let owner = self.owner;
                if !self.send(owner, OutMsg::Input(InputEvent::Move(mv)), now) {
                    // Absolute positions are self-correcting: the next move carries the truth.
                    self.shared.dropped_moves.inc();
                }
            }
            WorldMove::Transition(t) => {
                if button_lock || self.in_cooldown(now) {
                    return true;
                }
                if !self.guard_return(t.to_machine, now, dx.abs() + dy.abs()) {
                    return true; // stays on this PC, against the edge
                }
                if t.to_machine == HOST {
                    self.leave_to_local(t.x, t.y, now, SwitchReason::Edge);
                } else if self.alive(t.to_machine) {
                    let from = self.owner;
                    let snap = self.ownership.snapshot_for(from);
                    let _ = self.send(from, OutMsg::Snapshot(snap), now);
                    self.enter_remote(t, now);
                }
            }
        }
        true
    }

    /// A key from a Windows low-level hook.
    pub fn on_win_key(&mut self, ev: RawKey) -> bool {
        match flowkvm_protocol::keys::windows::to_hid(ev.vk, ev.scan, ev.extended) {
            Some(code) => self.on_key(code, ev.up),
            None => self.on_unmapped_key(),
        }
    }

    /// A key the platform can't express as a HID code (e.g. the fake Left Ctrl Windows sends
    /// before AltGr). It is never forwarded; it is swallowed while another PC has control.
    pub fn on_unmapped_key(&mut self) -> bool {
        self.check_owner_alive();
        self.owner != LOCAL_OWNER
    }

    /// A physical key transition. Returns `true` to suppress it locally.
    pub fn on_key(&mut self, code: KeyCode, up: bool) -> bool {
        let now = self.io.now();
        self.check_owner_alive();
        self.mods.update(code, !up);
        if !up && self.mods.matches(&self.opts.hotkey, code) {
            self.emergency();
            return true;
        }
        let k = KeyEvent {
            code,
            up,
            repeat: !up && self.ownership.is_held(code),
        };
        let to = self.ownership.route_key(&k, self.owner);
        let r = if to == LOCAL_OWNER {
            false
        } else {
            if self.alive(to) && !self.send(to, OutMsg::Input(InputEvent::Key(k)), now) {
                self.force_local(SwitchReason::QueueOverflow);
            }
            true
        };
        self.shared
            .route_latency
            .record(self.io.now().duration_since(now));
        r
    }

    /// Periodic housekeeping (~100 ms): authoritative state snapshots once per second.
    pub fn on_tick(&mut self) {
        self.check_owner_alive();
        let now = self.io.now();
        if now.duration_since(self.last_snapshot) < Duration::from_secs(1) {
            return;
        }
        self.last_snapshot = now;
        for idx in 1..MAX_TARGETS as u8 {
            if self.alive(idx) && (self.owner == idx || self.ownership.owns_anything(idx)) {
                let snap = self.ownership.snapshot_for(idx);
                let _ = self.send(idx, OutMsg::Snapshot(snap), now);
            }
        }
    }

    pub fn handle(&mut self, cmd: RouterCommand) {
        match cmd {
            RouterCommand::SetLayout(l) => {
                self.layout = l;
                if self.owner != LOCAL_OWNER {
                    if self
                        .layout
                        .machine(self.owner)
                        .is_none_or(|m| m.monitors.is_empty())
                    {
                        self.force_local(SwitchReason::TargetLost);
                    } else {
                        self.remote_pos = self.layout.clamp_to_machine(
                            self.owner,
                            self.remote_pos.0,
                            self.remote_pos.1,
                        );
                        if let Some(w) = self.layout.world_of_local(
                            self.owner,
                            self.remote_pos.0,
                            self.remote_pos.1,
                        ) {
                            self.remote_world = w;
                        }
                        if let Some(p) = self.layout.primary_center(HOST) {
                            self.park = p;
                            self.io.set_cursor(p.0, p.1);
                        }
                    }
                }
            }
            RouterCommand::TargetUp {
                idx,
                generation,
                tx,
            } => {
                if let Some(slot) = self.targets.get_mut(idx as usize) {
                    *slot = Some((generation, tx));
                    // A fresh session starts clean on the client; forget stale ownership.
                    self.ownership.clear_owner(idx);
                }
            }
            RouterCommand::TargetDown { idx, generation } => {
                let current = self
                    .targets
                    .get(idx as usize)
                    .and_then(|t| t.as_ref())
                    .is_some_and(|(g, _)| *g == generation);
                if !current {
                    return; // a newer session already replaced this one
                }
                if self.owner == idx {
                    self.force_local(SwitchReason::TargetLost);
                }
                self.targets[idx as usize] = None;
                self.ownership.clear_owner(idx);
            }
            RouterCommand::ForceLocal => self.force_local(SwitchReason::Requested),
            RouterCommand::EmergencyRelease => self.emergency(),
            RouterCommand::SetOptions(o) => {
                self.opts = o;
                self.shared.sharing.store(o.sharing_enabled, Relaxed);
                if !o.sharing_enabled {
                    self.force_local(SwitchReason::SharingDisabled);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
