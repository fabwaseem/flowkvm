//! Hidden top-level window on its own thread receiving display, power, session and clipboard
//! notifications. Kept separate from the hook thread so slow work never delays input hooks.

use crate::{api_err, write_clipboard, ClipboardContent, SysEvent, WinError, WinResult};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, TranslateMessage, MSG, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, WINDOW_EX_STYLE, WM_APP, WM_CLIPBOARDUPDATE,
    WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_OVERLAPPED,
};

const WM_SET_CLIPBOARD: u32 = WM_APP + 2;
const WM_STOP: u32 = WM_APP + 3;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;

type Callback = Box<dyn Fn(SysEvent) + Send>;

struct State {
    cb: Callback,
    pending_clip: Arc<Mutex<Option<ClipboardContent>>>,
    /// Clipboard sequence number right after our own write (to suppress the echo).
    own_seq: Arc<std::sync::atomic::AtomicU32>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct SysEventsThread {
    hwnd: isize,
    join: Option<std::thread::JoinHandle<()>>,
    pending_clip: Arc<Mutex<Option<ClipboardContent>>>,
    own_seq: Arc<std::sync::atomic::AtomicU32>,
}

impl SysEventsThread {
    pub fn spawn(cb: Callback) -> WinResult<Self> {
        let pending_clip = Arc::new(Mutex::new(None));
        let own_seq = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (tx, rx) = std::sync::mpsc::channel::<WinResult<isize>>();
        let pc = pending_clip.clone();
        let os = own_seq.clone();
        let join = std::thread::Builder::new()
            .name("flowkvm-sys".into())
            .spawn(move || thread_main(cb, pc, os, tx))
            .map_err(|_| WinError::ThreadStart)?;
        let hwnd = rx.recv().map_err(|_| WinError::ThreadStart)??;
        Ok(Self {
            hwnd,
            join: Some(join),
            pending_clip,
            own_seq,
        })
    }

    /// Set clipboard text (executed on the window thread, which owns the clipboard).
    pub fn set_clipboard_text(&self, text: String) {
        self.set_clipboard(ClipboardContent::Text(text));
    }

    /// Set any clipboard content (text, picture or files) on the window thread.
    pub fn set_clipboard(&self, content: ClipboardContent) {
        *self.pending_clip.lock().unwrap() = Some(content);
        // SAFETY: posting to a window handle; failure only means the thread exited.
        unsafe {
            let _ = PostMessageW(HWND(self.hwnd as _), WM_SET_CLIPBOARD, WPARAM(0), LPARAM(0));
        }
    }

    /// Sequence number produced by our last clipboard write.
    pub fn own_clipboard_sequence(&self) -> u32 {
        self.own_seq.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Drop for SysEventsThread {
    fn drop(&mut self) {
        if let Some(j) = self.join.take() {
            unsafe {
                let _ = PostMessageW(HWND(self.hwnd as _), WM_STOP, WPARAM(0), LPARAM(0));
            }
            let _ = j.join();
        }
    }
}

fn emit(ev: SysEvent) {
    STATE.with(|s| {
        if let Some(st) = s.borrow().as_ref() {
            (st.cb)(ev);
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE => emit(SysEvent::DisplayChanged),
        WM_POWERBROADCAST => {
            match wp.0 as u32 {
                PBT_APMSUSPEND => emit(SysEvent::Suspending),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => emit(SysEvent::Resumed),
                _ => {}
            }
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => match wp.0 {
            WTS_SESSION_LOCK => emit(SysEvent::SessionLocked),
            WTS_SESSION_UNLOCK => emit(SysEvent::SessionUnlocked),
            _ => {}
        },
        WM_CLIPBOARDUPDATE => {
            let seq = crate::clipboard_sequence();
            let own = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|st| st.own_seq.load(std::sync::atomic::Ordering::Relaxed))
                    .unwrap_or(0)
            });
            if seq != own {
                emit(SysEvent::ClipboardChanged);
            }
        }
        WM_SET_CLIPBOARD => {
            let text = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .and_then(|st| st.pending_clip.lock().unwrap().take())
            });
            if let Some(t) = text {
                if write_clipboard(hwnd, &t).is_ok() {
                    let seq = crate::clipboard_sequence();
                    STATE.with(|s| {
                        if let Some(st) = s.borrow().as_ref() {
                            st.own_seq.store(seq, std::sync::atomic::Ordering::Relaxed);
                        }
                    });
                }
            }
        }
        WM_STOP => {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn thread_main(
    cb: Callback,
    pending_clip: Arc<Mutex<Option<ClipboardContent>>>,
    own_seq: Arc<std::sync::atomic::AtomicU32>,
    ready: std::sync::mpsc::Sender<WinResult<isize>>,
) {
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            cb,
            pending_clip,
            own_seq,
        })
    });
    // SAFETY: window class/window creation on this thread; wndproc is a static fn.
    let hwnd = unsafe {
        let hinst = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(api_err("GetModuleHandleW", e)));
                return;
            }
        };
        let class = w!("FlowKVMSysEvents");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        match CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
            class,
            w!("FlowKVM"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(api_err("CreateWindowExW", e)));
                return;
            }
        }
    };
    unsafe {
        let _ = AddClipboardFormatListener(hwnd);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
    }
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    loop {
        // SAFETY: standard message loop.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 == 0 || r.0 == -1 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd);
        let _ = WTSUnRegisterSessionNotification(hwnd);
    }
    STATE.with(|s| *s.borrow_mut() = None);
}
