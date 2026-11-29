//! Print whether media streaming (low-latency) mode is currently on for each Wi-Fi adapter.
#[cfg(windows)]
fn main() {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WiFi::*;
    // SAFETY: standard WLAN query; returned buffers are freed.
    unsafe {
        let (mut v, mut h) = (0u32, HANDLE::default());
        WlanOpenHandle(2, None, &mut v, &mut h);
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        WlanEnumInterfaces(h, None, &mut list);
        let items = std::slice::from_raw_parts(
            (*list).InterfaceInfo.as_ptr(),
            (*list).dwNumberOfItems as usize,
        );
        for it in items {
            let mut size = 0u32;
            let mut data: *mut c_void = std::ptr::null_mut();
            let r = WlanQueryInterface(
                h,
                &it.InterfaceGuid,
                wlan_intf_opcode_media_streaming_mode,
                None,
                &mut size,
                &mut data,
                None,
            );
            let on = if r == 0 && !data.is_null() {
                *(data as *const i32) != 0
            } else {
                false
            };
            println!("query error {r}: media_streaming_mode = {on}");
            if !data.is_null() {
                WlanFreeMemory(data);
            }
        }
        WlanFreeMemory(list as *const c_void);
        WlanCloseHandle(h, None);
    }
}
#[cfg(not(windows))]
fn main() {}
