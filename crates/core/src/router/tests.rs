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
        jump_modifiers: Some(crate::hotkey::parse_modifiers("Ctrl+Alt").unwrap()),
        stay_hotkey: Some(Hotkey::parse("Ctrl+Alt+Shift+S").unwrap()),
        broadcast_hotkey: Some(Hotkey::parse("Ctrl+Alt+Shift+A").unwrap()),
        find_pointer: true,
        hot_corners: Default::default(),
        edge_hint: false,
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

fn press(f: &mut Fixture, codes: &[KeyCode]) -> Vec<bool> {
    let mut out: Vec<bool> = codes.iter().map(|c| f.r.on_key(*c, false)).collect();
    out.extend(codes.iter().rev().map(|c| f.r.on_key(*c, true)));
    out
}

fn rules_with(edge: EdgeRule) -> Box<PcRules> {
    let mut r = [PcRule::default(); MAX_TARGETS];
    r[1].edge = edge;
    Box::new(r)
}

#[test]
fn ctrl_alt_digit_jumps_to_pcs_numbered_left_to_right() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    // 1 = this PC (its left screen is leftmost), 2 = the laptop on the right.
    let two = hid::digit(b'2').unwrap();
    let r = press(&mut f, &[hid::LEFT_CTRL, hid::LEFT_ALT, two]);
    assert!(r[2], "the digit is swallowed");
    assert!(r[3], "and so is its release");
    assert_eq!(f.r.owner(), 1);
    assert_eq!(
        f.r.remote_pos(),
        (960, 600),
        "lands on the center of its screen"
    );
    assert!(matches!(
        f.events.try_recv().unwrap(),
        RouterEvent::Switched {
            to: 1,
            reason: SwitchReason::Jump,
            ..
        }
    ));
    // Ctrl+Alt+1 comes back to this PC, at the center of its main screen.
    f.advance(100);
    press(
        &mut f,
        &[hid::LEFT_CTRL, hid::LEFT_ALT, hid::keypad_digit(1).unwrap()],
    );
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert_eq!(f.io.cursor.get(), (1280, 720));
    // A digit with other modifiers is just a key.
    assert!(!f.r.on_key(two, false));
    assert!(!f.r.on_key(two, true));
    // No PC number 3: swallowed, nothing happens.
    press(
        &mut f,
        &[hid::LEFT_CTRL, hid::LEFT_ALT, hid::digit(b'3').unwrap()],
    );
    assert_eq!(f.r.owner(), LOCAL_OWNER);
}

#[test]
fn stay_on_this_pc_stops_edges_but_not_jumps() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    let s = hid::letter(b'S').unwrap();
    press(&mut f, &[hid::LEFT_CTRL, hid::LEFT_ALT, hid::LEFT_SHIFT, s]);
    assert!(f.r.shared.stay.load(Relaxed));
    assert_eq!(f.events.try_recv().unwrap(), RouterEvent::StayChanged(true));
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600));
    assert!(!f.mv(2565, 600));
    assert_eq!(f.r.owner(), LOCAL_OWNER, "the edge doesn't switch");
    f.r.jump_to(1);
    assert_eq!(f.r.owner(), 1, "jumping still works");
    // On the other PC, its edges don't switch either.
    f.advance(100);
    assert!(f.mv(1280 - 2000, 720));
    assert_eq!(f.r.owner(), 1);
    // Auto-stay (full-screen app) only keeps the pointer here, on this PC.
    f.r.shared.stay.store(false, Relaxed);
    f.r.jump_to(HOST);
    f.r.shared.auto_stay.store(true, Relaxed);
    f.advance(100);
    f.mv(2558, 600);
    f.mv(2565, 600);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
}

#[test]
fn push_rule_needs_a_harder_push() {
    let mut f = fixture(64);
    f.r.handle(RouterCommand::SetRules(rules_with(EdgeRule::Push(60))));
    f.mv(2550, 600);
    // The OS keeps the pointer at the edge; the hook still sees the push.
    for _ in 0..5 {
        f.advance(10);
        assert!(!f.mv(2559, 600));
        f.mv(2549, 600);
    }
    assert_eq!(
        f.r.owner(),
        LOCAL_OWNER,
        "moving away from the edge starts the push over"
    );
}

