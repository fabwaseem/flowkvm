//! Host input router. Runs on the hook thread; decides for every captured event whether it is
//! handled locally (pass through) or forwarded to a client (suppressed locally).
//!
//! Platform independent: Windows specifics are behind [`RouterIo`], so the full switching
//! logic is unit tested without hooks.

use crate::hotkey::{digit_of, Hotkey, ModKey, Modifiers};
use flowkvm_diagnostics::{Counter, LatencyWindow};
use flowkvm_input_windows::{RawKey, RawMouse};
use flowkvm_protocol::{
    InputEvent, KeyCode, KeyEvent, Message, MouseButtonEvent, MouseMove, MouseWheel, MoveMode,
    StateSnapshot,
};
use flowkvm_screen_layout::{Layout, MachineIdx, Side, Transition, WorldMove, HOST};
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
/// Pushes against an edge closer together than this count as one push (edge rules).
const EDGE_GAP: Duration = Duration::from_millis(250);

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
    /// Modifiers that, with 1-9, jump straight to a PC: `Ctrl+Alt` makes Ctrl+Alt+1 the
    /// leftmost PC of the arrangement, Ctrl+Alt+2 the next one, and so on. `None`: off.
    pub jump_modifiers: Option<Hotkey>,
    /// Turns "Stay on this PC" on and off. `None`: no hotkey.
    pub stay_hotkey: Option<Hotkey>,
    /// Turns "Type on all PCs" on and off. `None`: no hotkey.
    pub broadcast_hotkey: Option<Hotkey>,
    /// Tapping Ctrl on its own, or shaking the mouse, shows where the pointer is.
    pub find_pointer: bool,
    /// What pushing into each screen corner does: top left, top right, bottom left, bottom
    /// right.
    pub hot_corners: [CornerAction; 4],
    /// Near a screen edge that leads to another PC, show that PC's name there.
    pub edge_hint: bool,
}

/// How close to an edge (pixels) its PC's name shows, and how far along the edge the pointer
/// moves before the label follows.
const HINT_NEAR: i32 = 48;
const HINT_STEP: i32 = 24;

/// The name of the PC across an edge, shown near the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeHint {
    pub to: MachineIdx,
    pub side: Side,
    /// The point on the edge next to the pointer (this PC's coordinates).
    pub at: (i32, i32),
}

/// What pushing into a screen corner does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerAction {
    #[default]
    None,
    /// Go to the next PC (left to right as arranged, then back to the first).
    NextPc,
    /// Turn "Stay on this PC" on or off.
    Stay,
    /// Lock this PC (the others follow with "Lock together").
    Lock,
}

impl CornerAction {
    pub fn parse(s: &str) -> Self {
        match s {
            "next_pc" => Self::NextPc,
            "stay" => Self::Stay,
            "lock" => Self::Lock,
            _ => Self::None,
        }
    }
}

/// Pushing this far into a corner (pixels of mouse travel) sets it off.
const CORNER_PUSH: i32 = 90;

/// What it takes to cross an edge onto a PC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeRule {
    /// Cross as soon as the pointer reaches the edge.
    Instant,
    /// Keep pushing against the edge for this many pixels.
    Push(i32),
    /// Rest against the edge for this long.
    Dwell(Duration),
    /// Hold this key while reaching the edge.
    Modifier(ModKey),
}

/// Settings for one PC: how to cross onto it and how the pointer and wheel behave there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PcRule {
    pub edge: EdgeRule,
    /// Pointer speed multiplier on that PC (1 = unchanged).
    pub pointer_speed: f32,
    /// Scroll speed multiplier on that PC (1 = unchanged).
    pub scroll_speed: f32,
    pub invert_scroll: bool,
    /// Keys typed as other keys on that PC.
    pub key_map: KeyMap,
}

/// Up to [`KeyMap::MAX`] key mappings for one PC (fixed size, so rules stay `Copy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyMap {
    pairs: [(KeyCode, KeyCode); KeyMap::MAX],
    len: u8,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self {
            pairs: [(KeyCode::kb(0), KeyCode::kb(0)); Self::MAX],
            len: 0,
        }
    }
}

impl KeyMap {
    pub const MAX: usize = 16;

    pub fn from_pairs(pairs: impl IntoIterator<Item = (KeyCode, KeyCode)>) -> Self {
        let mut m = Self::default();
        for (from, to) in pairs.into_iter().take(Self::MAX) {
            m.pairs[m.len as usize] = (from, to);
            m.len += 1;
        }
        m
    }

