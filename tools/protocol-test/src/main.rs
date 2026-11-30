//! `flowkvm-protocol-test` — randomized round trips, mutation fuzzing and codec throughput.
//!
//! ```text
//! flowkvm-protocol-test [roundtrip|fuzz|throughput|golden|all] [N]
//! ```
//! Exits non-zero on any mismatch or panic.

use flowkvm_protocol::*;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.byte())
    }
    fn string(&mut self, max: usize) -> String {
        let n = (self.next() as usize) % (max + 1);
        (0..n)
            .map(|_| char::from_u32(0x20 + (self.next() % 0x2000) as u32).unwrap_or('x'))
            .collect::<String>()
            .chars()
            .scan(0usize, |len, c| {
                *len += c.len_utf8();
                (*len <= max).then_some(c)
            })
            .collect()
    }
}

fn random_message(r: &mut Rng) -> Message {
    match r.next() % 21 {
        0 => Message::Hello(Hello {
            min_version: 1,
            max_version: 1,
            role: if r.next().is_multiple_of(2) {
                Role::Host
            } else {
                Role::Client
            },
            machine_id: r.bytes(),
            nonce: r.bytes(),
            name: r.string(MAX_NAME_BYTES),
            app_version: r.string(16),
            purpose: (r.next() % 2) as u8,
        }),
        1 => Message::PairRequest(PairRequest {
            spake_msg: (0..r.next() % 64).map(|_| r.byte()).collect(),
            name: r.string(64),
        }),
        2 => Message::PairResponse(PairResponse {
            stage: 1 + (r.next() % 2) as u8,
            spake_msg: (0..r.next() % 64).map(|_| r.byte()).collect(),
            confirm: r.bytes(),
        }),
        3 => Message::Authenticate(Authenticate {
            session_id: r.next(),
            mac: r.bytes(),
        }),
        4 => Message::MouseMove(MouseMove {
            mode: if r.next().is_multiple_of(2) {
                MoveMode::Absolute
            } else {
                MoveMode::Relative
            },
            x: r.next() as i32,
            y: r.next() as i32,
        }),
        5 => Message::MouseButton(MouseButtonEvent {
            button: MouseButton::ALL[(r.next() % 5) as usize],
            down: r.next().is_multiple_of(2),
        }),
        6 => Message::MouseWheel(MouseWheel {
            axis: if r.next().is_multiple_of(2) {
                WheelAxis::Vertical
            } else {
                WheelAxis::Horizontal
            },
            delta: r.next() as i32,
            continuous: r.next().is_multiple_of(2),
        }),
        7 => {
            // Any slot that maps to a code (encoders only send representable keys).
            let code = loop {
                let slot = (r.next() % keys::KEY_SLOTS as u64) as u16;
                if let Some(c) = KeyCode::from_slot(slot) {
                    break c;
                }
            };
            Message::Key(KeyEvent {
                code,
                up: r.next().is_multiple_of(2),
                repeat: r.next().is_multiple_of(2),
            })
        }
        8 => Message::StateSnapshot(StateSnapshot {
            keys: r.bytes(),
            buttons: (r.next() % 32) as u8,
        }),
        16 => Message::KeyV1(LegacyKey {
            vk: (r.next() % 256) as u16,
            scan: (r.next() % 256) as u16,
            up: r.next().is_multiple_of(2),
            extended: r.next().is_multiple_of(2),
        }),
        17 => Message::StateSnapshotV1(LegacySnapshot {
            scan_bits: r.bytes(),
            vk_bits: r.bytes(),
            buttons: (r.next() % 32) as u8,
        }),
        18 => Message::MouseWheelV1(MouseWheel {
            axis: WheelAxis::Vertical,
            delta: r.next() as i32,
            continuous: false,
        }),
        19 => Message::LockState((r.next() % 8) as u8),
        20 => Message::PeerInfo(PeerInfo {
            os: Os::from_u8((r.next() % 4) as u8),
            caps: r.next() as u32,
            detail: r.string(64),
        }),
        9 => Message::Heartbeat { t_us: r.next() },
        10 => Message::HeartbeatAck {
            t_us: r.next(),
            stats: ClientStats {
                injected: r.next(),
                rejected_dup: r.next(),
                rejected_session: r.next(),
                inject_p50_us: r.next() as u32,
                inject_p95_us: r.next() as u32,
                inject_p99_us: r.next() as u32,
                held_keys: r.next() as u16,
                held_buttons: r.next() as u8,
            },
        },
        11 => Message::ScreenTopology(
            (0..r.next() % 6)
                .map(|_| MonitorInfo {
                    id: r.string(32),
                    x: r.next() as i32,
                    y: r.next() as i32,
                    width: 1 + (r.next() % 8000) as u32,
                    height: 1 + (r.next() % 8000) as u32,
                    dpi: (r.next() % 400) as u16,
                    primary: r.next().is_multiple_of(2),
                })
                .collect(),
        ),
        12 => Message::ClipboardUpdate(ClipboardUpdate {
            format: 1,
            data: r.string(2000).into_bytes(),
        }),
        13 => Message::ReleaseAll,
        14 => Message::Disconnect(DisconnectReason::UserRequested),
        _ => Message::Error(ErrorMsg {
            code: r.next() as u16,
            message: r.string(100),
        }),
    }
}

