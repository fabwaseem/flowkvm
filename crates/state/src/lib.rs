//! Input state management.
//!
//! * [`RemoteInputState`] — what the receiver has actually pressed via injection.
//! * [`SequenceValidator`] — session + sequence checks (duplicates, stale sessions).
//! * [`ReceiverSession`] — the receiver state machine combining both; every path that ends a
//!   session yields the release events needed to leave nothing pressed.
//! * [`OwnershipTracker`] — host side: which machine received each key/button press, so the
//!   matching release is routed to the same machine.
//! * [`Watchdog`] — deadline tracking with injected clocks for testability.

use flowkvm_protocol::{
    InputEvent, KeyEvent, KeySlot, Message, MouseButton, MouseButtonEvent, StateSnapshot,
};
use std::time::{Duration, Instant};

/// Pressed keys and buttons that were injected on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteInputState {
    scan: [u64; 8],
    vk: [u64; 4],
    buttons: u8,
}

fn bit_get(words: &[u64], i: usize) -> bool {
    words[i / 64] & (1 << (i % 64)) != 0
}
fn bit_set(words: &mut [u64], i: usize, v: bool) {
    if v {
        words[i / 64] |= 1 << (i % 64);
    } else {
        words[i / 64] &= !(1 << (i % 64));
    }
}

impl RemoteInputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_pressed(&self, slot: KeySlot) -> bool {
        match slot {
            KeySlot::Scan(s) => bit_get(&self.scan, s as usize & 0x1ff),
            KeySlot::Vk(v) => bit_get(&self.vk, v as usize),
        }
    }

    pub fn is_button_down(&self, b: MouseButton) -> bool {
        self.buttons & b.bit() != 0
    }

    fn set(&mut self, slot: KeySlot, down: bool) {
        match slot {
            KeySlot::Scan(s) => bit_set(&mut self.scan, s as usize & 0x1ff, down),
            KeySlot::Vk(v) => bit_set(&mut self.vk, v as usize, down),
        }
    }

    /// Record an event that is about to be injected.
    pub fn apply(&mut self, ev: &InputEvent) {
        match ev {
            InputEvent::Key(k) => self.set(k.slot(), !k.up),
            InputEvent::Button(b) => {
                if b.down {
                    self.buttons |= b.button.bit();
                } else {
                    self.buttons &= !b.button.bit();
                }
            }
            InputEvent::Move(_) | InputEvent::Wheel(_) => {}
        }
    }

    pub fn held_key_count(&self) -> u16 {
        (self.scan.iter().map(|w| w.count_ones()).sum::<u32>()
            + self.vk.iter().map(|w| w.count_ones()).sum::<u32>()) as u16
    }

    pub fn held_button_count(&self) -> u8 {
        self.buttons.count_ones() as u8
    }

    pub fn is_empty(&self) -> bool {
        self.held_key_count() == 0 && self.buttons == 0
    }

    fn held_slots(&self) -> Vec<KeySlot> {
        let mut out = Vec::new();
        for i in 0..512 {
            if bit_get(&self.scan, i) {
                out.push(KeySlot::Scan(i as u16));
            }
        }
        for i in 0..256 {
            if bit_get(&self.vk, i) {
                out.push(KeySlot::Vk(i as u8));
            }
        }
        out
    }

    /// Release event for a slot.
    pub fn release_event(slot: KeySlot) -> InputEvent {
        match slot {
            KeySlot::Scan(s) => InputEvent::Key(KeyEvent {
                vk: 0,
                scan: s & 0xff,
                up: true,
                extended: s & 0x100 != 0,
            }),
            KeySlot::Vk(v) => InputEvent::Key(KeyEvent {
                vk: v as u16,
                scan: 0,
                up: true,
                extended: false,
            }),
        }
    }

    /// Produce releases for everything held and clear the state.
    /// Buttons are released first (ends drags), then keys (modifiers last is not required since
    /// all are released in one batch).
    pub fn release_all(&mut self) -> Vec<InputEvent> {
        let mut out = Vec::new();
        for b in MouseButton::ALL {
            if self.is_button_down(b) {
                out.push(InputEvent::Button(MouseButtonEvent {
                    button: b,
                    down: false,
                }));
            }
        }
        for slot in self.held_slots() {
            out.push(Self::release_event(slot));
        }
        *self = Self::default();
        out
    }

    /// Release anything held that the authoritative snapshot says is not pressed.
    /// Never presses keys from a snapshot.
    pub fn reconcile(&mut self, snap: &StateSnapshot) -> Vec<InputEvent> {
        let mut out = Vec::new();
        for b in MouseButton::ALL {
            if self.is_button_down(b) && !snap.contains_button(b) {
                out.push(InputEvent::Button(MouseButtonEvent {
                    button: b,
                    down: false,
                }));
                self.buttons &= !b.bit();
            }
        }
        for slot in self.held_slots() {
            if !snap.contains_slot(slot) {
                out.push(Self::release_event(slot));
                self.set(slot, false);
            }
        }
        out
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let mut s = StateSnapshot {
            buttons: self.buttons,
            ..Default::default()
        };
        for slot in self.held_slots() {
            s.set_slot(slot);
        }
        s
    }
}

