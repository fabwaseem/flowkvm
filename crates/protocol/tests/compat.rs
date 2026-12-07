//! Protocol compatibility tests: golden byte vectors and round trips.
//! Changing any golden vector is a wire-format break and requires a protocol version bump.

use flowkvm_protocol::*;

fn encode(session: u64, seq: u64, m: &Message) -> Vec<u8> {
    let mut v = Vec::new();
    encode_frame(session, seq, m, &mut v);
    v
}

fn roundtrip(m: Message) {
    let bytes = encode(0x1122334455667788, 42, &m);
    let (frame, used) = decode_from_slice(&bytes).unwrap().unwrap();
    assert_eq!(used, bytes.len());
    assert_eq!(frame.session_id, 0x1122334455667788);
    assert_eq!(frame.seq, 42);
    assert_eq!(frame.message, m);
}

#[test]
fn golden_mouse_move() {
    let m = Message::MouseMove(MouseMove {
        mode: MoveMode::Absolute,
        x: -1920,
        y: 1080,
    });
    let bytes = encode(7, 1, &m);
    #[rustfmt::skip]
    let expected: Vec<u8> = vec![
        1, 0x10, 0, 0,             // version, type, flags
        9, 0, 0, 0,                // payload_len
        7, 0, 0, 0, 0, 0, 0, 0,    // session
        1, 0, 0, 0, 0, 0, 0, 0,    // seq
        0,                         // mode
        0x80, 0xf8, 0xff, 0xff,    // x = -1920
        0x38, 0x04, 0, 0,          // y = 1080
    ];
    assert_eq!(bytes, expected);
}

#[test]
fn golden_key_protocol_1() {
    let m = Message::KeyV1(LegacyKey {
        vk: 0x2E,
        scan: 0x53,
        up: true,
        extended: true,
    });
    let bytes = encode(1, 2, &m);
    assert_eq!(&bytes[..2], &[1, 0x13]);
    assert_eq!(&bytes[4..8], &[5, 0, 0, 0]);
    assert_eq!(&bytes[24..], &[0x2E, 0, 0x53, 0, 0b11]);
}

#[test]
fn golden_key_protocol_2() {
    let m = Message::Key(KeyEvent {
        code: keys::hid::DELETE,
        up: true,
        repeat: false,
    });
    let bytes = encode(1, 2, &m);
    // Same frame version; new type 0x15; page 0x0007, usage 0x004C, flags up.
    assert_eq!(&bytes[..2], &[1, 0x15]);
    assert_eq!(&bytes[4..8], &[5, 0, 0, 0]);
    assert_eq!(&bytes[24..], &[0x07, 0, 0x4C, 0, 0b01]);
}

#[test]
fn golden_lock_state_and_wheel_ex() {
    let b = encode(
        1,
        1,
        &Message::LockState(keys::lock::CAPS | keys::lock::NUM),
    );
    assert_eq!(&b[..2], &[1, 0x18]);
    assert_eq!(&b[24..], &[0b011]);
    let w = encode(
        1,
        2,
        &Message::MouseWheel(MouseWheel {
            axis: WheelAxis::Vertical,
            delta: 30,
            continuous: true,
        }),
    );
    assert_eq!(&w[..2], &[1, 0x17]);
    assert_eq!(&w[24..], &[0, 30, 0, 0, 0, 1]);
}

#[test]
fn golden_button_wheel_release() {
    let b = encode(
        1,
        3,
        &Message::MouseButton(MouseButtonEvent {
            button: MouseButton::X2,
            down: true,
        }),
    );
    assert_eq!(&b[24..], &[5, 1]);
    let w = encode(
        1,
        4,
        &Message::MouseWheelV1(MouseWheel {
            axis: WheelAxis::Horizontal,
            delta: -120,
            continuous: false,
        }),
    );
    assert_eq!(&w[..2], &[1, 0x12]);
    assert_eq!(&w[24..], &[1, 0x88, 0xff, 0xff, 0xff]);
    let r = encode(1, 5, &Message::ReleaseAll);
    assert_eq!(r.len(), HEADER_LEN);
    assert_eq!(r[1], 0x40);
}

