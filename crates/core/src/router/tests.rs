use super::*;
use flowkvm_protocol::MouseButton;
use flowkvm_screen_layout::{LayoutOptions, MachineScreens, Monitor, Rect};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct MockIo {
    cursor: Rc<Cell<(i32, i32)>>,
    now: Rc<Cell<Instant>>,
    locks: Rc<Cell<Option<u8>>>,
}

impl RouterIo for MockIo {
    fn set_cursor(&mut self, x: i32, y: i32) {
        self.cursor.set((x, y));
    }
    fn now(&self) -> Instant {
        self.now.get()
    }
    fn lock_state(&self) -> Option<u8> {
        self.locks.get()
    }
}

fn layout() -> Layout {
    let mon = |id: &str, x, y, w, h, p| Monitor {
        id: id.into(),
        rect: Rect::new(x, y, w, h),
        dpi: 96,
        primary: p,
    };
    Layout::new(
        vec![
            MachineScreens {
                monitors: vec![
                    mon("H1", 0, 0, 2560, 1440, true),
                    mon("H2", -1920, 0, 1920, 1080, false),
                ],
                offset: (0, 0),
            },
            MachineScreens {
                monitors: vec![mon("L", 0, 0, 1920, 1200, true)],
                offset: (2560, 0),
            },
        ],
        LayoutOptions::default(),
    )
}

struct Fixture {
    r: Router<MockIo>,
    rx: mpsc::Receiver<Outgoing>,
    io: MockIo,
    events: mpsc::UnboundedReceiver<RouterEvent>,
}

fn opts() -> RouterOptions {
    RouterOptions {
        sharing_enabled: true,
        switch_cooldown: Duration::from_millis(50),
        lock_while_button_held: true,
        mouse_mode: MoveMode::Absolute,
        hotkey: Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap(),
    }
}

fn fixture(cap: usize) -> Fixture {
    let io = MockIo {
        cursor: Rc::new(Cell::new((0, 0))),
        now: Rc::new(Cell::new(Instant::now())),
        locks: Rc::new(Cell::new(None)),
    };
    let (etx, erx) = mpsc::unbounded_channel();
    let mut r = Router::new(
        io.clone(),
        layout(),
        opts(),
        Arc::new(RouterShared::default()),
        Some(etx),
    );
    let (tx, rx) = mpsc::channel(cap);
    r.handle(RouterCommand::TargetUp {
        idx: 1,
        generation: 1,
        tx,
    });
    Fixture {
        r,
        rx,
        io,
        events: erx,
    }
}

impl Fixture {
    fn advance(&self, ms: u64) {
        self.io
            .now
            .set(self.io.now.get() + Duration::from_millis(ms));
    }
    fn mv(&mut self, x: i32, y: i32) -> bool {
        self.r.on_mouse(RawMouse::Move { x, y })
    }
    fn drain(&mut self) -> Vec<OutMsg> {
        let mut v = Vec::new();
        while let Ok(o) = self.rx.try_recv() {
            v.push(o.msg);
        }
        v
    }
    fn key(&mut self, vk: u16, scan: u16, up: bool) -> bool {
        self.r.on_win_key(RawKey {
            vk,
            scan,
            extended: false,
            up,
        })
    }
    fn go_remote(&mut self) {
        self.mv(2558, 600);
        assert!(self.mv(2559, 600), "edge move is suppressed");
        assert_eq!(self.r.owner(), 1);
    }
}

#[test]
fn edge_enters_remote_parks_cursor_and_sends_entry_position() {
    let mut f = fixture(64);
    assert!(!f.mv(1000, 600), "local moves pass through");
    f.go_remote();
    assert_eq!(
        f.io.cursor.get(),
        (1280, 720),
        "parked at host primary centre"
    );
    assert_eq!(
        f.drain(),
        vec![OutMsg::Input(InputEvent::Move(MouseMove {
            mode: MoveMode::Absolute,
            x: 1,
            y: 600
        }))]
    );
    match f.events.try_recv().unwrap() {
        RouterEvent::Switched {
            from: 0,
            to: 1,
            reason: SwitchReason::Edge,
            at,
        } => assert_eq!(at, f.r.remote_pos()),
        e => panic!("{e:?}"),
    }
}

