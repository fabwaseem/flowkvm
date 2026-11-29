//! Native Windows input-path baseline: `SendInput` → `WH_MOUSE_LL` delivery latency on this
//! machine. This is the OS cost every injected event pays on the client, and roughly what the
//! host's own hook sees for hardware input after the driver stack.

#[cfg(not(windows))]
pub fn run(_samples: usize) -> Result<(), String> {
    println!("native baseline: Windows only");
    Ok(())
}

#[cfg(windows)]
pub fn run(samples: usize) -> Result<(), String> {
    use flowkvm_diagnostics::LatencyWindow;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_QUIT,
    };

    const MAGIC: usize = 0x4245_4E43; // "BENC"
    static SEEN: AtomicU32 = AtomicU32::new(0);
    static SEEN_AT_NS: AtomicU64 = AtomicU64::new(0);
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let epoch = *EPOCH.get_or_init(Instant::now);

    unsafe extern "system" fn proc_(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code >= 0 {
            let ms = &*(lp.0 as *const MSLLHOOKSTRUCT);
            if ms.dwExtraInfo == MAGIC {
                let e = EPOCH.get().unwrap();
                SEEN_AT_NS.store(e.elapsed().as_nanos() as u64, SeqCst);
                SEEN.fetch_add(1, SeqCst);
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let hook_thread = std::thread::spawn(move || unsafe {
        let hmod = GetModuleHandleW(None).unwrap();
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(proc_), hmod, 0).unwrap();
        tx.send(GetCurrentThreadId()).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    });
    let tid = rx.recv().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(100));

    let delivery = LatencyWindow::new(1 << 16);
    let call = LatencyWindow::new(1 << 16);
    let mut timeouts = 0;
    for i in 0..samples {
        let before = SEEN.load(SeqCst);
        let dx = if i % 2 == 0 { 1 } else { -1 };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: MAGIC,
                },
            },
        };
        let t0 = epoch.elapsed().as_nanos() as u64;
        let t0i = Instant::now();
        unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        call.record(t0i.elapsed());
        let wait = Instant::now();
        while SEEN.load(SeqCst) == before {
            if wait.elapsed() > Duration::from_millis(200) {
                timeouts += 1;
                break;
            }
            std::hint::spin_loop();
        }
        if SEEN.load(SeqCst) != before {
            let seen = SEEN_AT_NS.load(SeqCst);
            delivery.record_us(((seen.saturating_sub(t0)) / 1000) as u32);
        }
        std::thread::sleep(Duration::from_micros(500));
    }
    unsafe {
        let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
    }
    let _ = hook_thread.join();
    let d = delivery.percentiles();
    let c = call.percentiles();
    println!("\n== Native Windows baseline (this machine) ==");
    println!(
        "SendInput call:            p50 {} µs, p95 {} µs, p99 {} µs, max {} µs",
        c.p50_us, c.p95_us, c.p99_us, c.max_us
    );
    println!(
        "SendInput → LL hook:       p50 {} µs, p95 {} µs, p99 {} µs, max {} µs  ({} samples, {} timeouts)",
        d.p50_us, d.p95_us, d.p99_us, d.max_us, d.samples, timeouts
    );
    Ok(())
}
