//! `flowkvm-bench` — latency benchmarks and stress tests.
//!
//! ```text
//! flowkvm-bench pipeline   [--rates 125,500,1000,2000,4000,8000] [--seconds 3] [--load]
//! flowkvm-bench disconnect [--iterations 25]
//! flowkvm-bench native     [--samples 2000]        (Windows only; nudges the cursor 1 px)
//! flowkvm-bench all
//! ```
//!
//! `pipeline` drives the real router → session queue → TLS 1.3 over TCP loopback → client
//! reader → injector thread, and timestamps each event at "capture" (router entry) and at
//! "injection" (where SendInput would be called). It measures FlowKVM's software overhead on
//! one machine; it does not include the physical LAN hop (see network RTT in the dashboard).

mod native;

use flowkvm_core::harness::{wait_until, Harness, HarnessOptions};
use flowkvm_diagnostics::LatencyWindow;
use flowkvm_input_windows::{RawKey, RawMouse};
use flowkvm_protocol::{InputEvent, MouseButton};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

/// Sleep until `deadline` with sub-millisecond precision (sleep, then spin).
fn pace(deadline: Instant) {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let left = deadline - now;
        if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_micros(1000));
        } else {
            std::hint::spin_loop();
        }
    }
}

#[cfg(windows)]
fn cpu_time_us() -> u64 {
    flowkvm_input_windows::process_sample().cpu_time_us
}
#[cfg(not(windows))]
fn cpu_time_us() -> u64 {
    0
}

async fn pipeline(rates: &[u32], seconds: f64, load: bool) -> Result<(), String> {
    println!("\n== Pipeline latency: router → queue → TLS 1.3/TCP loopback → injector ==");
    println!(
        "{:>6} {:>8} {:>8} {:>6} {:>6} {:>8} {:>8} {:>8} {:>8} {:>7}",
        "Hz", "sent", "injected", "lost", "dup", "p50 µs", "p95 µs", "p99 µs", "max µs", "CPU %"
    );
    for &rate in rates {
        // A huge client monitor so every generated position is unique and never clamped.
        let h = Harness::start(HarnessOptions {
            client_monitor: (60_000, 60_000),
            session_timeout_ms: 5_000,
            ..Default::default()
        })
        .await?;
        h.enter_remote()?;
        let park = h.park();
        h.sink.events.lock().clear();
        let stop_load = Arc::new(AtomicBool::new(false));
        if load {
            let host = h.host.clone();
            let stop = stop_load.clone();
            tokio::spawn(async move {
                let blob: String = "x".repeat(256 * 1024);
                let mut i = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    i += 1;
                    flowkvm_core::host::on_local_clipboard(&host, format!("{i}{blob}"), None);
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            });
        }
        let router = h.router.clone();
        let total = (rate as f64 * seconds) as usize;
        let cpu0 = cpu_time_us();
        let wall0 = Instant::now();
        // Generator thread: deterministic raster so each target position is unique.
        let sent: HashMap<(i32, i32), Instant> = tokio::task::spawn_blocking(move || {
            let mut sent = HashMap::with_capacity(total);
            let period = Duration::from_secs_f64(1.0 / rate as f64);
            let start = Instant::now();
            for i in 0..total {
                pace(start + period * i as u32);
                let (dx, dy) = if (i / 50_000) % 2 == 0 {
                    (1, 0)
                } else {
                    (0, 1)
                };
                let t = Instant::now();
                let mut r = router.0.lock();
                r.on_mouse(RawMouse::Move {
                    x: park.0 + dx,
                    y: park.1 + dy,
                });
                sent.insert(r.remote_pos(), t);
            }
            sent
        })
        .await
        .map_err(|e| e.to_string())?;
        let _ = wait_until("drain", Duration::from_secs(5), || {
            h.sink.events.lock().len() >= sent.len()
        })
        .await;
        let wall = wall0.elapsed();
        let cpu = (cpu_time_us() - cpu0) as f64 / wall.as_micros() as f64 * 100.0;
        stop_load.store(true, Ordering::Relaxed);
        let lat = LatencyWindow::new(1 << 20);
        let mut seen = std::collections::HashSet::new();
        let mut dup = 0;
        for (t, e) in h.sink.events.lock().iter() {
            if let InputEvent::Move(m) = e {
                if let Some(s) = sent.get(&(m.x, m.y)) {
                    if !seen.insert((m.x, m.y)) {
                        dup += 1;
                    }
                    lat.record(t.duration_since(*s));
                }
            }
        }
        let p = lat.percentiles();
        let lost = sent.len().saturating_sub(seen.len());
        println!(
            "{:>6} {:>8} {:>8} {:>6} {:>6} {:>8} {:>8} {:>8} {:>8} {:>7.1}",
            rate,
            sent.len(),
            seen.len(),
            lost,
            dup,
            p.p50_us,
            p.p95_us,
            p.p99_us,
            p.max_us,
            cpu
        );
        drop(h);
    }
    if load {
        println!("(with 256 KiB clipboard updates every 20 ms on the same connection)");
    }
    Ok(())
}

