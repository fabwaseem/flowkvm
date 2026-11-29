//! Diagnostic: report each WLAN interface's state and the result of enabling media streaming
//! mode (the switch FlowKVM uses for low-latency Wi-Fi). Run: cargo run --example wlan_probe
#[cfg(windows)]
fn main() {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HANDLE};
    use windows::Win32::NetworkManagement::WiFi::*;
    // SAFETY: standard WLAN API usage; list freed, handle closed.
    unsafe {
        let (mut v, mut h) = (0u32, HANDLE::default());
        println!(
            "WlanOpenHandle: {}",
            WlanOpenHandle(2, None, &mut v, &mut h)
        );
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        println!(
            "WlanEnumInterfaces: {}",
            WlanEnumInterfaces(h, None, &mut list)
        );
        let items = std::slice::from_raw_parts(
            (*list).InterfaceInfo.as_ptr(),
            (*list).dwNumberOfItems as usize,
        );
        for it in items {
            let b = BOOL::from(true);
            let r = WlanSetInterface(
                h,
                &it.InterfaceGuid,
                wlan_intf_opcode_media_streaming_mode,
                4,
                &b as *const BOOL as *const c_void,
                None,
            );
            println!(
                "interface state {} -> media_streaming_mode: error {r}",
                it.isState.0
            );
            let off = BOOL::from(false);
            WlanSetInterface(
                h,
                &it.InterfaceGuid,
                wlan_intf_opcode_media_streaming_mode,
                4,
                &off as *const BOOL as *const c_void,
                None,
            );
        }
        WlanFreeMemory(list as *const c_void);
        WlanCloseHandle(h, None);
    }
}
#[cfg(not(windows))]
fn main() {}
