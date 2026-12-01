//! Input on Windows' secure desktop: UAC prompts and the sign-in / lock screen.
//!
//! Windows shows those on a separate desktop ("Winlogon") that ordinary programs can't send
//! input to, not even ones running as administrator. Only a program running as SYSTEM on that
//! desktop can. So, when the user turns it on (one admin prompt), FlowKVM installs a small
//! service:
//!
//! - the **service** (`--secure-service`, SYSTEM, session 0) keeps a **helper** running in the
//!   session of whoever is signed in at the console;
//! - the **helper** (`--secure-helper`, SYSTEM, that session) waits on a named pipe and plays
//!   the input it receives on whichever desktop has the input right now;
//! - the FlowKVM app sends its input to the helper instead of `SendInput` while the secure
//!   desktop is up ([`SecureLink`]).
//!
//! The service runs a copy of FlowKVM from Program Files (only administrators can change it).
//! Security: any program running as the signed-in user can talk to the pipe, so with this on,
//! such a program could in principle answer a UAC prompt. That is why it is off by default.

use flowkvm_protocol::{
    InputEvent, KeyCode, KeyEvent, MouseButton, MouseButtonEvent, MouseMove, MouseWheel, MoveMode,
    WheelAxis,
};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows::Win32::Security::{
    DuplicateTokenEx, SecurityIdentification, SetTokenInformation, TokenPrimary, TokenSessionId,
    PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ALL_ACCESS,
};
use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId};
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
    SC_MANAGER_CONNECT, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_STATUS, SERVICE_STATUS_HANDLE, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, SetThreadDesktop,
    DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, UOI_NAME,
};
use windows::Win32::System::Threading::{
    CreateProcessAsUserW, GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
    WaitForSingleObject, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
};

/// The Windows service's name.
pub const SERVICE_NAME: &str = "FlowKVMSecure";
const CREATE_NO_WINDOW_FLAG: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn pipe_name(session: u32) -> String {
    format!(r"\\.\pipe\flowkvm-secure-{session}")
}

fn this_session() -> u32 {
    let mut s = 0u32;
    // SAFETY: valid out pointer.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut s) };
    s
}

/// The name of the desktop that has the input now ("Default" normally, "Winlogon" for UAC
/// prompts and the sign-in screen); None when this process may not even look at it (which
/// also means the secure desktop is up).
pub fn input_desktop_name() -> Option<String> {
    // SAFETY: the handle is closed; the buffer is valid.
    unsafe {
        let h = OpenInputDesktop(
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ACCESS_FLAGS(DESKTOP_READOBJECTS.0),
        )
        .ok()?;
        let mut buf = [0u16; 128];
        let mut need = 0u32;
        let ok = GetUserObjectInformationW(
            HANDLE(h.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 2) as u32,
            Some(&mut need),
        );
        let _ = CloseDesktop(h);
        ok.ok()?;
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

/// A UAC prompt or the sign-in screen has the input (ordinary input can't reach it).
pub fn secure_desktop_active() -> bool {
    !input_desktop_name().is_some_and(|n| n.eq_ignore_ascii_case("Default"))
}

/// The service is installed (and whether it runs).
pub fn service_state() -> (bool, bool) {
    // SAFETY: handles are closed; out pointer valid.
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return (false, false);
        };
        let name = wide(SERVICE_NAME);
        let svc = OpenServiceW(scm, PCWSTR(name.as_ptr()), SERVICE_QUERY_STATUS);
        let r = match svc {
            Ok(svc) => {
                let mut st = SERVICE_STATUS::default();
                let running = QueryServiceStatus(svc, &mut st).is_ok()
                    && st.dwCurrentState == SERVICE_RUNNING;
                let _ = CloseServiceHandle(svc);
                (true, running)
            }
            Err(_) => (false, false),
        };
        let _ = CloseServiceHandle(scm);
        r
    }
}

/* ───────────────────────── Install / remove (run as administrator) ───────────────────────── */

