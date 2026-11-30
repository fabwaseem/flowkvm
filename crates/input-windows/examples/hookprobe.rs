//! Manual probe: what a low-level mouse hook sees right after the cursor is parked with
//! SetCursorPos from inside the hook (what FlowKVM does when control moves to another PC).
//! Moves the real cursor for about a second with injected relative motion into the bottom edge
//! of the primary screen, then restores it. Prints each event's offset from the parking spot.
#[cfg(windows)]
fn main() {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    static PARKED: AtomicBool = AtomicBool::new(false);
    static PX: AtomicI32 = AtomicI32::new(0);
    static PY: AtomicI32 = AtomicI32::new(0);
    static BOTTOM: AtomicI32 = AtomicI32::new(0);
    static LOG: Mutex<Vec<(u128, i32, i32, bool)>> = Mutex::new(Vec::new());
    static T0: Mutex<Option<Instant>> = Mutex::new(None);

    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && w.0 as u32 == WM_MOUSEMOVE {
            let ms = &*(l.0 as *const MSLLHOOKSTRUCT);
            let t = T0.lock().unwrap().unwrap().elapsed().as_micros();
            if !PARKED.load(SeqCst) {
                if ms.pt.y >= BOTTOM.load(SeqCst) - 1 {
                    PARKED.store(true, SeqCst);
                    let _ = SetCursorPos(PX.load(SeqCst), PY.load(SeqCst));
                    LOG.lock().unwrap().push((t, ms.pt.x, ms.pt.y, true));
                    return LRESULT(1);
                }
            } else {
                LOG.lock().unwrap().push((
                    t,
                    ms.pt.x - PX.load(SeqCst),
                    ms.pt.y - PY.load(SeqCst),
                    false,
                ));
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        BOTTOM.store(h - 1, SeqCst);
        PX.store(w / 2, SeqCst);
        PY.store(h / 2, SeqCst);
        let mut orig = POINT::default();
        let _ = GetCursorPos(&mut orig);
        *T0.lock().unwrap() = Some(Instant::now());
        let tid = std::thread::spawn(|| {
            let hk = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(hk);
        });
        std::thread::sleep(Duration::from_millis(200));
        let _ = SetCursorPos(w / 3, h - 60);
        std::thread::sleep(Duration::from_millis(50));
        let mv = |dx: i32, dy: i32| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        for _ in 0..150 {
            SendInput(&[mv(0, 4)], std::mem::size_of::<INPUT>() as i32);
            std::thread::sleep(Duration::from_millis(2));
        }
        std::thread::sleep(Duration::from_millis(100));
        PARKED.store(false, SeqCst);
        BOTTOM.store(i32::MAX, SeqCst);
        let _ = SetCursorPos(orig.x, orig.y);
        let log = LOG.lock().unwrap().clone();
        let parked_at = log.iter().position(|e| e.3);
        println!("screen {w}x{h}, park ({},{})", w / 2, h / 2);
        if let Some(i) = parked_at {
            for (t, x, y, edge) in log.iter().skip(i).take(25) {
                if *edge {
                    println!("{t:>8}us EDGE at ({x},{y}) -> parked");
                } else {
                    println!("{t:>8}us offset from park ({x},{y})");
                }
            }
            let back = log.iter().skip(i + 1).filter(|e| e.2 < 0).count();
            println!(
                "events after parking pointing back up: {back} of {}",
                log.len() - i - 1
            );
        } else {
            println!("never reached the edge");
        }
        drop(tid);
        std::process::exit(0);
    }
}

#[cfg(not(windows))]
fn main() {}
