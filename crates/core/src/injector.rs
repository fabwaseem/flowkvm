//! Client injector thread: owns the authoritative [`ReceiverSession`], performs injection and
//! runs the watchdog. It never depends on the network to release keys: the watchdog fires
//! from `recv_timeout` even if every network task is wedged.

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use flowkvm_diagnostics::{Counter, LatencyWindow};
use flowkvm_protocol::{ClientStats, InputEvent, Message};
use flowkvm_state::{ReceiverAction, ReceiverSession, SeqVerdict, Watchdog};
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Where injected events go (SendInput on Windows, a recorder in tests).
pub trait InputSink: Send + 'static {
    /// Returns the number of events accepted.
    fn inject(&mut self, events: &[InputEvent]) -> usize;
    fn refresh_desktop(&mut self) {}
    /// Toggle Caps/Num/Scroll lock to match `want` ([`flowkvm_protocol::keys::lock`] bits).
    fn sync_locks(&mut self, _want: u8) {}
}

pub enum InjectCmd {
    Begin(u64),
    Frame {
        session: u64,
        seq: u64,
        msg: Message,
        received: Instant,
    },
    /// A non-input frame (heartbeat, clipboard…): advances sequence + feeds watchdog.
    Seen {
        session: u64,
        seq: u64,
    },
    End(u64),
    /// Emergency: release everything now but keep the session.
    ReleaseNow,
    RefreshDesktop,
    Shutdown,
}

#[derive(Default)]
pub struct InjectStats {
    pub injected: Counter,
    pub rejected_dup: Counter,
    pub rejected_session: Counter,
    pub seq_gaps: Counter,
    pub watchdog_releases: Counter,
    pub release_events: Counter,
    pub inject_failures: Counter,
    pub held_keys: AtomicU16,
    pub held_buttons: AtomicU8,
    /// Frame decoded → SendInput returned, µs.
    pub latency: LatencyWindow,
}

impl InjectStats {
    pub fn new() -> Self {
        Self {
            latency: LatencyWindow::new(4096),
            ..Default::default()
        }
    }

    pub fn to_client_stats(&self) -> ClientStats {
        let p = self.latency.percentiles();
        ClientStats {
            injected: self.injected.get(),
            rejected_dup: self.rejected_dup.get(),
            rejected_session: self.rejected_session.get(),
            inject_p50_us: p.p50_us,
            inject_p95_us: p.p95_us,
            inject_p99_us: p.p99_us,
            held_keys: self.held_keys.load(Relaxed),
            held_buttons: self.held_buttons.load(Relaxed),
        }
    }
}

pub struct InjectorThread {
    tx: Sender<InjectCmd>,
    join: Option<std::thread::JoinHandle<()>>,
    pub stats: Arc<InjectStats>,
}

/// Capacity of the network→injector queue. Overflow means injection is stuck; the network
/// side then ends the session (which releases everything).
pub const INJECT_QUEUE: usize = 8192;

impl InjectorThread {
    pub fn spawn(sink: Box<dyn InputSink>, watchdog: Duration) -> std::io::Result<Self> {
        let (tx, rx) = crossbeam_channel::bounded(INJECT_QUEUE);
        let stats = Arc::new(InjectStats::new());
        let st = stats.clone();
        let join = std::thread::Builder::new()
            .name("flowkvm-inject".into())
            .spawn(move || run(rx, sink, st, watchdog))?;
        Ok(Self {
            tx,
            join: Some(join),
            stats,
        })
    }

    pub fn sender(&self) -> Sender<InjectCmd> {
        self.tx.clone()
    }
}