fn sc(args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new("sc.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

/// Where the service's copy of FlowKVM lives (only administrators can change it).
pub fn service_exe() -> PathBuf {
    let pf = std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
    PathBuf::from(pf)
        .join("FlowKVM Secure")
        .join("flowkvm-secure.exe")
}

/// Install (or update) and start the service, running a copy of `exe`. Needs administrator.
pub fn install(exe: &Path) -> Result<(), String> {
    let dest = service_exe();
    let _ = sc(&["stop", SERVICE_NAME]);
    std::thread::sleep(Duration::from_millis(800));
    std::fs::create_dir_all(dest.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("can't create {}: {e}", dest.display()))?;
    std::fs::copy(exe, &dest).map_err(|e| format!("can't copy FlowKVM: {e}"))?;
    let bin = format!("\"{}\" --secure-service", dest.display());
    let (installed, _) = service_state();
    if installed {
        sc(&["config", SERVICE_NAME, "binPath=", &bin, "start=", "auto"])?;
    } else {
        sc(&[
            "create",
            SERVICE_NAME,
            "binPath=",
            &bin,
            "start=",
            "auto",
            "obj=",
            "LocalSystem",
            "DisplayName=",
            "FlowKVM secure desktop helper",
        ])?;
        let _ = sc(&[
            "description",
            SERVICE_NAME,
            "Lets FlowKVM control UAC prompts and the sign-in screen on this PC.",
        ]);
    }
    sc(&["start", SERVICE_NAME])
}

/// Stop and remove the service and its copy of FlowKVM. Needs administrator.
pub fn uninstall() -> Result<(), String> {
    let _ = sc(&["stop", SERVICE_NAME]);
    std::thread::sleep(Duration::from_millis(800));
    let r = sc(&["delete", SERVICE_NAME]);
    let dest = service_exe();
    let _ = std::fs::remove_file(&dest);
    if let Some(dir) = dest.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    r
}

/* ─────────────────────────────── The service (session 0) ─────────────────────────────── */

static mut STATUS_HANDLE: SERVICE_STATUS_HANDLE = SERVICE_STATUS_HANDLE(std::ptr::null_mut());
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn report(state: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE) {
    let st = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP
        } else {
            0
        },
        ..Default::default()
    };
    // SAFETY: the handle was set by RegisterServiceCtrlHandlerExW before any report.
    unsafe {
        #[allow(static_mut_refs)]
        let _ = SetServiceStatus(STATUS_HANDLE, &st);
    }
}

unsafe extern "system" fn control(
    ctl: u32,
    _ev: u32,
    _data: *mut core::ffi::c_void,
    _ctx: *mut core::ffi::c_void,
) -> u32 {
    if ctl == SERVICE_CONTROL_STOP {
        STOP.store(true, std::sync::atomic::Ordering::SeqCst);
        report(windows::Win32::System::Services::SERVICE_STOP_PENDING);
    }
    0
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
    let name = wide(SERVICE_NAME);
    match RegisterServiceCtrlHandlerExW(PCWSTR(name.as_ptr()), Some(control), None) {
        Ok(h) => STATUS_HANDLE = h,
        Err(_) => return,
    }
    report(SERVICE_RUNNING);
    keep_helper_running();
    report(SERVICE_STOPPED);
}

/// Run as the Windows service (called for `--secure-service`; returns when it stops).
pub fn run_service() -> Result<(), String> {
    let mut name = wide(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(name.as_mut_ptr()),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: the table outlives the dispatcher, which returns when the service stops.
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }.map_err(|e| e.to_string())
}