#[test]
fn push_rule_crosses_after_enough_motion() {
    let mut f = fixture(64);
    f.r.handle(RouterCommand::SetRules(rules_with(EdgeRule::Push(60))));
    f.mv(2540, 600);
    assert!(!f.mv(2559, 600)); // 19 px
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.advance(10);
    assert!(!f.mv(2579, 600)); // +20
    f.advance(10);
    assert!(f.mv(2601, 600)); // +22: 61 px of pushing
    assert_eq!(f.r.owner(), 1);
}

#[test]
fn dwell_rule_crosses_after_resting_at_the_edge() {
    let mut f = fixture(64);
    f.r.handle(RouterCommand::SetRules(rules_with(EdgeRule::Dwell(
        Duration::from_millis(300),
    ))));
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600));
    f.advance(100);
    f.r.on_tick();
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.advance(250);
    f.r.on_tick();
    assert_eq!(f.r.owner(), 1, "resting long enough crosses");
}

#[test]
fn modifier_rule_crosses_only_while_held() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    f.r.handle(RouterCommand::SetRules(rules_with(EdgeRule::Modifier(
        crate::hotkey::ModKey::Ctrl,
    ))));
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600));
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    f.r.on_key(hid::LEFT_CTRL, false);
    f.mv(2558, 600);
    assert!(f.mv(2559, 600));
    assert_eq!(f.r.owner(), 1);
}

#[test]
fn per_pc_pointer_and_scroll_tuning() {
    let mut f = fixture(64);
    let mut rules = [PcRule::default(); MAX_TARGETS];
    rules[1].pointer_speed = 0.5;
    rules[1].scroll_speed = 2.0;
    rules[1].invert_scroll = true;
    f.r.handle(RouterCommand::SetRules(Box::new(rules)));
    f.go_remote();
    f.drain();
    f.advance(100);
    f.mv(1280 + 10, 720);
    assert_eq!(f.r.remote_pos(), (6, 600), "half speed: 10 px → 5");
    f.mv(1280 + 1, 720);
    f.mv(1280 + 1, 720);
    assert_eq!(f.r.remote_pos(), (7, 600), "fractions add up");
    f.drain();
    f.r.on_mouse(RawMouse::Wheel {
        axis: flowkvm_protocol::WheelAxis::Vertical,
        delta: 120,
        x: 0,
        y: 0,
    });
    match f.drain().as_slice() {
        [OutMsg::Input(InputEvent::Wheel(w))] => assert_eq!(w.delta, -240),
        o => panic!("{o:?}"),
    }
}

#[test]
fn dragging_against_an_edge_offers_a_drop_zone_once() {
    let mut f = fixture(64);
    f.mv(2500, 600);
    f.r.on_mouse(RawMouse::Button {
        button: MouseButton::Left,
        down: true,
        x: 2500,
        y: 600,
    });
    f.mv(2558, 600);
    assert!(!f.mv(2559, 600), "the drag stays on this PC");
    f.mv(2565, 600);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert!(matches!(
        f.events.try_recv().unwrap(),
        RouterEvent::DragAtEdge { to: 1, .. }
    ));
    assert!(f.events.try_recv().is_err(), "told once per drag");
}

#[test]
fn yield_hands_the_pointer_back_without_moving_it() {
    // Two-way control: the other PC's mouse took over this PC.
    let mut f = fixture(64);
    f.go_remote();
    f.key(0x41, 0x1E, false); // A held on the other PC
    f.drain();
    f.io.cursor.set((500, 500)); // moved by the other PC's mouse
    f.r.handle(RouterCommand::Yield);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert_eq!(
        f.io.cursor.get(),
        (500, 500),
        "the cursor stays where it was put"
    );
    assert!(f.drain().contains(&OutMsg::ReleaseAll));
    // Already here: nothing happens.
    f.r.handle(RouterCommand::Yield);
    assert!(f.drain().is_empty());
}