fn roundtrip(n: usize) -> Result<(), String> {
    let mut r = Rng(0xF10C_4B5D);
    let mut buf = Vec::new();
    for i in 0..n {
        let m = random_message(&mut r);
        buf.clear();
        encode_frame(r.next(), i as u64 + 1, &m, &mut buf);
        let (f, used) = decode_from_slice(&buf)
            .map_err(|e| format!("#{i} {:?}: {e}", m.msg_type()))?
            .ok_or("incomplete")?;
        if used != buf.len() || f.message != m {
            return Err(format!("#{i}: mismatch for {:?}", m.msg_type()));
        }
    }
    println!("roundtrip: {n} random messages OK");
    Ok(())
}

fn fuzz(n: usize) -> Result<(), String> {
    let mut r = Rng(0xDEAD_BEEF_1234);
    let (mut accepted, mut rejected, mut partial) = (0u64, 0u64, 0u64);
    let mut buf = Vec::new();
    for _ in 0..n {
        buf.clear();
        if r.next().is_multiple_of(4) {
            let len = (r.next() % 128) as usize;
            buf.extend((0..len).map(|_| r.byte()));
        } else {
            encode_frame(r.next(), r.next(), &random_message(&mut r), &mut buf);
            for _ in 0..1 + r.next() % 4 {
                let i = (r.next() as usize) % buf.len();
                buf[i] = r.byte();
            }
            if r.next().is_multiple_of(5) {
                buf.truncate((r.next() as usize) % buf.len());
            }
        }
        match std::panic::catch_unwind(|| decode_from_slice(&buf)) {
            Ok(Ok(Some(_))) => accepted += 1,
            Ok(Ok(None)) => partial += 1,
            Ok(Err(_)) => rejected += 1,
            Err(_) => return Err(format!("decoder panicked on {:02x?}", buf)),
        }
    }
    println!("fuzz: {n} inputs, no panics (accepted {accepted}, rejected {rejected}, incomplete {partial})");
    Ok(())
}

fn throughput(n: usize) {
    let m = Message::MouseMove(MouseMove {
        mode: MoveMode::Absolute,
        x: 1234,
        y: 567,
    });
    let mut buf = Vec::with_capacity(n * 33);
    let t = Instant::now();
    for i in 0..n {
        encode_frame(1, i as u64, &m, &mut buf);
    }
    let enc = t.elapsed();
    let t = Instant::now();
    let mut pos = 0;
    let mut count = 0;
    while let Ok(Some((_, used))) = decode_from_slice(&buf[pos..]) {
        pos += used;
        count += 1;
    }
    let dec = t.elapsed();
    println!(
        "throughput: mouse-move frame {} bytes; encode {:.1} ns/frame, decode {:.1} ns/frame ({count} frames)",
        HEADER_LEN + 9,
        enc.as_nanos() as f64 / n as f64,
        dec.as_nanos() as f64 / n as f64
    );
}

fn golden() {
    let mut b = Vec::new();
    encode_frame(
        7,
        1,
        &Message::MouseMove(MouseMove {
            mode: MoveMode::Absolute,
            x: -1920,
            y: 1080,
        }),
        &mut b,
    );
    println!(
        "golden INPUT_MOUSE_MOVE: {}",
        b.iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

fn main() {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "all".into());
    let n: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(200_000);
    let res = match cmd.as_str() {
        "roundtrip" => roundtrip(n),
        "fuzz" => fuzz(n),
        "throughput" => {
            throughput(n);
            Ok(())
        }
        "golden" => {
            golden();
            Ok(())
        }
        "all" => roundtrip(n).and_then(|_| fuzz(n)).map(|_| {
            throughput(n.max(1_000_000));
            golden();
        }),
        _ => Err(format!("unknown command {cmd}")),
    };
    if let Err(e) = res {
        eprintln!("FAIL: {e}");
        std::process::exit(1);
    }
}