/// Keep one helper running in the console session; start a new one when the session changes
/// or it exits.
fn keep_helper_running() {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut child: Option<(u32, HANDLE)> = None;
    while !STOP.load(std::sync::atomic::Ordering::SeqCst) {
        // SAFETY: plain query.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        let alive = child.is_some_and(|(s, h)| {
            // SAFETY: valid process handle; 0 ms wait = still running?
            s == session && unsafe { WaitForSingleObject(h, 0) }.0 == 0x102
        });
        if !alive {
            if let Some((_, h)) = child.take() {
                // SAFETY: handle from CreateProcessAsUserW; the old helper ends by itself
                // (its session is gone, or it exited).
                unsafe {
                    let _ = windows::Win32::System::Threading::TerminateProcess(h, 0);
                    let _ = CloseHandle(h);
                }
            }
            if session != 0xFFFF_FFFF {
                child = spawn_helper(&exe, session).map(|h| (session, h));
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if let Some((_, h)) = child {
        // SAFETY: as above.
        unsafe {
            let _ = windows::Win32::System::Threading::TerminateProcess(h, 0);
            let _ = CloseHandle(h);
        }
    }
}

/// Start the helper as SYSTEM in `session`.
fn spawn_helper(exe: &Path, session: u32) -> Option<HANDLE> {
    // SAFETY: token and process handles are closed (the process handle is returned); all
    // pointers are to locals that outlive the calls.
    unsafe {
        let mut own = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own).ok()?;
        let mut tok = HANDLE::default();
        let dup = DuplicateTokenEx(
            own,
            TOKEN_ALL_ACCESS,
            None,
            SecurityIdentification,
            TokenPrimary,
            &mut tok,
        );
        let _ = CloseHandle(own);
        dup.ok()?;
        let sid = session;
        if SetTokenInformation(
            tok,
            TokenSessionId,
            (&sid as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
        .is_err()
        {
            let _ = CloseHandle(tok);
            return None;
        }
        let mut desktop = wide(r"winsta0\default");
        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let mut cmd = wide(&format!("\"{}\" --secure-helper", exe.display()));
        let app = wide(&exe.display().to_string());
        let r = CreateProcessAsUserW(
            tok,
            PCWSTR(app.as_ptr()),
            PWSTR(cmd.as_mut_ptr()),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        );
        let _ = CloseHandle(tok);
        r.ok()?;
        let _ = CloseHandle(pi.hThread);
        Some(pi.hProcess)
    }
}

/* ───────────────────────── The helper (SYSTEM, the user's session) ───────────────────────── */

/// Run as the helper (called for `--secure-helper`): take input from the FlowKVM app over a
/// named pipe and play it on whichever desktop has the input. Never returns normally.
pub fn run_helper() -> Result<(), String> {
    let session = this_session();
    let name = wide(&pipe_name(session));
    // SYSTEM and the signed-in (interactive) user may write; nobody else.
    let sddl = wide("D:P(A;;GA;;;SY)(A;;GRGW;;;IU)");
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid string; sd is freed with the process.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            1,
            &mut sd,
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let mut injector = crate::Injector::new();
    let mut desk_checked = Instant::now() - Duration::from_secs(10);
    loop {
        // SAFETY: valid name and security attributes; the handle is closed below.
        let pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                0,
                64 * 1024,
                0,
                Some(&sa),
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        // SAFETY: valid pipe handle (an already-connected client is fine too).
        let _ = unsafe { ConnectNamedPipe(pipe, None) };
        let mut buf = vec![0u8; 64 * 1024];
        let mut pending: Vec<u8> = Vec::new();
        loop {
            let mut n = 0u32;
            // SAFETY: valid buffer and handle.
            if unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut n), None) }.is_err() || n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n as usize]);
            let whole = pending.len() / EVENT_LEN * EVENT_LEN;
            let events: Vec<InputEvent> = pending[..whole]
                .chunks(EVENT_LEN)
                .filter_map(decode)
                .collect();
            pending.drain(..whole);
            // Follow the desktop that has the input (UAC prompt, sign-in screen, or back).
            if desk_checked.elapsed() > Duration::from_millis(50) {
                desk_checked = Instant::now();
                attach_input_desktop();
                injector.refresh_desktop();
            }
            injector.inject(&events);
        }
        // SAFETY: valid handle.
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
    }
}

/// Move this thread to the desktop that has the input now.
fn attach_input_desktop() {
    // SAFETY: the new desktop handle stays open while the thread uses it (one leaked handle
    // per desktop switch is closed when the previous one is replaced below).
    unsafe {
        static mut CURRENT: Option<windows::Win32::System::StationsAndDesktops::HDESK> = None;
        if let Ok(h) =
            OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x1FF))
        {
            if SetThreadDesktop(h).is_ok() {
                #[allow(static_mut_refs)]
                if let Some(old) = CURRENT.replace(h) {
                    let _ = CloseDesktop(old);
                }
            } else {
                let _ = CloseDesktop(h);
            }
        }
    }
}

/* ───────────────────────────── The app's side: SecureLink ───────────────────────────── */

/// Sends input to the helper while the secure desktop is up.
#[derive(Default)]
pub struct SecureLink {
    pipe: Option<std::fs::File>,
    checked: Option<Instant>,
    secure: bool,
    retry_after: Option<Instant>,
}

