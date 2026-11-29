//! Machine information, process statistics, raw input device listing.

use crate::{InputDeviceInfo, MachineInfo, ProcessSample};
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{
    ComputerNameDnsHostname, GetComputerNameExW, GetSystemInfo, SYSTEM_INFO,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcessToken};
use windows::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
    RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};

pub fn machine_name() -> String {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // SAFETY: buffer and length are valid.
    let ok =
        unsafe { GetComputerNameExW(ComputerNameDnsHostname, PWSTR(buf.as_mut_ptr()), &mut len) };
    if ok.is_ok() {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into())
    }
}

fn reg_string(name: windows::core::PCWSTR) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer and size are valid.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return None;
    }
    let n = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
}

pub fn os_description() -> String {
    let product = reg_string(w!("ProductName")).unwrap_or_else(|| "Windows".into());
    let display = reg_string(w!("DisplayVersion")).unwrap_or_default();
    let build: u32 = reg_string(w!("CurrentBuild"))
        .and_then(|b| b.parse().ok())
        .unwrap_or(0);
    // ProductName still says "Windows 10" on Windows 11; the build number tells the truth.
    let product = if build >= 22000 {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    format!("{product} {display} (build {build})")
        .trim()
        .to_string()
}

pub fn is_elevated() -> bool {
    // SAFETY: token handle is closed; out struct sized correctly.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

pub fn machine_info() -> MachineInfo {
    MachineInfo {
        name: machine_name(),
        os: os_description(),
        elevated: is_elevated(),
        portable: has_battery(),
    }
}

/// True when Windows reports a system battery (laptops, tablets).
fn has_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut st = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer.
    if unsafe { GetSystemPowerStatus(&mut st) }.is_err() {
        return false;
    }
    // 128 = no system battery, 255 = unknown status.
    st.BatteryFlag != 128 && st.BatteryFlag != 255
}

fn ft_us(ft: &FILETIME) -> u64 {
    (((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) / 10
}

pub fn process_sample() -> ProcessSample {
    let mut s = ProcessSample::default();
    // SAFETY: pseudo handle + valid out pointers.
    unsafe {
        let p = GetCurrentProcess();
        let (mut c, mut e, mut k, mut u) = Default::default();
        if GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u).is_ok() {
            s.cpu_time_us = ft_us(&k) + ft_us(&u);
        }
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(
            p,
            &mut pmc as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            pmc.cb,
        )
        .is_ok()
        {
            s.working_set_bytes = pmc.WorkingSetSize as u64;
            s.private_bytes = pmc.PrivateUsage as u64;
        }
        let mut si = SYSTEM_INFO::default();
        GetSystemInfo(&mut si);
        s.logical_cpus = si.dwNumberOfProcessors.max(1);
    }
    s
}

/// Keyboards and mice known to the Raw Input subsystem (diagnostics only).
pub fn input_devices() -> Vec<InputDeviceInfo> {
    let mut out = Vec::new();
    let sz = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: two-call pattern with correctly sized buffers.
    unsafe {
        if GetRawInputDeviceList(None, &mut count, sz) == u32::MAX || count == 0 {
            return out;
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let n = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, sz);
        if n == u32::MAX {
            return out;
        }
        for d in list.iter().take(n as usize) {
            let kind = match d.dwType {
                RIM_TYPEMOUSE => "mouse",
                RIM_TYPEKEYBOARD => "keyboard",
                _ => continue,
            };
            let mut len = 0u32;
            GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICENAME, None, &mut len);
            let mut name = vec![0u16; len as usize + 1];
            GetRawInputDeviceInfoW(
                d.hDevice,
                RIDI_DEVICENAME,
                Some(name.as_mut_ptr() as *mut _),
                &mut len,
            );
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            out.push(InputDeviceInfo {
                kind: kind.into(),
                name: String::from_utf16_lossy(&name[..end]),
            });
        }
    }
    out
}