/// Outcome of a sequence check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqVerdict {
    Accept,
    /// Accepted, but one or more sequence numbers were skipped.
    AcceptWithGap(u64),
    Duplicate,
    WrongSession,
}

/// Per-session sequence validation.
#[derive(Debug, Clone, Default)]
pub struct SequenceValidator {
    session: u64,
    last_seq: u64,
    pub duplicates: u64,
    pub gaps: u64,
    pub wrong_session: u64,
}

impl SequenceValidator {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn session(&self) -> u64 {
        self.session
    }
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }
    /// Start a new session; sequence restarts. Session 0 means "no session".
    pub fn reset(&mut self, session: u64) {
        self.session = session;
        self.last_seq = 0;
    }
    pub fn check(&mut self, session: u64, seq: u64) -> SeqVerdict {
        if self.session == 0 || session != self.session {
            self.wrong_session += 1;
            return SeqVerdict::WrongSession;
        }
        if seq <= self.last_seq {
            self.duplicates += 1;
            return SeqVerdict::Duplicate;
        }
        let gap = seq - self.last_seq - 1;
        self.last_seq = seq;
        if gap > 0 {
            self.gaps += gap;
            SeqVerdict::AcceptWithGap(gap)
        } else {
            SeqVerdict::Accept
        }
    }
}

/// What the receiver should do with a frame.
#[derive(Debug, Clone, PartialEq)]
pub enum ReceiverAction {
    /// Inject these events in order.
    Inject(Vec<InputEvent>),
    /// Frame was valid but needs no injection (heartbeat, clipboard etc.) — caller handles it.
    PassThrough,
    /// Frame rejected (stale session or duplicate).
    Rejected(SeqVerdict),
}

/// Receiver-side session state machine.
#[derive(Debug, Default)]
pub struct ReceiverSession {
    pub seq: SequenceValidator,
    pub state: RemoteInputState,
    active: bool,
}

impl ReceiverSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn session_id(&self) -> u64 {
        if self.active {
            self.seq.session()
        } else {
            0
        }
    }

    /// Begin a new authenticated session. Anything held from a previous session is released first.
    pub fn begin(&mut self, session_id: u64) -> Vec<InputEvent> {
        let released = self.state.release_all();
        self.seq.reset(session_id);
        self.active = session_id != 0;
        released
    }

    /// End the session (disconnect, watchdog, shutdown). Returns releases to inject.
    pub fn end(&mut self) -> Vec<InputEvent> {
        self.active = false;
        self.seq.reset(0);
        self.state.release_all()
    }

    /// Validate and interpret a frame.
    pub fn on_frame(&mut self, session_id: u64, seq: u64, msg: &Message) -> ReceiverAction {
        if !self.active {
            return ReceiverAction::Rejected(SeqVerdict::WrongSession);
        }
        if let v @ (SeqVerdict::Duplicate | SeqVerdict::WrongSession) =
            self.seq.check(session_id, seq)
        {
            return ReceiverAction::Rejected(v);
        }
        match msg {
            Message::ReleaseAll => ReceiverAction::Inject(self.state.release_all()),
            Message::StateSnapshot(s) => ReceiverAction::Inject(self.state.reconcile(s)),
            m => match m.as_input() {
                Some(ev) => {
                    self.state.apply(&ev);
                    ReceiverAction::Inject(vec![ev])
                }
                None => ReceiverAction::PassThrough,
            },
        }
    }
}