#[test]
fn header_is_24_bytes_and_type_ids_are_stable() {
    assert_eq!(HEADER_LEN, 24);
    let ids: Vec<u8> = MessageType::ALL.iter().map(|t| *t as u8).collect();
    assert_eq!(
        ids,
        vec![
            0x01, 0x02, 0x03, 0x04, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x20,
            0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x30,
            0x31, 0x40, 0x41, 0x42, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
            0x5A, 0x5B, 0x5C
        ]
    );
}

#[test]
fn roundtrip_all_messages() {
    roundtrip(Message::DeviceStatus(DeviceStatus {
        battery: Some(76),
        charging: true,
        wifi: None,
        macs: vec![[1, 2, 3, 4, 5, 6], [0xa, 0xb, 0xc, 0xd, 0xe, 0xf]],
        idle_s: Some(12),
    }));
    roundtrip(Message::DeviceStatus(DeviceStatus::default()));
    roundtrip(Message::LockScreen);
    roundtrip(Message::KeepAwake);
    roundtrip(Message::PointerHere(true));
    roundtrip(Message::PointerHere(false));
    roundtrip(Message::FindPointer);
    roundtrip(Message::MicControl(true));
    roundtrip(Message::CamControl(false));
    roundtrip(Message::CamFrame {
        width: 1280,
        height: 720,
        jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
    });
    roundtrip(Message::MicAudio {
        rate: 48_000,
        channels: 1,
        pcm: vec![1, 0, 2, 0],
    });
    roundtrip(Message::Power(flowkvm_protocol::PowerAction::Restart));
    roundtrip(Message::SettingSync {
        name: "two_way".into(),
        on: true,
    });
    roundtrip(Message::Arrangement {
        host: vec![MonitorInfo {
            id: "H1".into(),
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            dpi: 96,
            primary: true,
        }],
        yours: vec![(2560, 100, 1920, 1200)],
    });
    roundtrip(Message::Audio {
        rate: 48_000,
        channels: 2,
        pcm: vec![1, 2, 3, 4],
    });
    roundtrip(Message::Gamepad(GamepadState {
        index: 1,
        buttons: 0x1001,
        left_trigger: 255,
        right_trigger: 3,
        lx: -32768,
        ly: 32767,
        rx: -1,
        ry: 0,
    }));
    roundtrip(Message::Hello(Hello {
        min_version: 1,
        max_version: 1,
        role: Role::Client,
        machine_id: [9; 16],
        nonce: [3; 32],
        name: "LAPTOP-Ü".into(),
        app_version: "0.1.0".into(),
        purpose: 0,
    }));
    roundtrip(Message::Hello(Hello {
        min_version: 1,
        max_version: 1,
        role: Role::Client,
        machine_id: [9; 16],
        nonce: [3; 32],
        name: "LAPTOP".into(),
        app_version: "0.3.0".into(),
        purpose: PURPOSE_TRANSFER,
    }));
    roundtrip(Message::ClipOffer(ClipOffer {
        id: 77,
        kind: ClipKind::Files,
        total: 12345,
        text: String::new(),
        entries: vec![
            ClipEntry {
                path: "Photos".into(),
                size: 0,
                dir: true,
            },
            ClipEntry {
                path: "Photos/ünï cødé.jpg".into(),
                size: 12345,
                dir: false,
            },
        ],
    }));
    roundtrip(Message::ClipOffer(ClipOffer {
        id: 78,
        kind: ClipKind::Image,
        total: 3,
        text: "cell text".into(),
        entries: vec![ClipEntry {
            path: "image.png".into(),
            size: 3,
            dir: false,
        }],
    }));
    roundtrip(Message::ClipChunk {
        id: 77,
        data: vec![1, 2, 3],
    });
    roundtrip(Message::ClipDone { id: 77 });
    roundtrip(Message::ClipCancel {
        id: 77,
        reason: cancel_reason::SUPERSEDED,
    });
    roundtrip(Message::PairRequest(PairRequest {
        spake_msg: vec![1, 2, 3, 4, 5],
        name: "laptop".into(),
    }));
    roundtrip(Message::PairResponse(PairResponse {
        stage: 1,
        spake_msg: vec![7; 33],
        confirm: [1; 32],
    }));
    roundtrip(Message::Authenticate(Authenticate {
        session_id: u64::MAX,
        mac: [0xAB; 32],
    }));
    roundtrip(Message::MouseMove(MouseMove {
        mode: MoveMode::Relative,
        x: -3,
        y: 7,
    }));
    for b in MouseButton::ALL {
        for down in [true, false] {
            roundtrip(Message::MouseButton(MouseButtonEvent { button: b, down }));
        }
    }
    roundtrip(Message::MouseWheel(MouseWheel {
        axis: WheelAxis::Vertical,
        delta: 240,
        continuous: false,
    }));
    roundtrip(Message::MouseWheelV1(MouseWheel {
        axis: WheelAxis::Horizontal,
        delta: -15,
        continuous: false,
    }));
    roundtrip(Message::KeyV1(LegacyKey {
        vk: 0x41,
        scan: 0x1E,
        up: false,
        extended: false,
    }));
    roundtrip(Message::Key(KeyEvent {
        code: keys::hid::RIGHT_ALT,
        up: false,
        repeat: true,
    }));
    roundtrip(Message::Key(KeyEvent::down(KeyCode::new(
        keys::PAGE_CONSUMER,
        0xCD,
    ))));
    let mut snap = StateSnapshot::default();
    snap.set_slot(keys::hid::RIGHT_CTRL.slot().unwrap());
    snap.set_slot(KeyCode::new(keys::PAGE_CONSUMER, 0xCD).slot().unwrap());
    snap.buttons = MouseButton::Left.bit() | MouseButton::X2.bit();
    roundtrip(Message::StateSnapshot(snap));
    let mut legacy = LegacySnapshot::default();
    legacy.set(0x11D);
    legacy.set(512 + 0xB3);
    legacy.buttons = MouseButton::Right.bit();
    roundtrip(Message::StateSnapshotV1(legacy));
    roundtrip(Message::LockState(keys::lock::SCROLL));
    roundtrip(Message::PeerInfo(PeerInfo {
        os: Os::Macos,
        caps: caps::INJECT | caps::CLIPBOARD_TEXT,
        detail: "Accessibility permission is off".into(),
    }));
    roundtrip(Message::Heartbeat { t_us: 123456789 });
    roundtrip(Message::HeartbeatAck {
        t_us: 5,
        stats: ClientStats {
            injected: 1,
            rejected_dup: 2,
            rejected_session: 3,
            inject_p50_us: 4,
            inject_p95_us: 5,
            inject_p99_us: 6,
            held_keys: 7,
            held_buttons: 8,
        },
    });
    roundtrip(Message::ScreenTopology(vec![
        MonitorInfo {
            id: r"\\.\DISPLAY1".into(),
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            dpi: 96,
            primary: true,
        },
        MonitorInfo {
            id: r"\\.\DISPLAY2".into(),
            x: -1920,
            y: -200,
            width: 1920,
            height: 1080,
            dpi: 144,
            primary: false,
        },
    ]));
    roundtrip(Message::ClipboardUpdate(ClipboardUpdate {
        format: 1,
        data: "héllo clipboard".as_bytes().to_vec(),
    }));
    roundtrip(Message::ReleaseAll);
    roundtrip(Message::SwapRoles);
    roundtrip(Message::ClipFetch { id: 7, index: 3 });
    roundtrip(Message::ClipPartEnd { id: 7, index: 3 });
    roundtrip(Message::ClipPart {
        id: 7,
        index: 3,
        data: vec![1, 2, 3],
    });
    roundtrip(Message::Disconnect(DisconnectReason::UserRequested));
    roundtrip(Message::Error(ErrorMsg {
        code: error_code::NOT_PAIRED,
        message: "not paired".into(),
    }));
}