#[test]
fn phone_moves_walk_the_pointer_and_cross_at_the_edge() {
    // The phone remote sends relative moves; on this PC they move the cursor like a mouse,
    // and pushing past a linked edge goes to the other PC.
    let mut f = fixture(64);
    f.mv(2400, 600); // the real cursor is here
    let synth = |f: &mut Fixture, dx| {
        f.r.handle(RouterCommand::Synthetic(InputEvent::Move(MouseMove {
            mode: MoveMode::Relative,
            x: dx,
            y: 0,
        })))
    };
    synth(&mut f, 100);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
    assert_eq!(f.io.cursor.get(), (2500, 600), "moved on this PC");
    synth(&mut f, 200); // past the right edge (2559)
    assert_eq!(f.r.owner(), 1, "crossed to the other PC");
    f.drain();
    synth(&mut f, 50);
    assert!(
        f.drain()
            .iter()
            .any(|m| matches!(m, OutMsg::Input(InputEvent::Move(_)))),
        "further moves go to the other PC"
    );
}

#[test]
fn tapping_ctrl_alone_or_shaking_finds_the_pointer() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    f.mv(1000, 500);
    // A Ctrl tap on its own.
    f.r.on_key(hid::LEFT_CTRL, false);
    f.advance(100);
    f.r.on_key(hid::LEFT_CTRL, true);
    assert_eq!(
        f.events.try_recv().unwrap(),
        RouterEvent::FindPointer {
            on: LOCAL_OWNER,
            at: (1000, 500)
        }
    );
    f.advance(2000);
    // Ctrl+C, a slow Ctrl and Ctrl + wheel are not taps.
    let c = hid::letter(b'C').unwrap();
    press(&mut f, &[hid::LEFT_CTRL, c]);
    f.r.on_key(hid::LEFT_CTRL, false);
    f.advance(900);
    f.r.on_key(hid::LEFT_CTRL, true);
    f.r.on_key(hid::LEFT_CTRL, false);
    f.r.on_mouse(RawMouse::Wheel {
        axis: flowkvm_protocol::WheelAxis::Vertical,
        delta: 120,
        x: 0,
        y: 0,
    });
    f.r.on_key(hid::LEFT_CTRL, true);
    assert!(f.events.try_recv().is_err());
    // Shaking: quick left-right turns.
    let mut x = 1000;
    for i in 0..6 {
        let dir = if i % 2 == 0 { 1 } else { -1 };
        for _ in 0..3 {
            x += dir * 25;
            f.mv(x, 500);
            f.advance(20);
        }
    }
    assert!(matches!(
        f.events.try_recv().unwrap(),
        RouterEvent::FindPointer {
            on: LOCAL_OWNER,
            ..
        }
    ));
    // Slow back and forth isn't a shake.
    f.advance(2000);
    for i in 0..6 {
        let dir = if i % 2 == 0 { 1 } else { -1 };
        for _ in 0..3 {
            x += dir * 25;
            f.mv(x, 500);
            f.advance(150);
        }
    }
    assert!(f.events.try_recv().is_err());
}

#[test]
fn pushing_into_a_hot_corner_runs_its_action() {
    let mut f = fixture(64);
    let mut o = opts();
    o.hot_corners = [
        CornerAction::NextPc,
        CornerAction::None,
        CornerAction::Stay,
        CornerAction::None,
    ];
    f.r.handle(RouterCommand::SetOptions(o));
    // Top left of the left screen (the main screen's top left corner has a screen next to it).
    f.mv(-1800, 100);
    f.mv(-1920, 0);
    assert_eq!(f.r.owner(), LOCAL_OWNER, "reaching it isn't enough");
    f.mv(-1970, -50); // pushing on
    f.mv(-2020, -100);
    assert_eq!(f.r.owner(), 1, "next PC");
    f.r.force_local(SwitchReason::Emergency);
    f.advance(1000);
    // Bottom left: Stay, once per push.
    f.mv(-1800, 1000);
    f.mv(-1920, 1079);
    f.mv(-1980, 1120);
    assert!(f.r.shared.stay.load(Relaxed));
    f.mv(-2040, 1160);
    assert!(
        f.r.shared.stay.load(Relaxed),
        "not toggled back by the same push"
    );
    // A corner with no action does nothing.
    f.mv(100, 100);
    f.mv(2559, 0);
    f.mv(2600, -50);
    assert_eq!(f.r.owner(), LOCAL_OWNER);
}