    /// The key `code` types on that PC.
    pub fn map(&self, code: KeyCode) -> KeyCode {
        self.pairs[..self.len as usize]
            .iter()
            .find(|(from, _)| *from == code)
            .map_or(code, |(_, to)| *to)
    }
}

impl Default for PcRule {
    fn default() -> Self {
        Self {
            edge: EdgeRule::Instant,
            pointer_speed: 1.0,
            scroll_speed: 1.0,
            invert_scroll: false,
            key_map: KeyMap::default(),
        }
    }
}

/// Rules per machine index; index 0 (this PC) is the rule for coming back here.
pub type PcRules = [PcRule; MAX_TARGETS];

/// A crossing held back by an edge rule.
#[derive(Debug, Clone, Copy)]
struct EdgeWait {
    t: Transition,
    since: Instant,
    last: Instant,
    push: i32,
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
    /// Another keyboard and mouse took over this PC (two-way control): give the pointer back
    /// to this PC without moving it.
    Yield,
    EmergencyRelease,
    SetOptions(RouterOptions),
    SetRules(Box<PcRules>),
    /// Move the pointer straight to a machine (center of its main screen).
    JumpTo(MachineIdx),
    /// Turn "Type on all PCs" on or off (off releases the keys it typed elsewhere).
    SetBroadcast(bool),
    /// Show where the pointer is now (the phone remote's laser pointer).
    FindPointer,
    /// Input from somewhere other than this PC's keyboard and mouse (the phone remote),
    /// handled as if it came from them: it goes to the PC that has the pointer.
    Synthetic(InputEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchReason {
    Edge,
    Emergency,
    TargetLost,
    QueueOverflow,
    SharingDisabled,
    Requested,
    /// A PC-switch hotkey or the PC switcher.
    Jump,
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
    /// "Stay on this PC" was turned on or off with its hotkey.
    StayChanged(bool),
    /// "Type on all PCs" was turned on or off with its hotkey.
    BroadcastChanged(bool),
    /// Something is being dragged (a button is held) against an edge that leads to PC `to`:
    /// the app offers a drop zone there that sends the dragged files to it.
    DragAtEdge { to: MachineIdx, at: (i32, i32) },
    /// Ctrl was tapped on its own or the mouse was shaken: show where the pointer is, on PC
    /// `on` (at `at` in its coordinates when it is this PC).
    FindPointer { on: MachineIdx, at: (i32, i32) },
    /// A screen corner set to "Lock" was pushed into.
    LockFromCorner,
    /// The pointer came near an edge that leads to another PC (show its name there), or
    /// moved away (None).
    EdgeHint(Option<EdgeHint>),
}

/// Tapping Ctrl on its own or shaking the mouse asks "where is my pointer?".
#[derive(Debug, Default)]
struct Finder {
    /// Ctrl went down with nothing else held, at this time.
    ctrl_down: Option<Instant>,
    /// Shake: the direction the mouse is going (-1, 0, 1), how far it went that way, when it
    /// last turned, and how many quick turns in a row.
    dir: i8,
    run: i32,
    turned: Option<Instant>,
    turns: u8,
    last_shown: Option<Instant>,
}

const CTRL_TAP: Duration = Duration::from_millis(400);
/// A shake: this many turns, each after at least SHAKE_RUN pixels, less than SHAKE_GAP apart.
const SHAKE_TURNS: u8 = 4;
const SHAKE_RUN: i32 = 40;
const SHAKE_GAP: Duration = Duration::from_millis(220);
/// Not shown again sooner than this.
const FIND_COOLDOWN: Duration = Duration::from_millis(900);

impl Finder {
    /// A key went down or up; true when it completes a Ctrl tap.
    fn key(&mut self, code: KeyCode, up: bool, mods_held: bool, now: Instant) -> bool {
        use flowkvm_protocol::keys::hid;
        let ctrl = code == hid::LEFT_CTRL || code == hid::RIGHT_CTRL;
        if !ctrl {
            self.ctrl_down = None;
            return false;
        }
        if !up {
            // Held down (key repeat) keeps the first time; with other modifiers it's a shortcut.
            if self.ctrl_down.is_none() && !mods_held {
                self.ctrl_down = Some(now);
            }
            return false;
        }
        self.ctrl_down
            .take()
            .is_some_and(|t| now.duration_since(t) <= CTRL_TAP)
    }

    /// Horizontal motion; true when it completes a shake.
    fn motion(&mut self, dx: i32, now: Instant) -> bool {
        if dx == 0 {
            return false;
        }
        let d = dx.signum() as i8;
        if d == self.dir {
            self.run = self.run.saturating_add(dx.abs());
            return false;
        }
        let fast = self
            .turned
            .is_some_and(|t| now.duration_since(t) <= SHAKE_GAP);
        if self.run >= SHAKE_RUN && (fast || self.turns == 0) {
            self.turns += 1;
        } else {
            self.turns = 0;
        }
        self.dir = d;
        self.run = dx.abs();
        self.turned = Some(now);
        if self.turns >= SHAKE_TURNS {
            self.turns = 0;
            return true;
        }
        false
    }

    /// Show it now, unless it was just shown.
    fn show(&mut self, now: Instant) -> bool {
        if self
            .last_shown
            .is_some_and(|t| now.duration_since(t) < FIND_COOLDOWN)
        {
            return false;
        }
        self.last_shown = Some(now);
        true
    }
}

/// Counters shared with the engine/UI.
pub struct RouterShared {
    pub owner: AtomicU8,
    pub sharing: AtomicBool,
    /// "Stay on this PC": edges don't switch PCs (hotkeys still do).
    pub stay: AtomicBool,
    /// "Type on all PCs": every key goes to this PC and every connected PC.
    pub broadcast: AtomicBool,
    /// Set while a full-screen app is in front on this PC (when that option is on): the
    /// pointer doesn't leave this PC through an edge.
    pub auto_stay: AtomicBool,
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
            stay: AtomicBool::new(false),
            broadcast: AtomicBool::new(false),
            auto_stay: AtomicBool::new(false),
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
    rules: Box<PcRules>,
    edge_wait: Option<EdgeWait>,
    /// Sub-pixel motion left over from pointer-speed scaling.
    frac: (f32, f32),
    /// A hotkey's key that was swallowed: its release is swallowed too.
    swallowed: Option<KeyCode>,
    /// DragAtEdge was sent for the button press in progress.
    drag_told: bool,
    finder: Finder,
    /// The corner the pointer is pushing into (0 top left … 3 bottom right), how far, and
    /// whether it already went off.
    corner: Option<(usize, i32, bool)>,
    hint: Option<EdgeHint>,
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
            rules: Box::new([PcRule::default(); MAX_TARGETS]),
            edge_wait: None,
            frac: (0.0, 0.0),
            swallowed: None,
            drag_told: false,
            finder: Finder::default(),
            corner: None,
            hint: None,
            shared,
            events,
        }
    }

