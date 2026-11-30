use super::*;
use flowkvm_protocol::keys::{hid, PAGE_CONSUMER};
use flowkvm_protocol::{MouseMove, MoveMode};

/// A keyboard-page key by HID usage.
fn key(usage: u16, up: bool) -> KeyEvent {
    KeyEvent {
        code: KeyCode::kb(usage),
        up,
        repeat: false,
    }
}
fn kmsg(usage: u16, up: bool) -> Message {
    Message::Key(key(usage, up))
}
fn slot(usage: u16) -> u16 {
    KeyCode::kb(usage).slot().unwrap()
}
fn btn(b: MouseButton, down: bool) -> Message {
    Message::MouseButton(MouseButtonEvent { button: b, down })
}

#[test]
fn key_press_release_tracking() {
    let mut s = RemoteInputState::new();
    s.apply(&InputEvent::Key(key(0x1E, false)));
    assert!(s.is_pressed(KeyCode::kb(0x1E)));
    // autorepeat keeps it pressed, does not double count
    s.apply(&InputEvent::Key(key(0x1E, false)));
    assert_eq!(s.held_key_count(), 1);
    s.apply(&InputEvent::Key(key(0x1E, true)));
    assert!(s.is_empty());
}

#[test]
fn left_and_right_modifiers_are_distinct() {
    let mut s = RemoteInputState::new();
    s.apply(&InputEvent::Key(KeyEvent::down(hid::RIGHT_CTRL)));
    assert!(s.is_pressed(hid::RIGHT_CTRL));
    assert!(!s.is_pressed(hid::LEFT_CTRL));
    let rel = s.release_all();
    assert_eq!(
        rel,
        vec![InputEvent::Key(KeyEvent::release(hid::RIGHT_CTRL))]
    );
}