#[test]
fn near_an_edge_to_another_pc_its_name_shows() {
    let mut f = fixture(64);
    let mut o = opts();
    o.edge_hint = true;
    f.r.handle(RouterCommand::SetOptions(o));
    f.mv(1200, 600);
    assert!(f.events.try_recv().is_err(), "nothing in the middle");
    f.mv(2530, 600);
    assert_eq!(
        f.events.try_recv().unwrap(),
        RouterEvent::EdgeHint(Some(EdgeHint {
            to: 1,
            side: Side::Right,
            at: (2559, 600)
        }))
    );
    f.mv(2531, 610);
    assert!(f.events.try_recv().is_err(), "a small step doesn't move it");
    f.mv(2531, 700);
    assert!(matches!(
        f.events.try_recv().unwrap(),
        RouterEvent::EdgeHint(Some(EdgeHint {
            at: (2559, 700),
            ..
        }))
    ));
    // The left screen's left edge leads nowhere.
    f.mv(-1900, 500);
    assert_eq!(f.events.try_recv().unwrap(), RouterEvent::EdgeHint(None));
    assert!(f.events.try_recv().is_err());
}

#[test]
fn typing_on_all_pcs_types_here_and_there() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    let a = hid::letter(b'A').unwrap();
    let s = hid::letter(b'S').unwrap();
    // The hotkey turns it on (and is swallowed).
    assert!(
        press(&mut f, &[hid::LEFT_CTRL, hid::LEFT_ALT, hid::LEFT_SHIFT, a])
            .iter()
            .any(|swallowed| *swallowed)
    );
    assert!(f.r.shared.broadcast.load(Relaxed));
    assert_eq!(
        f.events.try_recv().unwrap(),
        RouterEvent::BroadcastChanged(true)
    );
    f.drain();
    // A key: typed here (not swallowed) and sent to the laptop.
    assert!(!f.r.on_key(s, false));
    assert!(!f.r.on_key(s, true));
    let sent = f.drain();
    assert_eq!(
        sent.iter()
            .filter(|m| matches!(m, OutMsg::Input(InputEvent::Key(k)) if k.code == s))
            .count(),
        2
    );
    // Off: the laptop lets go of everything.
    f.r.handle(RouterCommand::SetBroadcast(false));
    assert!(f.drain().iter().any(|m| matches!(m, OutMsg::ReleaseAll)));
    assert!(!f.r.on_key(s, false));
    assert!(f.drain().is_empty(), "only here again");
    f.r.on_key(s, true);
}

#[test]
fn a_pcs_key_mappings_apply_on_that_pc_only() {
    use flowkvm_protocol::keys::hid;
    let mut f = fixture(64);
    let mut rules = [PcRule::default(); MAX_TARGETS];
    rules[1].key_map = KeyMap::from_pairs([(hid::CAPS_LOCK, hid::LEFT_CTRL)]);
    f.r.handle(RouterCommand::SetRules(Box::new(rules)));
    // On this PC: Caps Lock is Caps Lock.
    assert!(!f.r.on_key(hid::CAPS_LOCK, false));
    assert!(!f.r.on_key(hid::CAPS_LOCK, true));
    // On the laptop: it types Ctrl, down and up.
    f.mv(2500, 600);
    f.mv(2570, 600);
    assert_eq!(f.r.owner(), 1);
    f.drain();
    assert!(f.r.on_key(hid::CAPS_LOCK, false));
    assert!(f.r.on_key(hid::CAPS_LOCK, true));
    let keys: Vec<(KeyCode, bool)> = f
        .drain()
        .into_iter()
        .filter_map(|m| match m {
            OutMsg::Input(InputEvent::Key(k)) => Some((k.code, k.up)),
            _ => None,
        })
        .collect();
    assert_eq!(keys, vec![(hid::LEFT_CTRL, false), (hid::LEFT_CTRL, true)]);
    assert_eq!(
        crate::hotkey::key_by_name("Caps Lock"),
        Some(hid::CAPS_LOCK)
    );
    assert_eq!(crate::hotkey::key_by_name("altgr"), Some(hid::RIGHT_ALT));
    assert_eq!(crate::hotkey::key_by_name("f5"), hid::function(5));
}
