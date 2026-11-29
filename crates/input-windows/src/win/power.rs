//! Latency-sensitive scheduling and Wi-Fi radio settings.
//!
//! * Windows 11 applies power throttling (EcoQoS) to processes without a focused window, which
//!   slows thread wake-ups — exactly what FlowKVM is when minimised to the tray.
//! * Wi-Fi adapters in power-save mode buffer incoming packets at the access point until the next
//!   beacon (~100 ms), and periodic background scans take the radio off-channel. Both appear as
//!   large RTT spikes. "Media streaming mode" is the documented WLAN API switch that game/video
//!   streaming apps use to suppress them while a session is active.

use std::ffi::c_void;
use windows::core::GUID;
use windows::Win32::Foundation::{BOOL, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_intf_opcode_background_scan_enabled, wlan_intf_opcode_media_streaming_mode,
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanSetInterface,
    WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling, SetProcessInformation,
    SetThreadPriority, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, THREAD_PRIORITY_HIGHEST,
};

/// Opt this process out of EcoQoS execution-speed throttling and timer-resolution throttling.
pub fn disable_power_throttling() -> bool {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        // Control bits set + state bits clear = "never throttle".
        StateMask: 0,
    };
    // SAFETY: pointer to a correctly sized struct for this information class.
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok()
    }
}

/// Raise the calling thread to THREAD_PRIORITY_HIGHEST (input injection / network reader).
pub fn raise_current_thread_priority() -> bool {
    // SAFETY: pseudo handle of the current thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST).is_ok() }
}

/// While alive, Wi-Fi adapters run in media streaming mode (power save and background scans
/// suppressed). Dropping it restores normal behaviour.
pub struct WifiLowLatency {
    handle: HANDLE,
    interfaces: Vec<(GUID, String)>,
}

// SAFETY: the WLAN client handle may be used from any thread.
unsafe impl Send for WifiLowLatency {}
unsafe impl Sync for WifiLowLatency {}

fn set_bool(
    h: HANDLE,
    guid: &GUID,
    opcode: windows::Win32::NetworkManagement::WiFi::WLAN_INTF_OPCODE,
    v: bool,
) -> bool {
    let value = BOOL::from(v);
    // SAFETY: valid client handle, interface GUID and a BOOL-sized payload.
    unsafe {
        WlanSetInterface(
            h,
            guid,
            opcode,
            std::mem::size_of::<BOOL>() as u32,
            &value as *const BOOL as *const c_void,
            None,
        ) == 0
    }
}

impl WifiLowLatency {
    /// Enable on every Wi-Fi interface. Returns `None` when there is no WLAN service or adapter.
    pub fn enable() -> Option<Self> {
        let mut negotiated = 0u32;
        let mut handle = HANDLE::default();
        // SAFETY: out pointers are valid; the list is freed with WlanFreeMemory.
        unsafe {
            if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 {
                return None;
            }
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(handle, None, &mut list) != 0 || list.is_null() {
                WlanCloseHandle(handle, None);
                return None;
            }
            let n = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n);
            let mut interfaces = Vec::new();
            for it in items {
                let guid = it.InterfaceGuid;
                let streaming =
                    set_bool(handle, &guid, wlan_intf_opcode_media_streaming_mode, true);
                // Background-scan control may require elevation on some drivers; best effort.
                let _ = set_bool(
                    handle,
                    &guid,
                    wlan_intf_opcode_background_scan_enabled,
                    false,
                );
                if streaming {
                    let d = &it.strInterfaceDescription;
                    let len = d.iter().position(|&c| c == 0).unwrap_or(d.len());
                    interfaces.push((guid, String::from_utf16_lossy(&d[..len])));
                }
            }
            WlanFreeMemory(list as *const c_void);
            if interfaces.is_empty() {
                WlanCloseHandle(handle, None);
                return None;
            }
            Some(Self { handle, interfaces })
        }
    }

    /// Descriptions of the adapters now in low-latency mode.
    pub fn adapters(&self) -> Vec<String> {
        self.interfaces.iter().map(|(_, d)| d.clone()).collect()
    }
}

impl Drop for WifiLowLatency {
    fn drop(&mut self) {
        for (guid, _) in &self.interfaces {
            set_bool(
                self.handle,
                guid,
                wlan_intf_opcode_media_streaming_mode,
                false,
            );
            set_bool(
                self.handle,
                guid,
                wlan_intf_opcode_background_scan_enabled,
                true,
            );
        }
        // SAFETY: handle from WlanOpenHandle, closed once.
        unsafe {
            WlanCloseHandle(self.handle, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_calls_do_not_fail() {
        assert!(disable_power_throttling());
        assert!(raise_current_thread_priority());
    }

    #[test]
    fn wifi_low_latency_enable_and_restore() {
        // Machines without Wi-Fi return None; with Wi-Fi the guard must enable and restore.
        let g = WifiLowLatency::enable();
        println!("wifi low-latency: {:?}", g.as_ref().map(|g| g.adapters()));
        if let Some(g) = g {
            assert!(!g.adapters().is_empty());
            drop(g);
        }
    }
}