#[test]
fn modifiers_are_released_last() {
    let mut s = RemoteInputState::new();
    s.apply(&InputEvent::Key(KeyEvent::down(hid::LEFT_CTRL)));
    s.apply(&InputEvent::Key(KeyEvent::down(hid::letter(b'C').unwrap())));
    s.apply(&InputEvent::Key(KeyEvent::down(hid::RIGHT_SHIFT)));
    let rel = s.release_all();
    let codes: Vec<KeyCode> = rel
        .iter()
        .map(|e| match e {
            InputEvent::Key(k) => k.code,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(codes[0], hid::letter(b'C').unwrap());
    assert!(codes[1..].iter().all(|c| c.is_modifier()));
}

#[test]
fn mouse_buttons_tracking_and_release_all() {
    let mut s = RemoteInputState::new();
    for b in MouseButton::ALL {
        s.apply(&InputEvent::Button(MouseButtonEvent {
            button: b,
            down: true,
        }));
    }
    s.apply(&InputEvent::Key(KeyEvent::down(KeyCode::new(
        PAGE_CONSUMER,
        0xCD,
    ))));
    assert_eq!(s.held_button_count(), 5);
    assert_eq!(s.held_key_count(), 1);
    let rel = s.release_all();
    assert_eq!(rel.len(), 6);
    assert!(rel.iter().all(|e| match e {
        InputEvent::Button(b) => !b.down,
        InputEvent::Key(k) => k.up,
        _ => false,
    }));
    assert!(s.is_empty());
    assert!(s.release_all().is_empty(), "release_all is idempotent");
}

#[test]
fn snapshot_roundtrip_and_reconcile_only_releases() {
    let mut s = RemoteInputState::new();
    s.apply(&InputEvent::Key(key(0x1E, false)));
    s.apply(&InputEvent::Key(key(0x1F, false)));
    s.apply(&InputEvent::Button(MouseButtonEvent {
        button: MouseButton::Left,
        down: true,
    }));
    let snap = s.snapshot();
    assert!(snap.contains_slot(slot(0x1E)));
    assert!(snap.contains_button(MouseButton::Left));

    // Authority says only 0x1F and a key we don't hold (0x20) are down.
    let mut auth = StateSnapshot::default();
    auth.set_slot(slot(0x1F));
    auth.set_slot(slot(0x20));
    let rel = s.reconcile(&auth);
    assert_eq!(rel.len(), 2); // releases 0x1E and Left; never presses 0x20
    assert!(s.is_pressed(KeyCode::kb(0x1F)));
    assert!(!s.is_pressed(KeyCode::kb(0x20)));
    assert!(!s.is_button_down(MouseButton::Left));
}

#[test]
fn sequence_validation() {
    let mut v = SequenceValidator::new();
    assert_eq!(v.check(5, 1), SeqVerdict::WrongSession, "no session yet");
    v.reset(5);
    assert_eq!(v.check(5, 1), SeqVerdict::Accept);
    assert_eq!(v.check(5, 2), SeqVerdict::Accept);
    assert_eq!(v.check(5, 2), SeqVerdict::Duplicate);
    assert_eq!(v.check(5, 1), SeqVerdict::Duplicate);
    assert_eq!(v.check(5, 5), SeqVerdict::AcceptWithGap(2));
    assert_eq!(v.check(6, 6), SeqVerdict::WrongSession);
    assert_eq!(v.duplicates, 2);
    assert_eq!(v.gaps, 2);
}

#[test]
fn receiver_rejects_duplicates_without_injecting() {
    let mut r = ReceiverSession::new();
    r.begin(77);
    assert_eq!(
        r.on_frame(77, 1, &kmsg(0x1E, false)),
        ReceiverAction::Inject(vec![InputEvent::Key(key(0x1E, false))])
    );
    assert_eq!(
        r.on_frame(77, 1, &kmsg(0x1E, false)),
        ReceiverAction::Rejected(SeqVerdict::Duplicate)
    );
    assert_eq!(r.state.held_key_count(), 1);
}

#[test]
fn stale_session_events_never_apply_to_new_session() {
    let mut r = ReceiverSession::new();
    r.begin(1);
    r.on_frame(1, 1, &kmsg(0x1E, false));
    r.on_frame(1, 2, &btn(MouseButton::Left, true));
    // reconnect: new session. Old holdings are released by begin().
    let released = r.begin(2);
    assert_eq!(released.len(), 2);
    assert!(r.state.is_empty());
    // A late frame from session 1 (even with a high seq) is rejected.
    assert_eq!(
        r.on_frame(1, 99, &kmsg(0x30, false)),
        ReceiverAction::Rejected(SeqVerdict::WrongSession)
    );
    assert!(r.state.is_empty());
    // Session 2 works, seq restarted.
    assert!(matches!(
        r.on_frame(2, 1, &kmsg(0x30, false)),
        ReceiverAction::Inject(_)
    ));
}

#[test]
fn disconnect_releases_everything() {
    let mut r = ReceiverSession::new();
    r.begin(9);
    let mut seq = 0;
    for usage in [0xE0, 0xE1, 0xE2, 0x04] {
        seq += 1;
        r.on_frame(9, seq, &kmsg(usage, false));
    }
    seq += 1;
    r.on_frame(9, seq, &btn(MouseButton::Right, true));
    let rel = r.end();
    assert_eq!(rel.len(), 5);
    assert!(r.state.is_empty());
    assert!(!r.is_active());
    // Frames after end are rejected.
    assert!(matches!(
        r.on_frame(9, seq + 1, &kmsg(0x1E, false)),
        ReceiverAction::Rejected(_)
    ));
}

#[test]
fn release_all_message_and_snapshot_message() {
    let mut r = ReceiverSession::new();
    r.begin(3);
    r.on_frame(3, 1, &kmsg(0x1E, false));
    r.on_frame(3, 2, &kmsg(0x1F, false));
    let mut snap = StateSnapshot::default();
    snap.set_slot(slot(0x1F));
    match r.on_frame(3, 3, &Message::StateSnapshot(snap)) {
        ReceiverAction::Inject(ev) => assert_eq!(ev.len(), 1),
        other => panic!("{other:?}"),
    }
    match r.on_frame(3, 4, &Message::ReleaseAll) {
        ReceiverAction::Inject(ev) => assert_eq!(ev.len(), 1),
        other => panic!("{other:?}"),
    }
    assert!(r.state.is_empty());
    assert_eq!(
        r.on_frame(3, 5, &Message::Heartbeat { t_us: 1 }),
        ReceiverAction::PassThrough
    );
    assert!(matches!(
        r.on_frame(
            3,
            6,
            &Message::MouseMove(MouseMove {
                mode: MoveMode::Absolute,
                x: 1,
                y: 1
            })
        ),
        ReceiverAction::Inject(_)
    ));
}

#[test]
fn ownership_routes_release_to_press_owner() {
    let mut o = OwnershipTracker::new();
    let down = key(0xE0, false);
    let up = key(0xE0, true);
    // Ctrl pressed while local
    assert_eq!(o.route_key(&down, LOCAL_OWNER), LOCAL_OWNER);
    // control moves to remote 1; autorepeat and release still go local
    assert_eq!(o.route_key(&down, 1), LOCAL_OWNER);
    assert_eq!(o.route_key(&up, 1), LOCAL_OWNER);
    // a key pressed on remote, released after switching back to local, goes to remote
    assert_eq!(o.route_key(&key(0x1E, false), 1), 1);
    assert!(o.owns_anything(1));
    assert!(o.snapshot_for(1).contains_slot(slot(0x1E)));
    assert!(o.is_held(KeyCode::kb(0x1E)));
    assert_eq!(o.route_key(&key(0x1E, true), LOCAL_OWNER), 1);
    assert!(!o.owns_anything(1));
}

#[test]
fn ownership_buttons_and_clear() {
    let mut o = OwnershipTracker::new();
    let ld = MouseButtonEvent {
        button: MouseButton::Left,
        down: true,
    };
    let lu = MouseButtonEvent {
        button: MouseButton::Left,
        down: false,
    };
    assert_eq!(o.route_button(&ld, 2), 2);
    assert!(o.any_button_held());
    o.clear_owner(2);
    assert!(!o.any_button_held());
    // unmatched release goes to current owner
    assert_eq!(o.route_button(&lu, LOCAL_OWNER), LOCAL_OWNER);
}

#[test]
fn watchdog_fires_once_after_timeout() {
    let t0 = Instant::now();
    let mut w = Watchdog::new(Duration::from_millis(1500), t0);
    assert!(
        !w.check(t0 + Duration::from_secs(10)),
        "disarmed never fires"
    );
    w.arm(t0);
    assert!(!w.check(t0 + Duration::from_millis(1000)));
    w.feed(t0 + Duration::from_millis(1000));
    assert!(!w.check(t0 + Duration::from_millis(2000)));
    assert_eq!(
        w.remaining(t0 + Duration::from_millis(2000)),
        Some(Duration::from_millis(500))
    );
    assert!(w.check(t0 + Duration::from_millis(2500)));
    assert!(!w.check(t0 + Duration::from_millis(3000)), "fires once");
}

#[test]
fn randomized_sessions_never_leave_keys_after_end() {
    // Deterministic pseudo-random sequence of presses, duplicates and session changes.
    let mut r = ReceiverSession::new();
    let mut x: u64 = 0x9E3779B97F4A7C15;
    let mut session = 1u64;
    let mut seq = 0u64;
    r.begin(session);
    for _ in 0..20_000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        match x % 10 {
            0 => {
                session += 1;
                seq = 0;
                r.begin(session);
                assert!(r.state.is_empty());
            }
            1 => {
                // replay an old seq
                let _ = r.on_frame(session, seq.saturating_sub(1), &kmsg(0x10, false));
            }
            _ => {
                seq += 1;
                let usage = ((x >> 8) % 0x60) as u16 + 4;
                let up = (x >> 20) & 1 == 1;
                let m = if (x >> 24).is_multiple_of(4) {
                    btn(MouseButton::ALL[((x >> 30) % 5) as usize], !up)
                } else {
                    kmsg(usage, up)
                };
                let _ = r.on_frame(session, seq, &m);
            }
        }
    }
    r.end();
    assert!(r.state.is_empty());
}

#[test]
fn protocol_1_snapshot_is_reconciled_too() {
    let mut r = ReceiverSession::new();
    r.begin(4);
    r.on_frame(4, 1, &Message::Key(KeyEvent::down(hid::LEFT)));
    r.on_frame(4, 2, &Message::Key(KeyEvent::down(hid::LEFT_SHIFT)));
    // An old host's snapshot says only Left Shift (scan 0x2A) is down.
    let mut legacy = flowkvm_protocol::LegacySnapshot::default();
    legacy.set(0x2A);
    match r.on_frame(4, 3, &Message::StateSnapshotV1(legacy)) {
        ReceiverAction::Inject(ev) => {
            assert_eq!(ev, vec![InputEvent::Key(KeyEvent::release(hid::LEFT))])
        }
        other => panic!("{other:?}"),
    }
}