/// Owner id used by [`OwnershipTracker`]. 0 = local machine, 1..=254 = remote targets.
pub type OwnerId = u8;
pub const LOCAL_OWNER: OwnerId = 0;
const NO_OWNER: u8 = 0xff;

/// Host-side record of which machine received each press.
#[derive(Debug, Clone)]
pub struct OwnershipTracker {
    scan: [u8; 512],
    vk: [u8; 256],
    buttons: [u8; 5],
}

impl Default for OwnershipTracker {
    fn default() -> Self {
        Self {
            scan: [NO_OWNER; 512],
            vk: [NO_OWNER; 256],
            buttons: [NO_OWNER; 5],
        }
    }
}

impl OwnershipTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn key_cell(&mut self, slot: KeySlot) -> &mut u8 {
        match slot {
            KeySlot::Scan(s) => &mut self.scan[s as usize & 0x1ff],
            KeySlot::Vk(v) => &mut self.vk[v as usize],
        }
    }

    /// Route a key event: presses go to `current`; releases go to whoever got the press.
    pub fn route_key(&mut self, k: &KeyEvent, current: OwnerId) -> OwnerId {
        let cell = self.key_cell(k.slot());
        if k.up {
            let owner = if *cell == NO_OWNER { current } else { *cell };
            *cell = NO_OWNER;
            owner
        } else {
            if *cell == NO_OWNER {
                *cell = current;
            }
            // Autorepeat of a key pressed elsewhere keeps going to the original owner.
            *cell
        }
    }

    pub fn route_button(&mut self, b: &MouseButtonEvent, current: OwnerId) -> OwnerId {
        let cell = &mut self.buttons[b.button as usize - 1];
        if b.down {
            if *cell == NO_OWNER {
                *cell = current;
            }
            *cell
        } else {
            let owner = if *cell == NO_OWNER { current } else { *cell };
            *cell = NO_OWNER;
            owner
        }
    }

    pub fn any_button_held(&self) -> bool {
        self.buttons.iter().any(|&o| o != NO_OWNER)
    }

    pub fn owns_anything(&self, owner: OwnerId) -> bool {
        self.scan.contains(&owner) || self.vk.contains(&owner) || self.buttons.contains(&owner)
    }

    /// Snapshot of presses owned by `owner`.
    pub fn snapshot_for(&self, owner: OwnerId) -> StateSnapshot {
        let mut s = StateSnapshot::default();
        for (i, &o) in self.scan.iter().enumerate() {
            if o == owner {
                s.set_slot(KeySlot::Scan(i as u16));
            }
        }
        for (i, &o) in self.vk.iter().enumerate() {
            if o == owner {
                s.set_slot(KeySlot::Vk(i as u8));
            }
        }
        for (i, &o) in self.buttons.iter().enumerate() {
            if o == owner {
                s.buttons |= 1 << i;
            }
        }
        s
    }

    /// Forget everything owned by `owner` (its machine released them itself, e.g. on disconnect).
    pub fn clear_owner(&mut self, owner: OwnerId) {
        for c in self
            .scan
            .iter_mut()
            .chain(self.vk.iter_mut())
            .chain(self.buttons.iter_mut())
        {
            if *c == owner {
                *c = NO_OWNER;
            }
        }
    }
}

/// Deadline watchdog with explicit clock for testing.
#[derive(Debug, Clone, Copy)]
pub struct Watchdog {
    timeout: Duration,
    last: Instant,
    armed: bool,
}

impl Watchdog {
    pub fn new(timeout: Duration, now: Instant) -> Self {
        Self {
            timeout,
            last: now,
            armed: false,
        }
    }
    pub fn arm(&mut self, now: Instant) {
        self.armed = true;
        self.last = now;
    }
    pub fn disarm(&mut self) {
        self.armed = false;
    }
    pub fn feed(&mut self, now: Instant) {
        self.last = now;
    }
    pub fn is_armed(&self) -> bool {
        self.armed
    }
    /// True once if the deadline has passed; disarms itself.
    pub fn check(&mut self, now: Instant) -> bool {
        if self.armed && now.duration_since(self.last) >= self.timeout {
            self.armed = false;
            true
        } else {
            false
        }
    }
    /// Time until expiry (for `recv_timeout`).
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        if !self.armed {
            return None;
        }
        Some(self.timeout.saturating_sub(now.duration_since(self.last)))
    }
}

#[cfg(test)]
mod tests;