    fn rule(&self, m: MachineIdx) -> PcRule {
        self.rules.get(m as usize).copied().unwrap_or_default()
    }

    /// Whether an edge rule lets this crossing happen now (otherwise it is remembered, and a
    /// dwell rule may complete it on a tick).
    fn edge_allows(&mut self, t: Transition, now: Instant, push: i32) -> bool {
        let rule = self.rule(t.to_machine).edge;
        let ok = match rule {
            EdgeRule::Instant => true,
            EdgeRule::Modifier(k) => self.mods.held(k),
            EdgeRule::Push(_) | EdgeRule::Dwell(_) => {
                let w = match self.edge_wait {
                    Some(mut w)
                        if w.t.to_machine == t.to_machine
                            && now.duration_since(w.last) <= EDGE_GAP =>
                    {
                        w.t = t;
                        w.last = now;
                        w.push = w.push.saturating_add(push.abs());
                        w
                    }
                    _ => EdgeWait {
                        t,
                        since: now,
                        last: now,
                        push: push.abs(),
                    },
                };
                self.edge_wait = Some(w);
                match rule {
                    EdgeRule::Push(px) => w.push >= px,
                    EdgeRule::Dwell(d) => now.duration_since(w.since) >= d,
                    _ => unreachable!(),
                }
            }
        };
        if ok {
            self.edge_wait = None;
        }
        ok
    }

    fn staying(&self) -> bool {
        self.shared.stay.load(Relaxed)
    }

