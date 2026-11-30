//! Virtual input devices through `/dev/uinput` (raw ioctls; the ABI is stable since Linux 4.5).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
pub const SYN_REPORT: u16 = 0;
pub const REL_HWHEEL: u16 = 6;
pub const REL_WHEEL: u16 = 8;
pub const REL_WHEEL_HI_RES: u16 = 11;
pub const REL_HWHEEL_HI_RES: u16 = 12;
pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;
pub const BTN_SIDE: u16 = 0x113;
pub const BTN_EXTRA: u16 = 0x114;
const BUS_VIRTUAL: u16 = 0x06;

/// Absolute axis range: the compositor maps it onto the whole desktop.
pub const ABS_MAX: i32 = 65535;

// _IOW('U', n, int) and friends.
const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
const UI_SET_RELBIT: libc::c_ulong = 0x4004_5566;
const UI_SET_ABSBIT: libc::c_ulong = 0x4004_5567;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
const UI_DEV_SETUP: libc::c_ulong = 0x405C_5503;
const UI_ABS_SETUP: libc::c_ulong = 0x401C_5504;

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
struct UinputAbsSetup {
    code: u16,
    _pad: u16,
    absinfo: AbsInfo,
}

#[repr(C)]
struct InputEvent {
    time: libc::timeval,
    ty: u16,
    code: u16,
    value: i32,
}

/// One virtual device. Destroyed when dropped.
pub struct Device {
    file: File,
}

fn ioctl_int(fd: i32, req: libc::c_ulong, v: libc::c_int) -> std::io::Result<()> {
    // SAFETY: these uinput ioctls take an int argument by value.
    if unsafe { libc::ioctl(fd, req as _, v) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

impl Device {
    /// Create a device with the given key codes, relative axes and (optionally) an absolute
    /// pointer.
    pub fn create(name: &str, keys: &[u16], rels: &[u16], absolute: bool) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/uinput")?;
        let fd = file.as_raw_fd();
        if !keys.is_empty() {
            ioctl_int(fd, UI_SET_EVBIT, EV_KEY as i32)?;
            for &k in keys {
                ioctl_int(fd, UI_SET_KEYBIT, k as i32)?;
            }
        }
        if !rels.is_empty() {
            ioctl_int(fd, UI_SET_EVBIT, EV_REL as i32)?;
            for &r in rels {
                ioctl_int(fd, UI_SET_RELBIT, r as i32)?;
            }
        }
        if absolute {
            ioctl_int(fd, UI_SET_EVBIT, EV_ABS as i32)?;
            for code in [ABS_X, ABS_Y] {
                ioctl_int(fd, UI_SET_ABSBIT, code as i32)?;
                let setup = UinputAbsSetup {
                    code,
                    _pad: 0,
                    absinfo: AbsInfo {
                        value: 0,
                        minimum: 0,
                        maximum: ABS_MAX,
                        fuzz: 0,
                        flat: 0,
                        resolution: 0,
                    },
                };
                // SAFETY: UI_ABS_SETUP takes a pointer to uinput_abs_setup.
                if unsafe { libc::ioctl(fd, UI_ABS_SETUP as _, &setup) } < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
        }
        let mut setup = UinputSetup {
            id: InputId {
                bustype: BUS_VIRTUAL,
                vendor: 0x464B, // "FK"
                product: 0x564D,
                version: 1,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let n = name.len().min(79);
        setup.name[..n].copy_from_slice(&name.as_bytes()[..n]);
        // SAFETY: UI_DEV_SETUP takes a pointer to uinput_setup.
        if unsafe { libc::ioctl(fd, UI_DEV_SETUP as _, &setup) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: plain ioctl without argument.
        if unsafe { libc::ioctl(fd, UI_DEV_CREATE as _) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self { file })
    }

    /// A virtual Xbox 360 style controller: `buttons` and absolute axes `(code, min, max)`.
    pub fn create_gamepad(
        name: &str,
        buttons: &[u16],
        axes: &[(u16, i32, i32)],
    ) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/uinput")?;
        let fd = file.as_raw_fd();
        ioctl_int(fd, UI_SET_EVBIT, EV_KEY as i32)?;
        for &b in buttons {
            ioctl_int(fd, UI_SET_KEYBIT, b as i32)?;
        }
        ioctl_int(fd, UI_SET_EVBIT, EV_ABS as i32)?;
        for &(code, minimum, maximum) in axes {
            ioctl_int(fd, UI_SET_ABSBIT, code as i32)?;
            let flat = if maximum > 1000 { 128 } else { 0 };
            let setup = UinputAbsSetup {
                code,
                _pad: 0,
                absinfo: AbsInfo {
                    value: 0,
                    minimum,
                    maximum,
                    fuzz: 0,
                    flat,
                    resolution: 0,
                },
            };
            // SAFETY: UI_ABS_SETUP takes a pointer to uinput_abs_setup.
            if unsafe { libc::ioctl(fd, UI_ABS_SETUP as _, &setup) } < 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        let mut setup = UinputSetup {
            id: InputId {
                bustype: 0x03, // USB: games recognise the Xbox 360 ids below
                vendor: 0x045E,
                product: 0x028E,
                version: 0x110,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let n = name.len().min(79);
        setup.name[..n].copy_from_slice(&name.as_bytes()[..n]);
        // SAFETY: UI_DEV_SETUP takes a pointer to uinput_setup.
        if unsafe { libc::ioctl(fd, UI_DEV_SETUP as _, &setup) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: plain ioctl without argument.
        if unsafe { libc::ioctl(fd, UI_DEV_CREATE as _) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self { file })
    }

    /// Write events followed by a SYN_REPORT.
    pub fn emit(&mut self, events: &[(u16, u16, i32)]) -> std::io::Result<()> {
        let mut buf = Vec::with_capacity((events.len() + 1) * std::mem::size_of::<InputEvent>());
        let zero = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        for &(ty, code, value) in events.iter().chain(&[(EV_SYN, SYN_REPORT, 0)]) {
            let ev = InputEvent {
                time: zero,
                ty,
                code,
                value,
            };
            // SAFETY: InputEvent is plain old data.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    (&ev as *const InputEvent).cast::<u8>(),
                    std::mem::size_of::<InputEvent>(),
                )
            };
            buf.extend_from_slice(bytes);
        }
        self.file.write_all(&buf)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: plain ioctl without argument on our own fd.
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY as _);
        }
    }
}