impl Drop for InjectorThread {
    fn drop(&mut self) {
        // Blocking send is fine here: the thread drains quickly and always exits on Shutdown.
        let _ = self.tx.send(InjectCmd::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn run(
    rx: Receiver<InjectCmd>,
    mut sink: Box<dyn InputSink>,
    stats: Arc<InjectStats>,
    wd: Duration,
) {
    // Injection latency is dominated by how fast this thread wakes up; don't let it queue
    // behind ordinary-priority work on a busy laptop.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    crate::platform::backend::raise_current_thread_priority();
    let mut rs = ReceiverSession::new();
    let mut dog = Watchdog::new(wd, Instant::now());
    let release = |sink: &mut Box<dyn InputSink>, ev: Vec<InputEvent>, stats: &InjectStats| {
        if !ev.is_empty() {
            stats.release_events.add(ev.len() as u64);
            if sink.inject(&ev) < ev.len() {
                stats.inject_failures.inc();
            }
        }
    };
    loop {
        let timeout = dog
            .remaining(Instant::now())
            .unwrap_or(Duration::from_secs(1));
        let cmd = rx.recv_timeout(timeout);
        let now = Instant::now();
        match cmd {
            Ok(InjectCmd::Begin(s)) => {
                let ev = rs.begin(s);
                release(&mut sink, ev, &stats);
                dog.arm(now);
            }
            Ok(InjectCmd::Frame {
                session,
                seq,
                msg,
                received,
            }) => {
                match rs.on_frame(session, seq, &msg) {
                    ReceiverAction::Inject(ev) => {
                        if !ev.is_empty() {
                            let n = sink.inject(&ev);
                            if n < ev.len() {
                                stats.inject_failures.inc();
                            }
                            stats.injected.add(ev.len() as u64);
                            stats.latency.record(received.elapsed());
                        }
                    }
                    ReceiverAction::PassThrough => {
                        if let Message::LockState(want) = msg {
                            sink.sync_locks(want);
                        }
                    }
                    ReceiverAction::Rejected(SeqVerdict::Duplicate) => stats.rejected_dup.inc(),
                    ReceiverAction::Rejected(_) => stats.rejected_session.inc(),
                }
                if rs.is_active() {
                    if dog.is_armed() {
                        dog.feed(now);
                    } else {
                        dog.arm(now);
                    }
                }
            }
            Ok(InjectCmd::Seen { session, seq }) => {
                let _ = rs.on_frame(session, seq, &Message::Heartbeat { t_us: 0 });
                if rs.is_active() {
                    if dog.is_armed() {
                        dog.feed(now);
                    } else {
                        dog.arm(now);
                    }
                }
            }
            Ok(InjectCmd::End(s)) => {
                if rs.session_id() == s {
                    let ev = rs.end();
                    release(&mut sink, ev, &stats);
                    dog.disarm();
                }
            }
            Ok(InjectCmd::ReleaseNow) => {
                let ev = rs.state.release_all();
                release(&mut sink, ev, &stats);
            }
            Ok(InjectCmd::RefreshDesktop) => sink.refresh_desktop(),
            Ok(InjectCmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                let ev = rs.end();
                release(&mut sink, ev, &stats);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                if dog.check(now) {
                    // Silence from the host: release everything but keep the session; if
                    // traffic resumes the next frame re-arms the watchdog.
                    let ev = rs.state.release_all();
                    if !ev.is_empty() {
                        stats.watchdog_releases.inc();
                    }
                    release(&mut sink, ev, &stats);
                }
            }
        }
        stats.held_keys.store(rs.state.held_key_count(), Relaxed);
        stats
            .held_buttons
            .store(rs.state.held_button_count(), Relaxed);
        stats.seq_gaps.set(rs.seq.gaps);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use flowkvm_protocol::{KeyEvent, MouseButton, MouseButtonEvent};
    use parking_lot::Mutex;

    /// Records injected events and tracks what is "physically" pressed on the fake machine.
    #[derive(Clone, Default)]
    pub struct RecordingSink {
        pub events: Arc<Mutex<Vec<InputEvent>>>,
    }

    impl InputSink for RecordingSink {
        fn inject(&mut self, ev: &[InputEvent]) -> usize {
            self.events.lock().extend_from_slice(ev);
            ev.len()
        }
    }

    impl RecordingSink {
        /// Replays the log into a state tracker: what would be pressed now.
        pub fn pressed(&self) -> flowkvm_state::RemoteInputState {
            let mut s = flowkvm_state::RemoteInputState::new();
            for e in self.events.lock().iter() {
                s.apply(e);
            }
            s
        }
    }

    fn key(scan: u16, up: bool) -> Message {
        // Test helper: a keyboard-page key by HID usage.
        Message::Key(KeyEvent {
            code: flowkvm_protocol::KeyCode::kb(scan),
            up,
            repeat: false,
        })
    }

    fn wait_for(cond: impl Fn() -> bool) {
        let t = Instant::now();
        while !cond() {
            assert!(t.elapsed() < Duration::from_secs(5), "timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn watchdog_releases_held_keys_when_host_goes_silent() {
        let sink = RecordingSink::default();
        let inj =
            InjectorThread::spawn(Box::new(sink.clone()), Duration::from_millis(100)).unwrap();
        let tx = inj.sender();
        tx.send(InjectCmd::Begin(7)).unwrap();
        for (i, m) in [
            key(0x1D, false),
            key(0x1E, false),
            Message::MouseButton(MouseButtonEvent {
                button: MouseButton::Left,
                down: true,
            }),
        ]
        .into_iter()
        .enumerate()
        {
            tx.send(InjectCmd::Frame {
                session: 7,
                seq: i as u64 + 1,
                msg: m,
                received: Instant::now(),
            })
            .unwrap();
        }
        wait_for(|| sink.events.lock().len() == 3);
        assert_eq!(sink.pressed().held_key_count(), 2);
        // No traffic → watchdog fires
        wait_for(|| sink.pressed().is_empty());
        assert_eq!(inj.stats.watchdog_releases.get(), 1);
    }

    #[test]
    fn end_and_shutdown_release_everything_and_stale_frames_are_rejected() {
        let sink = RecordingSink::default();
        let inj = InjectorThread::spawn(Box::new(sink.clone()), Duration::from_secs(10)).unwrap();
        let tx = inj.sender();
        tx.send(InjectCmd::Begin(1)).unwrap();
        tx.send(InjectCmd::Frame {
            session: 1,
            seq: 1,
            msg: key(0x2A, false),
            received: Instant::now(),
        })
        .unwrap();
        tx.send(InjectCmd::Begin(2)).unwrap(); // reconnect: new session
        tx.send(InjectCmd::Frame {
            session: 1,
            seq: 2,
            msg: key(0x30, false),
            received: Instant::now(),
        })
        .unwrap();
        tx.send(InjectCmd::Frame {
            session: 2,
            seq: 1,
            msg: key(0x31, false),
            received: Instant::now(),
        })
        .unwrap();
        wait_for(|| inj.stats.rejected_session.get() == 1);
        wait_for(|| sink.pressed().held_key_count() == 1);
        drop(tx);
        drop(inj); // shutdown releases
        assert!(sink.pressed().is_empty());
    }
}