#[test]
fn rejects_bad_version_flags_type() {
    let mut b = encode(1, 1, &Message::ReleaseAll);
    b[0] = 2;
    assert_eq!(
        decode_from_slice(&b).unwrap_err(),
        ProtocolError::UnsupportedVersion(2)
    );
    let mut b = encode(1, 1, &Message::ReleaseAll);
    b[2] = 1;
    assert!(matches!(
        decode_from_slice(&b).unwrap_err(),
        ProtocolError::ReservedFlags(1)
    ));
    let mut b = encode(1, 1, &Message::ReleaseAll);
    b[1] = 0x99;
    assert_eq!(
        decode_from_slice(&b).unwrap_err(),
        ProtocolError::UnknownType(0x99)
    );
}

#[test]
fn rejects_wrong_exact_length_before_payload() {
    // A key frame claiming a 6-byte payload must be rejected from the header alone.
    let mut h = [0u8; HEADER_LEN];
    Header {
        version: 1,
        msg_type: MessageType::InputKey,
        flags: 0,
        payload_len: 6,
        session_id: 1,
        seq: 1,
    }
    .encode(&mut h);
    assert!(matches!(
        Header::decode(&h).unwrap_err(),
        ProtocolError::BadLength { .. }
    ));
}

#[test]
fn rejects_oversized_payload_without_allocation() {
    let mut h = [0u8; HEADER_LEN];
    Header {
        version: 1,
        msg_type: MessageType::ClipboardUpdate,
        flags: 0,
        payload_len: MAX_PAYLOAD + 1,
        session_id: 1,
        seq: 1,
    }
    .encode(&mut h);
    assert!(matches!(
        Header::decode(&h).unwrap_err(),
        ProtocolError::PayloadTooLarge { .. }
    ));
    let mut h2 = [0u8; HEADER_LEN];
    Header {
        version: 1,
        msg_type: MessageType::Hello,
        flags: 0,
        payload_len: 100_000,
        session_id: 0,
        seq: 1,
    }
    .encode(&mut h2);
    assert!(Header::decode(&h2).is_err());
}

