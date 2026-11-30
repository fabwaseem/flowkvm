//! Capture thread. Today it runs the router's housekeeping (wake + 100 ms tick) but doesn't
//! capture input yet, so a Linux PC can be controlled but can't control others. X11 capture
//! (XInput2 + grabs) and Wayland capture (InputCapture portal + libei) plug in here.

use crate::{HookHandler, HookStats, LinuxError, LinuxResult};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct SharedHookStats {
    pub mouse_events: AtomicU64,
    pub key_events: AtomicU64,
    pub injected_ignored: AtomicU64,
    pub reinstalls: AtomicU64,
    pub handler_panics: AtomicU64,
    pub max_callback_us: AtomicU64,
    /// Input capture is active.
    pub capturing: AtomicBool,
}

impl SharedHookStats {
    pub fn snapshot(&self) -> HookStats {
        HookStats {
            mouse_events: self.mouse_events.load(Relaxed),
            key_events: self.key_events.load(Relaxed),
            injected_ignored: self.injected_ignored.load(Relaxed),
            reinstalls: self.reinstalls.load(Relaxed),
            handler_panics: self.handler_panics.load(Relaxed),
            max_callback_us: self.max_callback_us.load(Relaxed),
        }
    }
}

#[derive(Default)]
struct Signal {
    woken: Mutex<(bool, bool)>, // (wake pending, stop)
    cv: Condvar,
}

/// Wakes the capture thread so its handler can process queued commands.
#[derive(Clone)]
pub struct HookWaker {
    signal: Arc<Signal>,
}

impl HookWaker {
    pub fn wake(&self) {
        self.signal.woken.lock().unwrap().0 = true;
        self.signal.cv.notify_one();
    }
}

pub struct HookThread {
    signal: Arc<Signal>,
    join: Option<std::thread::JoinHandle<()>>,
    pub stats: Arc<SharedHookStats>,
}

impl HookThread {
    pub fn spawn<F>(make_handler: F) -> LinuxResult<Self>
    where
        F: FnOnce() -> Box<dyn HookHandler> + Send + 'static,
    {
        let stats = Arc::new(SharedHookStats::default());
        let signal = Arc::new(Signal::default());
        let (sig, st) = (signal.clone(), stats.clone());
        let join = std::thread::Builder::new()
            .name("flowkvm-hook".into())
            .spawn(move || {
                let mut handler = make_handler();
                loop {
                    let (wake, stop) = {
                        let g = sig.woken.lock().unwrap();
                        let (mut g, _) = sig
                            .cv
                            .wait_timeout_while(g, Duration::from_millis(100), |s| !s.0 && !s.1)
                            .unwrap();
                        let r = *g;
                        g.0 = false;
                        r
                    };
                    if stop {
                        break;
                    }
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if wake {
                            handler.on_wake();
                        }
                        handler.on_tick();
                    }));
                    if r.is_err() {
                        st.handler_panics.fetch_add(1, Relaxed);
                    }
                }
            })
            .map_err(|_| LinuxError::ThreadStart)?;
        Ok(Self {
            signal,
            join: Some(join),
            stats,
        })
    }

    pub fn waker(&self) -> HookWaker {
        HookWaker {
            signal: self.signal.clone(),
        }
    }

    /// True if input capture is active (not yet on Linux).
    pub fn capturing(&self) -> bool {
        self.stats.capturing.load(Relaxed)
    }

    pub fn stop(&mut self) {
        if let Some(j) = self.join.take() {
            self.signal.woken.lock().unwrap().1 = true;
            self.signal.cv.notify_one();
            let _ = j.join();
        }
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        self.stop();
    }
}