#[test]
fn remote_motion_uses_park_deltas_and_returns_home() {
    let mut f = fixture(64);
    f.go_remote();
    f.drain();
    f.advance(100);
    assert!(f.mv(1280 + 10, 720 + 5));
    assert_eq!(f.r.remote_pos(), (11, 605));
    // park echo (no delta) is swallowed and sends nothing
    assert!(f.mv(1280, 720));
    assert_eq!(f.drain().len(), 1);
    // go back left across the laptop's left edge
    assert!(f.mv(1280 - 20, 720));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert_eq!(f.io.cursor.get(), (2558, 605));
    // leaving sends a reconciliation snapshot to the client
    assert!(matches!(f.drain().last(), Some(OutMsg::Snapshot(_))));
    // subsequent local moves pass through
    f.advance(100);
    assert!(!f.mv(2500, 605));
}

#[test]
fn keys_and_buttons_route_to_owner_and_releases_follow_press_owner() {
    let mut f = fixture(64);
    // Press Ctrl locally, then switch, then release: release must stay local.
    assert!(!f.key(0xA2, 0x1D, false));
    f.go_remote();
    f.drain();
    assert!(
        !f.key(0xA2, 0x1D, true),
        "release of local press goes local"
    );
    // Press A remotely
    assert!(f.key(0x41, 0x1E, false));
    // back to local while still holding A
    f.advance(100);
    f.mv(1280 - 50, 720);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.drain();
    // release of A must go to the remote
    assert!(f.key(0x41, 0x1E, true));
    assert_eq!(
        f.drain(),
        vec![OutMsg::Input(InputEvent::Key(KeyEvent::release(
            flowkvm_protocol::keys::hid::letter(b'A').unwrap()
        )))]
    );
    // Local mouse button passes through when local
    assert!(!f.r.on_mouse(RawMouse::Button {
        button: MouseButton::Left,
        down: true,
        x: 0,
        y: 0
    }));
}

#[test]
fn button_held_blocks_switching() {
    let mut f = fixture(64);
    f.r.on_mouse(RawMouse::Button {
        button: MouseButton::Left,
        down: true,
        x: 2500,
        y: 600,
    });
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.r.on_mouse(RawMouse::Button {
        button: MouseButton::Left,
        down: false,
        x: 2559,
        y: 600,
    });
    assert!(f.mv(2559, 600));
    assert_eq!(f.r.owner(), 1);
}

#[test]
fn cooldown_prevents_flip_flop() {
    let mut f = fixture(64);
    f.go_remote();
    // immediately try to go back: still within cooldown → stays remote
    assert!(f.mv(1280 - 20, 720));
    assert_eq!(f.r.owner(), 1);
    f.advance(60);
    assert!(f.mv(1280 - 20, 720));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
}

#[test]
fn emergency_hotkey_restores_local_and_releases_everything() {
    let mut f = fixture(64);
    f.go_remote();
    f.key(0x41, 0x1E, false); // A held remotely
    f.drain();
    for (vk, scan) in [(0xA2, 0x1D), (0xA4, 0x38), (0xA0, 0x2A)] {
        f.key(vk, scan, false);
    }
    assert!(f.key(0x7B, 0x58, false), "hotkey itself is swallowed");
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    let out = f.drain();
    assert!(out.contains(&OutMsg::ReleaseAll));
    // A's release now goes local (ownership cleared; client already released it)
    assert!(!f.key(0x41, 0x1E, true));
}

#[test]
fn queue_overflow_on_critical_event_aborts_to_local() {
    let mut f = fixture(2);
    f.go_remote(); // 1 slot used by entry move
    f.advance(100);
    f.mv(1281, 720); // 2nd slot
                     // queue full: a key press cannot be delivered → abort remote control
    assert!(f.key(0x41, 0x1E, false));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert_eq!(f.r.shared.overflow_aborts.get(), 1);
}

#[test]
fn moves_are_dropped_not_fatal_when_queue_full() {
    let mut f = fixture(1);
    f.go_remote();
    f.advance(100);
    assert!(f.mv(1290, 720));
    assert_eq!(f.r.owner(), 1);
    assert_eq!(f.r.shared.dropped_moves.get(), 1);
}

#[test]
fn target_down_returns_control_and_disconnected_targets_are_not_entered() {
    let mut f = fixture(64);
    f.go_remote();
    f.r.handle(RouterCommand::TargetDown {
        idx: 1,
        generation: 99,
    });
    assert_eq!(f.r.owner(), 1, "stale generation is ignored");
    f.r.handle(RouterCommand::TargetDown {
        idx: 1,
        generation: 1,
    });
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.advance(100);
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600), "no live target → wall");
}