#[test]
fn rejects_invalid_field_values() {
    let mut b = encode(
        1,
        1,
        &Message::MouseButton(MouseButtonEvent {
            button: MouseButton::Left,
            down: true,
        }),
    );
    b[24] = 9; // no such button
    assert!(decode_from_slice(&b).is_err());

    let mut b = encode(
        1,
        1,
        &Message::KeyV1(LegacyKey {
            vk: 1,
            scan: 1,
            up: false,
            extended: false,
        }),
    );
    b[28] = 0x80; // unknown key flag
    assert!(decode_from_slice(&b).is_err());

    let mut b = encode(1, 1, &Message::Key(KeyEvent::down(keys::hid::SPACE)));
    b[28] = 0x80; // unknown key flag
    assert!(decode_from_slice(&b).is_err());
    let mut b = encode(1, 1, &Message::Key(KeyEvent::down(keys::hid::SPACE)));
    b[24] = 0x42; // page 0x0042: not supported
    assert!(decode_from_slice(&b).is_err());
    let mut b = encode(1, 1, &Message::LockState(0));
    b[24] = 0x08;
    assert!(decode_from_slice(&b).is_err());

    let mut b = encode(
        1,
        1,
        &Message::ClipboardUpdate(ClipboardUpdate {
            format: 1,
            data: vec![b'a', b'b'],
        }),
    );
    let n = b.len();
    b[n - 1] = 0xff; // invalid utf-8
    assert_eq!(
        decode_from_slice(&b).unwrap_err(),
        ProtocolError::InvalidUtf8
    );
}

#[test]
fn rejects_trailing_and_truncated_payloads() {
    // Error message with inner length shorter than payload_len => trailing bytes.
    let mut b = encode(
        0,
        1,
        &Message::Error(ErrorMsg {
            code: 1,
            message: "abc".into(),
        }),
    );
    b[26] = 2; // inner string length 3 -> 2
    assert_eq!(
        decode_from_slice(&b).unwrap_err(),
        ProtocolError::TrailingBytes
    );
    b[26] = 9; // longer than available
    assert_eq!(decode_from_slice(&b).unwrap_err(), ProtocolError::Truncated);
}

#[test]
fn streaming_decode_handles_partial_and_concatenated_frames() {
    let mut buf = Vec::new();
    for i in 1..=100u64 {
        encode_frame(
            9,
            i,
            &Message::MouseMove(MouseMove {
                mode: MoveMode::Absolute,
                x: i as i32,
                y: -(i as i32),
            }),
            &mut buf,
        );
    }
    // Feed byte-by-byte prefix growth: decoder must never mis-parse a partial frame.
    let mut pos = 0;
    let mut seen = 0u64;
    let mut avail = 0;
    while pos < buf.len() {
        avail = (avail + 7).min(buf.len());
        while let Some((f, used)) = decode_from_slice(&buf[pos..avail]).unwrap() {
            seen += 1;
            assert_eq!(f.seq, seen);
            pos += used;
        }
    }
    assert_eq!(seen, 100);
}