    /// Move control to machine `t.to_machine` at the transition's point.
    fn cross(&mut self, t: Transition, now: Instant, reason: SwitchReason) {
        self.edge_wait = None;
        if t.to_machine == self.owner {
            return;
        }
        if t.to_machine == HOST {
            self.leave_to_local(t.x, t.y, now, reason);
        } else if self.alive(t.to_machine) {
            if self.owner != LOCAL_OWNER {
                let from = self.owner;
                let snap = self.ownership.snapshot_for(from);
                let _ = self.send(from, OutMsg::Snapshot(snap), now);
            }
            self.enter_remote(t, now, reason);
        }
    }

    /// Jump straight to a machine (hotkey or switcher).
    pub fn jump_to(&mut self, m: MachineIdx) {
        if !self.opts.sharing_enabled && m != HOST {
            return;
        }
        let now = self.io.now();
        if let Some(t) = self.layout.jump_target(m) {
            self.cross(t, now, SwitchReason::Jump);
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

    fn enter_remote(&mut self, t: Transition, now: Instant, reason: SwitchReason) {
        let from = self.owner;
        if self.hint.take().is_some() {
            if let Some(tx) = &self.events {
                let _ = tx.send(RouterEvent::EdgeHint(None));
            }
        }
        if from == LOCAL_OWNER {
            self.park = self.layout.primary_center(HOST).unwrap_or(self.last_local);
            self.io.set_cursor(self.park.0, self.park.1);
        }
        self.owner = t.to_machine;
        self.frac = (0.0, 0.0);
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
        self.notify(from, t.to_machine, reason);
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
        self.go_local(reason, true);
    }

    fn go_local(&mut self, reason: SwitchReason, warp: bool) {
        let now = self.io.now();
        let prev = self.owner;
        if prev != LOCAL_OWNER {
            let _ = self.send(prev, OutMsg::ReleaseAll, now);
            self.ownership.clear_owner(prev);
            self.owner = LOCAL_OWNER;
            self.last_switch = Some(now);
            if warp {
                let (x, y) = self.last_local;
                self.io.set_cursor(x, y);
            }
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
                self.finder.ctrl_down = None;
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
                self.finder.ctrl_down = None; // Ctrl + wheel is zooming, not a tap
                if self.owner == LOCAL_OWNER {
                    false
                } else {
                    let owner = self.owner;
                    let rule = self.rule(owner);
                    let mut delta = (delta as f32 * rule.scroll_speed).round() as i32;
                    if rule.invert_scroll {
                        delta = -delta;
                    }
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

    /// Show where the pointer is: here, or on the PC that has it.
    fn find_pointer(&mut self, now: Instant) {
        if !self.finder.show(now) {
            return;
        }
        let at = if self.owner == LOCAL_OWNER {
            self.last_local
        } else {
            self.remote_pos
        };
        if let Some(tx) = &self.events {
            let _ = tx.send(RouterEvent::FindPointer { on: self.owner, at });
        }
    }

    /// Hot corners: `pos` is where the pointer is on PC `on` (its own coordinates) and
    /// (dx, dy) the mouse's motion.
    fn corner_push(&mut self, on: MachineIdx, pos: (i32, i32), dx: i32, dy: i32) {
        if self
            .opts
            .hot_corners
            .iter()
            .all(|a| *a == CornerAction::None)
        {
            return;
        }
        // An outer corner of the screen it is on: no other screen of that PC continues
        // past it on either side.
        let Some(b) = self
            .layout
            .monitor_at(on, pos.0, pos.1)
            .and_then(|i| self.layout.machine(on)?.monitors.get(i))
            .map(|m| m.rect)
        else {
            self.corner = None;
            return;
        };
        let open = |x: i32, y: i32| self.layout.monitor_at(on, x, y).is_none();
        let left = pos.0 <= b.x && open(b.x - 1, pos.1);
        let right = pos.0 >= b.right() - 1 && open(b.right(), pos.1);
        let top = pos.1 <= b.y && open(pos.0, b.y - 1);
        let bottom = pos.1 >= b.bottom() - 1 && open(pos.0, b.bottom());
        let which = match (left, right, top, bottom) {
            (true, _, true, _) => Some(0),
            (_, true, true, _) => Some(1),
            (true, _, _, true) => Some(2),
            (_, true, _, true) => Some(3),
            _ => None,
        };
        let Some(c) = which.filter(|c| self.opts.hot_corners[*c] != CornerAction::None) else {
            self.corner = None;
            return;
        };
        let out_x = if left { -dx } else { dx };
        let out_y = if top { -dy } else { dy };
        let push = out_x.max(0) + out_y.max(0);
        // Only pushing on once it is there counts (not the move that reached the corner).
        let (total, fired) = match self.corner {
            Some((k, t, f)) if k == c => (t.saturating_add(push), f),
            _ => (0, false),
        };
        self.corner = Some((c, total, fired || total >= CORNER_PUSH));
        if fired || total < CORNER_PUSH {
            return;
        }
        match self.opts.hot_corners[c] {
            CornerAction::NextPc => {
                let alive: Vec<MachineIdx> = self
                    .layout
                    .order_left_to_right()
                    .into_iter()
                    .filter(|m| *m == HOST || self.alive(*m))
                    .collect();
                if let Some(i) = alive.iter().position(|m| *m == self.owner) {
                    let next = alive[(i + 1) % alive.len()];
                    if next != self.owner {
                        self.jump_to(next);
                    }
                }
            }
            CornerAction::Stay => {
                let on = !self.shared.stay.load(Relaxed);
                self.shared.stay.store(on, Relaxed);
                if let Some(tx) = &self.events {
                    let _ = tx.send(RouterEvent::StayChanged(on));
                }
            }
            CornerAction::Lock => {
                if let Some(tx) = &self.events {
                    let _ = tx.send(RouterEvent::LockFromCorner);
                }
            }
            CornerAction::None => {}
        }
    }

    /// Show or move the name of the PC across a nearby edge.
    fn update_hint(&mut self, pos: (i32, i32)) {
        let want = if self.opts.edge_hint
            && self.opts.sharing_enabled
            && self.owner == LOCAL_OWNER
            && !self.staying()
            && !self.shared.auto_stay.load(Relaxed)
        {
            self.hint_at(pos)
        } else {
            None
        };
        let changed = match (self.hint, want) {
            (None, None) => false,
            (Some(a), Some(b)) => {
                a.to != b.to
                    || a.side != b.side
                    || (a.at.0 - b.at.0).abs() + (a.at.1 - b.at.1).abs() >= HINT_STEP
            }
            _ => true,
        };
        if changed {
            self.hint = want;
            if let Some(tx) = &self.events {
                let _ = tx.send(RouterEvent::EdgeHint(want));
            }
        }
    }

    fn hint_at(&self, (x, y): (i32, i32)) -> Option<EdgeHint> {
        let mon = self.layout.monitor_at(HOST, x, y)?;
        let r = self.layout.machine(HOST)?.monitors.get(mon)?.rect;
        let (wx, wy) = self.layout.to_world(HOST, mon, x, y);
        let mut best: Option<(i32, EdgeHint)> = None;
        for side in Side::ALL {
            let (dist, along, at) = match side {
                Side::Left => (x - r.x, wy, (r.x, y)),
                Side::Right => (r.right() - 1 - x, wy, (r.right() - 1, y)),
                Side::Top => (y - r.y, wx, (x, r.y)),
                Side::Bottom => (r.bottom() - 1 - y, wx, (x, r.bottom() - 1)),
            };
            if dist > HINT_NEAR || best.is_some_and(|(d, _)| d <= dist) {
                continue;
            }
            let Some(t) = self.layout.link_at(HOST, mon, side, along) else {
                continue;
            };
            if t.to_machine != HOST && self.alive(t.to_machine) {
                best = Some((
                    dist,
                    EdgeHint {
                        to: t.to_machine,
                        side,
                        at,
                    },
                ));
            }
        }
        best.map(|(_, h)| h)
    }

    fn on_move(&mut self, x: i32, y: i32, now: Instant) -> bool {
        if self.owner == LOCAL_OWNER {
            let (px, py) = self.last_local;
            let pos = self.layout.clamp_to_machine(HOST, x, y);
            self.corner_push(HOST, pos, x - px, y - py);
            self.update_hint(pos);
        } else {
            let (o, pos) = (self.owner, self.remote_pos);
            self.corner_push(o, pos, x - self.park.0, y - self.park.1);
        }
        if self.opts.find_pointer && !self.ownership.any_button_held() {
            let dx = if self.owner == LOCAL_OWNER {
                x - self.last_local.0
            } else {
                x - self.park.0
            };
            if self.finder.motion(dx, now) {
                self.find_pointer(now);
            }
        }
        let button_lock = self.opts.lock_while_button_held && self.ownership.any_button_held();
        if self.owner == LOCAL_OWNER {
            let prev = self.last_local;
            // Where the cursor really is: the OS keeps it on the screens even when the hook
            // reports a point pushed past an edge.
            self.last_local = self.layout.clamp_to_machine(HOST, x, y);
            if !self.ownership.any_button_held() {
                self.drag_told = false;
            } else if button_lock && !self.drag_told && self.opts.sharing_enabled {
                // A drag against an edge: offer to send what is dragged to that PC.
                if let Some(t) = self.layout.local_edge_transition(HOST, prev, (x, y)) {
                    if self.alive(t.to_machine) {
                        self.drag_told = true;
                        if let Some(tx) = &self.events {
                            let _ = tx.send(RouterEvent::DragAtEdge {
                                to: t.to_machine,
                                at: self.last_local,
                            });
                        }
                    }
                }
            }
            if !self.opts.sharing_enabled
                || button_lock
                || self.in_cooldown(now)
                || self.staying()
                || self.shared.auto_stay.load(Relaxed)
            {
                return false;
            }
            match self.layout.local_edge_transition(HOST, prev, (x, y)) {
                Some(t) => {
                    let push = ((x - prev.0).abs() + (y - prev.1).abs()).max(1);
                    if !self.guard_return(t.to_machine, now, push) {
                        return false;
                    }
                    if self.alive(t.to_machine) && self.edge_allows(t, now, push) {
                        self.enter_remote(t, now, SwitchReason::Edge);
                        return true;
                    }
                }
                None => self.edge_wait = None,
            }
            return false;
        }

        let (rx, ry) = (x - self.park.0, y - self.park.1);
        if rx == 0 && ry == 0 {
            return true;
        }
        // Pointer speed for this PC, keeping the fractions so slow motion isn't lost.
        let speed = self.rule(self.owner).pointer_speed;
        let (dx, dy) = if speed == 1.0 {
            (rx, ry)
        } else {
            let fx = rx as f32 * speed + self.frac.0;
            let fy = ry as f32 * speed + self.frac.1;
            let (ix, iy) = (fx.trunc(), fy.trunc());
            self.frac = (fx - ix, fy - iy);
            (ix as i32, iy as i32)
        };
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
                if (nx, ny) != self.remote_pos {
                    self.edge_wait = None;
                }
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
                if button_lock || self.in_cooldown(now) || self.staying() {
                    return true;
                }
                let push = (dx.abs() + dy.abs()).max(1);
                if !self.guard_return(t.to_machine, now, push) {
                    return true; // stays on this PC, against the edge
                }
                if (t.to_machine == HOST || self.alive(t.to_machine))
                    && self.edge_allows(t, now, push)
                {
                    self.cross(t, now, SwitchReason::Edge);
                }
            }
        }
        true
    }

    /// Relative motion while another PC has control (capture backends without positions).
    pub fn on_mouse_delta(&mut self, dx: i32, dy: i32) -> bool {
        if self.owner == LOCAL_OWNER {
            return false;
        }
        let now = self.io.now();
        self.check_owner_alive();
        self.on_move(self.park.0 + dx, self.park.1 + dy, now)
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
        if self.opts.find_pointer {
            let others = self.mods.any_held();
            if self.finder.key(code, up, others, now) {
                self.find_pointer(now);
            }
        }
        self.mods.update(code, !up);
        if !up && self.mods.matches(&self.opts.hotkey, code) {
            self.emergency();
            return true;
        }
        if up && self.swallowed == Some(code) {
            self.swallowed = None;
            return true;
        }
        if !up && self.on_hotkey(code) {
            self.swallowed = Some(code);
            return true;
        }
        if self.shared.broadcast.load(Relaxed) {
            // Type on all PCs: this PC types it as usual, and so does every connected PC.
            let k = KeyEvent {
                code,
                up,
                repeat: false,
            };
            for idx in 1..MAX_TARGETS as MachineIdx {
                if self.alive(idx) {
                    let _ = self.send(idx, OutMsg::Input(InputEvent::Key(k)), now);
                }
            }
            self.shared
                .route_latency
                .record(self.io.now().duration_since(now));
            return false;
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
            // That PC's own key mappings (the release maps the same way as the press).
            let k = KeyEvent {
                code: self.rule(to).key_map.map(k.code),
                ..k
            };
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

    /// Turn "Type on all PCs" on or off. Turning it off lets go of every key on the other PCs
    /// (one may still be down there).
    fn set_broadcast(&mut self, on: bool) {
        let was = self.shared.broadcast.swap(on, Relaxed);
        if was && !on {
            let now = self.io.now();
            for idx in 1..MAX_TARGETS as MachineIdx {
                if self.alive(idx) && idx != self.owner {
                    let _ = self.send(idx, OutMsg::ReleaseAll, now);
                }
            }
        }
    }

    /// PC-switch and "Stay on this PC" hotkeys. Returns true when `code` was one of them.
    fn on_hotkey(&mut self, code: KeyCode) -> bool {
        if let Some(hk) = self.opts.broadcast_hotkey {
            if self.mods.matches(&hk, code) {
                let on = !self.shared.broadcast.load(Relaxed);
                self.set_broadcast(on);
                if let Some(tx) = &self.events {
                    let _ = tx.send(RouterEvent::BroadcastChanged(on));
                }
                return true;
            }
        }
        if let Some(hk) = self.opts.stay_hotkey {
            if self.mods.matches(&hk, code) {
                let on = !self.shared.stay.load(Relaxed);
                self.shared.stay.store(on, Relaxed);
                if let Some(tx) = &self.events {
                    let _ = tx.send(RouterEvent::StayChanged(on));
                }
                return true;
            }
        }
        if let Some(jm) = self.opts.jump_modifiers {
            if let Some(d) = digit_of(code).filter(|_| self.mods.same_modifiers(&jm)) {
                if let Some(&m) = self.layout.order_left_to_right().get(d as usize - 1) {
                    if m == HOST || self.alive(m) {
                        self.jump_to(m);
                    }
                }
                return true;
            }
        }
        false
    }

    /// Periodic housekeeping (~100 ms): authoritative state snapshots once per second.
    pub fn on_tick(&mut self) {
        self.check_owner_alive();
        let now = self.io.now();
        // A dwell rule completes while the pointer rests against the edge.
        if let Some(w) = self.edge_wait {
            if let EdgeRule::Dwell(d) = self.rule(w.t.to_machine).edge {
                let resting = now.duration_since(w.last) <= Duration::from_millis(600);
                if !resting {
                    self.edge_wait = None;
                } else if now.duration_since(w.since) >= d
                    && !self.staying()
                    && !(self.owner == LOCAL_OWNER && self.shared.auto_stay.load(Relaxed))
                    && !(self.opts.lock_while_button_held && self.ownership.any_button_held())
                {
                    self.cross(w.t, now, SwitchReason::Edge);
                }
            }
        }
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
            RouterCommand::Yield => self.go_local(SwitchReason::Requested, false),
            RouterCommand::SetRules(r) => {
                self.rules = r;
                self.edge_wait = None;
            }
            RouterCommand::JumpTo(m) => self.jump_to(m),
            RouterCommand::SetBroadcast(on) => self.set_broadcast(on),
            RouterCommand::FindPointer => {
                self.finder.last_shown = None;
                let now = self.io.now();
                self.find_pointer(now);
            }
            RouterCommand::Synthetic(ev) => {
                let now = self.io.now();
                match ev {
                    InputEvent::Move(m)
                        if self.owner == LOCAL_OWNER && m.mode == MoveMode::Relative =>
                    {
                        // A move on this PC (the phone remote): the pointer goes where a mouse
                        // would take it, crossing to another PC at a linked screen edge.
                        let (x, y) = (self.last_local.0 + m.x, self.last_local.1 + m.y);
                        if !self.on_move(x, y, now) && self.owner == LOCAL_OWNER {
                            let (cx, cy) = self.last_local;
                            self.io.set_cursor(cx, cy);
                        }
                    }
                    InputEvent::Move(m) => {
                        let (x, y) = if self.owner == LOCAL_OWNER || m.mode == MoveMode::Absolute {
                            (m.x, m.y)
                        } else {
                            (self.park.0 + m.x, self.park.1 + m.y)
                        };
                        self.on_move(x, y, now);
                    }
                    InputEvent::Button(b) => {
                        self.on_mouse(RawMouse::Button {
                            button: b.button,
                            down: b.down,
                            x: 0,
                            y: 0,
                        });
                    }
                    InputEvent::Wheel(w) => {
                        self.on_mouse(RawMouse::Wheel {
                            axis: w.axis,
                            delta: w.delta,
                            x: 0,
                            y: 0,
                        });
                    }
                    InputEvent::Key(k) => {
                        self.on_key(k.code, k.up);
                    }
                }
            }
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