impl SecureLink {
    /// The secure desktop has the input (checked at most every 100 ms).
    pub fn secure_now(&mut self) -> bool {
        if self
            .checked
            .is_none_or(|t| t.elapsed() > Duration::from_millis(100))
        {
            self.checked = Some(Instant::now());
            self.secure = secure_desktop_active();
        }
        self.secure
    }

    /// Hand events to the helper; false when there is no helper (the service isn't set up).
    pub fn send(&mut self, events: &[InputEvent]) -> bool {
        if self.pipe.is_none() {
            if self.retry_after.is_some_and(|t| Instant::now() < t) {
                return false;
            }
            match std::fs::OpenOptions::new()
                .write(true)
                .open(pipe_name(this_session()))
            {
                Ok(f) => self.pipe = Some(f),
                Err(_) => {
                    self.retry_after = Some(Instant::now() + Duration::from_secs(2));
                    return false;
                }
            }
        }
        let mut bytes = Vec::with_capacity(events.len() * EVENT_LEN);
        for e in events {
            bytes.extend_from_slice(&encode(e));
        }
        let ok = self
            .pipe
            .as_mut()
            .is_some_and(|p| p.write_all(&bytes).is_ok());
        if !ok {
            self.pipe = None;
        }
        ok
    }
}

/* ─────────────────────────────── Wire format on the pipe ─────────────────────────────── */

const EVENT_LEN: usize = 12;

fn encode(e: &InputEvent) -> [u8; EVENT_LEN] {
    let mut b = [0u8; EVENT_LEN];
    match *e {
        InputEvent::Move(m) => {
            b[0] = 0;
            b[1] = m.mode as u8;
            b[2..6].copy_from_slice(&m.x.to_le_bytes());
            b[6..10].copy_from_slice(&m.y.to_le_bytes());
        }
        InputEvent::Button(m) => {
            b[0] = 1;
            b[1] = m.button as u8;
            b[2] = m.down as u8;
        }
        InputEvent::Wheel(w) => {
            b[0] = 2;
            b[1] = w.axis as u8;
            b[2..6].copy_from_slice(&w.delta.to_le_bytes());
            b[6] = w.continuous as u8;
        }
        InputEvent::Key(k) => {
            b[0] = 3;
            b[2..4].copy_from_slice(&k.code.page.to_le_bytes());
            b[4..6].copy_from_slice(&k.code.usage.to_le_bytes());
            b[6] = k.up as u8;
            b[7] = k.repeat as u8;
        }
    }
    b
}

fn decode(b: &[u8]) -> Option<InputEvent> {
    let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    Some(match b[0] {
        0 => InputEvent::Move(MouseMove {
            mode: if b[1] == 1 {
                MoveMode::Relative
            } else {
                MoveMode::Absolute
            },
            x: i32_at(2),
            y: i32_at(6),
        }),
        1 => InputEvent::Button(MouseButtonEvent {
            button: MouseButton::from_u8(b[1])?,
            down: b[2] != 0,
        }),
        2 => InputEvent::Wheel(MouseWheel {
            axis: if b[1] == 1 {
                WheelAxis::Horizontal
            } else {
                WheelAxis::Vertical
            },
            delta: i32_at(2),
            continuous: b[6] != 0,
        }),
        3 => InputEvent::Key(KeyEvent {
            code: KeyCode {
                page: u16_at(2),
                usage: u16_at(4),
            },
            up: b[6] != 0,
            repeat: b[7] != 0,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_events_round_trip() {
        let events = [
            InputEvent::Move(MouseMove {
                mode: MoveMode::Absolute,
                x: -1920,
                y: 1079,
            }),
            InputEvent::Button(MouseButtonEvent {
                button: MouseButton::Right,
                down: true,
            }),
            InputEvent::Wheel(MouseWheel {
                axis: WheelAxis::Horizontal,
                delta: -120,
                continuous: true,
            }),
            InputEvent::Key(KeyEvent {
                code: KeyCode::kb(0x28),
                up: true,
                repeat: false,
            }),
        ];
        for e in events {
            assert_eq!(decode(&encode(&e)), Some(e));
        }
    }

    #[test]
    fn the_normal_desktop_is_not_secure() {
        // Tests run on the normal desktop.
        assert_eq!(input_desktop_name().as_deref(), Some("Default"));
        assert!(!secure_desktop_active());
        let _ = service_state();
    }
}