/// A protocol 1 peer (0.3 and older, Windows codes) and a protocol 2 peer exchange the same
/// keys and state through the conversions.
#[test]
fn protocol_1_conversions() {
    // Left arrow: E0 4B.
    let legacy = LegacyKey {
        vk: 0x25,
        scan: 0x4B,
        up: false,
        extended: true,
    };
    let k = legacy.to_key().unwrap();
    assert_eq!(k.code, keys::hid::LEFT);
    // Sent to an old peer it becomes a scan-code key again (the VK isn't needed).
    match Message::Key(k).for_protocol(1).unwrap() {
        Message::KeyV1(l) => assert_eq!((l.scan, l.extended, l.up), (0x4B, true, false)),
        m => panic!("{m:?}"),
    }
    // Media keys go by VK.
    let play = KeyEvent::down(KeyCode::new(keys::PAGE_CONSUMER, 0xCD));
    match Message::Key(play).for_protocol(1).unwrap() {
        Message::KeyV1(l) => assert_eq!((l.vk, l.scan), (0xB3, 0)),
        m => panic!("{m:?}"),
    }
    // Protocol 2-only messages are never sent to old peers.
    assert!(Message::LockState(1).for_protocol(1).is_none());
    assert!(Message::PeerInfo(PeerInfo {
        os: Os::Windows,
        caps: 0,
        detail: String::new()
    })
    .for_protocol(1)
    .is_none());
    // Wheels lose only the continuous flag.
    let w = MouseWheel {
        axis: WheelAxis::Vertical,
        delta: 40,
        continuous: true,
    };
    assert_eq!(
        Message::MouseWheel(w).for_protocol(1),
        Some(Message::MouseWheelV1(w))
    );
    // Old messages received from an old peer convert to the internal form.
    assert_eq!(
        Message::KeyV1(legacy).as_input(),
        Some(InputEvent::Key(KeyEvent::down(keys::hid::LEFT)))
    );

    // Snapshots round-trip through the legacy form.
    let mut snap = StateSnapshot::default();
    for code in [
        keys::hid::LEFT_SHIFT,
        keys::hid::RIGHT_ALT,
        keys::hid::LEFT,
        keys::hid::PAUSE,
        KeyCode::new(keys::PAGE_CONSUMER, 0xE9),
    ] {
        snap.set_slot(code.slot().unwrap());
    }
    snap.buttons = MouseButton::Middle.bit();
    assert_eq!(snap.to_legacy().to_snapshot(), snap);
}

/// The input-session Hello stays byte-identical to 0.2 (no purpose byte), so older peers keep
/// accepting it; a transfer Hello adds exactly one trailing byte.
#[test]
fn hello_purpose_byte_only_for_transfer_connections() {
    let mut h = Hello {
        min_version: 1,
        max_version: 2,
        role: Role::Client,
        machine_id: [1; 16],
        nonce: [2; 32],
        name: "PC".into(),
        app_version: "0.3.0".into(),
        purpose: 0,
    };
    let plain = encode(0, 0, &Message::Hello(h.clone()));
    h.purpose = PURPOSE_TRANSFER;
    let transfer = encode(0, 0, &Message::Hello(h));
    assert_eq!(transfer.len(), plain.len() + 1);
    assert_eq!(*transfer.last().unwrap(), PURPOSE_TRANSFER);
}

#[test]
fn clip_offer_limits_are_enforced() {
    let mut bytes = encode(
        0,
        0,
        &Message::ClipOffer(ClipOffer {
            id: 1,
            kind: ClipKind::Files,
            total: 0,
            text: String::new(),
            entries: vec![],
        }),
    );
    // Corrupt the kind byte (header 24 + id 8).
    bytes[24 + 8] = 9;
    assert!(decode_from_slice(&bytes).is_err());
}