async fn disconnect(iterations: usize) -> Result<(), String> {
    println!("\n== Disconnect stress: hold keys/buttons, kill the connection, verify release ==");
    let h = Harness::start(HarnessOptions::default()).await?;
    let release = LatencyWindow::new(1024);
    let reconnect = LatencyWindow::new(1024);
    let mut stuck_total = 0;
    for i in 0..iterations {
        h.enter_remote()?;
        {
            let mut r = h.router.0.lock();
            for (vk, scan) in [(0xA2u16, 0x1Du16), (0xA0, 0x2A), (0x41, 0x1E), (0x5A, 0x2C)] {
                r.on_win_key(RawKey {
                    vk,
                    scan,
                    extended: false,
                    up: false,
                });
            }
            r.on_mouse(RawMouse::Button {
                button: if i % 2 == 0 {
                    MouseButton::Left
                } else {
                    MouseButton::Right
                },
                down: true,
                x: 0,
                y: 0,
            });
        }
        wait_until("held", Duration::from_secs(5), || {
            let p = h.sink.pressed();
            p.held_key_count() == 4 && p.held_button_count() == 1
        })
        .await?;
        let sid = h.client.hub.sessions.read().first().map(|s| s.session_id);
        let t = Instant::now();
        h.kill_connections();
        let ok = wait_until("release", Duration::from_secs(5), || {
            h.sink.pressed().is_empty()
        })
        .await
        .is_ok();
        // Use the injector's own timestamps (polling resolution on Windows is ~15.6 ms).
        if let Some(last) = h
            .sink
            .events
            .lock()
            .iter()
            .filter(|(at, _)| *at >= t)
            .map(|(at, _)| *at)
            .max()
        {
            release.record(last.duration_since(t));
        }
        if !ok {
            stuck_total += h.sink.pressed().held_key_count() as usize
                + h.sink.pressed().held_button_count() as usize;
        }
        wait_until("reconnect", Duration::from_secs(10), || {
            h.client
                .hub
                .sessions
                .read()
                .first()
                .is_some_and(|s| Some(s.session_id) != sid)
        })
        .await?;
        if let Some(s) = h.client.hub.sessions.read().first() {
            reconnect.record(s.since.duration_since(t));
        }
        // Release the host-side physical keys so the next iteration starts clean.
        let mut r = h.router.0.lock();
        for (vk, scan) in [(0xA2u16, 0x1Du16), (0xA0, 0x2A), (0x41, 0x1E), (0x5A, 0x2C)] {
            r.on_win_key(RawKey {
                vk,
                scan,
                extended: false,
                up: true,
            });
        }
        for b in [MouseButton::Left, MouseButton::Right] {
            r.on_mouse(RawMouse::Button {
                button: b,
                down: false,
                x: 0,
                y: 0,
            });
        }
    }
    let rp = release.percentiles();
    let cp = reconnect.percentiles();
    println!(
        "iterations {iterations}: stuck keys/buttons after disconnect: {stuck_total}\n\
         release after connection loss: p50 {} µs, p95 {} µs, max {} µs\n\
         reconnect (loss → new authenticated session): p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        rp.p50_us,
        rp.p95_us,
        rp.max_us,
        cp.p50_us as f64 / 1000.0,
        cp.p95_us as f64 / 1000.0,
        cp.max_us as f64 / 1000.0
    );
    if stuck_total > 0 {
        return Err(format!("{stuck_total} inputs stuck"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "all".into());
    let rates: Vec<u32> = arg(&args, "--rates", "125,500,1000,2000,4000,8000".to_string())
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    let seconds = arg(&args, "--seconds", 3.0f64);
    let iterations = arg(&args, "--iterations", 25usize);
    let samples = arg(&args, "--samples", 2000usize);
    let load = flag(&args, "--load");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let res = rt.block_on(async {
        match cmd.as_str() {
            "pipeline" => pipeline(&rates, seconds, load).await,
            "disconnect" => disconnect(iterations).await,
            "native" => native::run(samples),
            "all" => {
                pipeline(&rates, seconds, false).await?;
                pipeline(&[1000, 4000], seconds, true).await?;
                disconnect(iterations).await?;
                native::run(samples)
            }
            c => Err(format!("unknown command {c}")),
        }
    });
    if let Err(e) = res {
        eprintln!("FAIL: {e}");
        std::process::exit(1);
    }
}