#[test]
fn disabling_sharing_forces_local() {
    let mut f = fixture(64);
    f.go_remote();
    let mut o = opts();
    o.sharing_enabled = false;
    f.r.handle(RouterCommand::SetOptions(o));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.advance(100);
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600));
}

#[test]
fn periodic_snapshot_while_remote() {
    let mut f = fixture(64);
    f.go_remote();
    f.key(0x41, 0x1E, false);
    f.drain();
    f.advance(1100);
    f.r.on_tick();
    match f.drain().as_slice() {
        [OutMsg::Snapshot(s)] => {
            assert!(s.contains_slot(flowkvm_protocol::keys::hid::A.slot().unwrap()))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn relative_mode_sends_raw_deltas() {
    let mut f = fixture(64);
    let mut o = opts();
    o.mouse_mode = MoveMode::Relative;
    f.r.handle(RouterCommand::SetOptions(o));
    f.go_remote();
    f.drain();
    f.advance(100);
    f.mv(1283, 718);
    assert_eq!(
        f.drain(),
        vec![OutMsg::Input(InputEvent::Move(MouseMove {
            mode: MoveMode::Relative,
            x: 3,
            y: -2
        }))]
    );
}

#[test]
fn entering_a_pc_sends_lock_state_when_known() {
    let mut f = fixture(64);
    f.io.locks.set(Some(flowkvm_protocol::keys::lock::CAPS));
    f.go_remote();
    let out = f.drain();
    assert!(matches!(out[0], OutMsg::Input(InputEvent::Move(_))));
    assert_eq!(
        out[1],
        OutMsg::LockState(flowkvm_protocol::keys::lock::CAPS)
    );
}

#[test]
fn held_keys_are_forwarded_as_repeats() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    f.go_remote();
    f.drain();
    assert!(f.key(0x41, 0x1E, false));
    assert!(f.key(0x41, 0x1E, false));
    assert!(f.key(0x41, 0x1E, true));
    let a = hid::letter(b'A').unwrap();
    assert_eq!(
        f.drain(),
        vec![
            OutMsg::Input(InputEvent::Key(KeyEvent::down(a))),
            OutMsg::Input(InputEvent::Key(KeyEvent {
                code: a,
                up: false,
                repeat: true
            })),
            OutMsg::Input(InputEvent::Key(KeyEvent::release(a))),
        ]
    );
}

#[test]
fn altgr_fake_ctrl_is_swallowed_but_never_forwarded() {
    let mut f = fixture(64);
    // Local: passes through untouched.
    assert!(!f.r.on_win_key(RawKey {
        vk: 0xA2,
        scan: 0x21D,
        extended: false,
        up: false
    }));
    f.go_remote();
    f.drain();
    // Remote: suppressed locally, not sent (the receiver makes AltGr from Right Alt).
    assert!(f.r.on_win_key(RawKey {
        vk: 0xA2,
        scan: 0x21D,
        extended: false,
        up: false
    }));
    assert!(f.r.on_win_key(RawKey {
        vk: 0xA5,
        scan: 0x38,
        extended: true,
        up: false
    }));
    assert_eq!(
        f.drain(),
        vec![OutMsg::Input(InputEvent::Key(KeyEvent::down(
            flowkvm_protocol::keys::hid::RIGHT_ALT
        )))]
    );
}

#[test]
fn a_twitch_back_right_after_crossing_does_not_bounce() {
    let mut f = fixture(64);
    f.go_remote();
    let park = f.io.cursor.get();
    // The hand stops: a couple of pixels back toward home, during and after the cooldown.
    for _ in 0..4 {
        f.advance(20);
        assert!(f.mv(park.0 - 2, park.1));
    }
    assert_eq!(
        f.r.owner(),
        1,
        "small backward twitch stays on the other PC"
    );
    // A deliberate move back still returns at once.
    f.advance(20);
    assert!(f.mv(park.0 - 15, park.1));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
}

#[test]
fn overshooting_the_edge_still_crosses() {
    let mut f = fixture(64);
    f.mv(2550, 600);
    // Windows reports the unclipped position: 6 px past the last pixel (2559).
    assert!(
        f.mv(2565, 600),
        "crossing works however fast the pointer moves"
    );
    assert_eq!(f.r.owner(), 1);
}
