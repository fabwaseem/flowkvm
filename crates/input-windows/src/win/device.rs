//! Device status shown on the other PCs (battery, Wi-Fi signal), the network adapters used to
//! wake this PC, locking the screen, and whether a full-screen app is in front.

use crate::PowerStatus;
use std::ffi::c_void;
use windows::Win32::Foundation::{HANDLE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_current_connection, WlanCloseHandle,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect,
};

/// Battery level and charging state; `None` without a battery.
pub fn power_status() -> Option<PowerStatus> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(PowerStatus {
        percent: s.BatteryLifePercent,
        charging: s.ACLineStatus == 1,
    })
}

/// Signal quality (0-100) of the connected Wi-Fi network; `None` when not on Wi-Fi.
pub fn wifi_signal() -> Option<u8> {
    let mut negotiated = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: out pointers are valid; WLAN memory is freed with WlanFreeMemory.
    unsafe {
        if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 {
            return None;
        }
        let mut best: Option<u8> = None;
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n);
            for it in items {
                if it.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut c_void = std::ptr::null_mut();
                if WlanQueryInterface(
                    handle,
                    &it.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                ) == 0
                    && !data.is_null()
                {
                    let a = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
                    let q = a.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
                    best = Some(best.map_or(q, |b| b.max(q)));
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list as *const c_void);
        }
        WlanCloseHandle(handle, None);
        best
    }
}

/// Name (SSID) of the connected Wi-Fi network.
pub fn wifi_name() -> Option<String> {
    let mut negotiated = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: out pointers are valid; WLAN memory is freed with WlanFreeMemory.
    unsafe {
        if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 {
            return None;
        }
        let mut name = None;
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n);
            for it in items {
                if it.isState != wlan_interface_state_connected || name.is_some() {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut c_void = std::ptr::null_mut();
                if WlanQueryInterface(
                    handle,
                    &it.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                ) == 0
                    && !data.is_null()
                {
                    let a = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
                    let s = &a.wlanAssociationAttributes.dot11Ssid;
                    let len = (s.uSSIDLength as usize).min(s.ucSSID.len());
                    name = Some(String::from_utf8_lossy(&s.ucSSID[..len]).into_owned());
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list as *const c_void);
        }
        WlanCloseHandle(handle, None);
        name.filter(|n| !n.is_empty())
    }
}

/// Hardware addresses of the network adapters that are up (for Wake-on-LAN).
pub fn mac_addresses() -> Vec<[u8; 6]> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    for _ in 0..3 {
        let mut buf = vec![0u8; size as usize];
        let p = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        // SAFETY: the buffer is `size` bytes; the list lives inside it.
        let r =
            unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(p), &mut size) };
        if r == 111 {
            continue; // ERROR_BUFFER_OVERFLOW: `size` now holds what's needed
        }
        if r != 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cur = p as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            // SAFETY: nodes of the list returned above.
            let a = unsafe { &*cur };
            // 6 = Ethernet, 71 = Wi-Fi.
            if a.PhysicalAddressLength == 6
                && a.OperStatus == IfOperStatusUp
                && (a.IfType == 6 || a.IfType == 71)
            {
                let mut mac = [0u8; 6];
                mac.copy_from_slice(&a.PhysicalAddress[..6]);
                if mac != [0; 6] && !out.contains(&mac) {
                    out.push(mac);
                }
            }
            cur = a.Next;
        }
        return out;
    }
    Vec::new()
}

/// Turn the display on (it may have gone to sleep while the pointer was elsewhere) and reset
/// the sleep timers. Resetting the timer alone doesn't light a display that is already off;
/// input does, so this also sends a mouse move of zero (nothing moves).
pub fn wake_display() {
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
    };
    // SAFETY: no pointers; a one-off request that resets the idle timers.
    unsafe {
        SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    }
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: crate::FLOWKVM_EXTRA_INFO,
            },
        },
    };
    // SAFETY: one valid INPUT with its size.
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Milliseconds since the last keyboard or mouse input (injected input included).
pub fn idle_ms() -> Option<u64> {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut lii = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: valid out pointer.
    if !unsafe { GetLastInputInfo(&mut lii) }.as_bool() {
        return None;
    }
    // SAFETY: no arguments.
    Some(unsafe { GetTickCount() }.wrapping_sub(lii.dwTime) as u64)
}

/// How this PC captures and injects input (shown in Diagnostics).
pub fn backend_name() -> String {
    "Windows: low-level hooks (capture), SendInput (control)".into()
}

/// Lock this PC (like Win+L).
pub fn lock_screen() -> bool {
    // SAFETY: no arguments.
    unsafe { LockWorkStation() }.is_ok()
}

/// A game, video or presentation fills the screen in front.
pub fn foreground_is_fullscreen() -> bool {
    // SAFETY: plain queries with valid out pointers.
    unsafe {
        if let Ok(st) = SHQueryUserNotificationState() {
            if st == QUNS_RUNNING_D3D_FULL_SCREEN || st == QUNS_PRESENTATION_MODE {
                return true;
            }
            if st != QUNS_BUSY {
                return false;
            }
        }
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        if is_desktop_class(hwnd) {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Sleep (1), restart (2) or shut down (3) this PC.
pub fn power_action(action: u8) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let run = |args: &[&str]| {
        std::process::Command::new("shutdown")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    };
    match action {
        // SAFETY: no pointers; sleep (not hibernate), wake events allowed.
        1 => {
            unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) }.as_bool()
        }
        2 => run(&["/r", "/t", "0"]),
        3 => run(&["/s", "/t", "0"]),
        _ => false,
    }
}

/// The program of the window in front, without folder or ".exe" ("photoshop").
pub fn foreground_app() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    // SAFETY: plain queries with valid out pointers; the process handle is closed.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..n as usize]);
        crate::app_name(&path)
    }
}

fn is_desktop_class(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: valid buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    let class = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    matches!(class.as_str(), "WorkerW" | "Progman" | "Shell_TrayWnd")
}

/// The screensaver is running, or the screen has been idle past its turn-off time.
pub fn screen_resting() -> bool {
    use windows::Win32::System::Power::{
        CallNtPowerInformation, SystemPowerPolicyCurrent, SYSTEM_POWER_POLICY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETSCREENSAVERRUNNING, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut running = windows::Win32::Foundation::BOOL(0);
    // SAFETY: SPI_GETSCREENSAVERRUNNING writes one BOOL to the pointer given.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENSAVERRUNNING,
            0,
            Some(&mut running as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() && running.as_bool() {
        return true;
    }
    let mut policy = SYSTEM_POWER_POLICY::default();
    // SAFETY: the output buffer is a SYSTEM_POWER_POLICY of the size given.
    let status = unsafe {
        CallNtPowerInformation(
            SystemPowerPolicyCurrent,
            None,
            0,
            Some(&mut policy as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<SYSTEM_POWER_POLICY>() as u32,
        )
    };
    let timeout_ms = u64::from(policy.VideoTimeout) * 1000;
    status.is_ok() && timeout_ms > 0 && idle_ms().is_some_and(|i| i >= timeout_ms)
}

/// Turn the screen off now (it comes back with the next input).
pub fn screen_off() -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
    };
    // SAFETY: a posted message with plain values; 2 = power off.
    unsafe {
        PostMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        )
    }
    .is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn device_queries_do_not_fail() {
        let _ = super::power_status();
        let _ = super::wifi_signal();
        let _ = super::foreground_is_fullscreen();
        let _ = super::foreground_app();
        // Every PC that runs the tests has at least one adapter that is up.
        let _ = super::mac_addresses();
    }
}
