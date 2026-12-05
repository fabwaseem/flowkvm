//! A virtual camera on Windows for webcam sharing: frames go to OBS Virtual Camera.
//!
//! OBS Studio installs a camera ("OBS Virtual Camera") that apps such as Zoom and Teams can
//! choose. It shows whatever is in a shared memory queue named "OBSVirtualCamVideo" (NV12
//! frames; the format is OBS's shared/obs-shared-memory-queue). FlowKVM writes the other PC's
//! camera into that queue, so OBS itself doesn't need to run. Only one program can feed it at
//! a time: while OBS's own virtual camera is on, sharing waits.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};

const NAME: &str = "OBSVirtualCamVideo";
/// OBS's queue header is 80 bytes; frames start on 32-byte boundaries, each after a 32-byte
/// header whose first 8 bytes are its timestamp.
const HEADER_SIZE: u32 = 80;
const FRAME_HEADER_SIZE: u32 = 32;
const STATE_STARTING: u32 = 1;
const STATE_READY: u32 = 2;
const STATE_STOPPING: u32 = 3;

fn align32(v: u32) -> u32 {
    (v + 31) & !31
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// OBS Virtual Camera is installed (registered as a camera).
pub fn obs_virtual_camera_installed() -> bool {
    use windows::Win32::System::Registry::{RegOpenKeyExW, HKEY_CLASSES_ROOT, KEY_READ};
    let key = wide(r"CLSID\{A3FCE0F5-3493-419F-958A-ABA1250EC20B}");
    let mut h = windows::Win32::System::Registry::HKEY::default();
    // SAFETY: valid key path and out pointer; the key is closed.
    unsafe {
        let ok =
            RegOpenKeyExW(HKEY_CLASSES_ROOT, PCWSTR(key.as_ptr()), 0, KEY_READ, &mut h).is_ok();
        if ok {
            let _ = windows::Win32::System::Registry::RegCloseKey(h);
        }
        ok
    }
}

/// Feeds OBS Virtual Camera while it lives.
pub struct ObsVirtualCam {
    handle: HANDLE,
    base: *mut u8,
    width: u32,
    height: u32,
    offsets: [u32; 3],
    write_idx: u32,
}

// SAFETY: the mapping is owned by this struct and only touched through &mut self.
unsafe impl Send for ObsVirtualCam {}

impl ObsVirtualCam {
    /// Open the queue for `width` × `height` frames at `fps`. `None` when OBS's own virtual
    /// camera (or another program) is feeding it already.
    pub fn new(width: u32, height: u32, fps: u32) -> Option<Self> {
        let name = wide(NAME);
        let frame = width * height * 3 / 2;
        let mut size = align32(HEADER_SIZE);
        let mut offsets = [0u32; 3];
        for o in offsets.iter_mut() {
            *o = size;
            size = align32(size + frame + FRAME_HEADER_SIZE);
        }
        // SAFETY: plain Win32 calls; the handle and view are released in Drop.
        unsafe {
            if let Ok(h) = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(name.as_ptr())) {
                let _ = CloseHandle(h);
                return None;
            }
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size,
                PCWSTR(name.as_ptr()),
            )
            .ok()?;
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            if view.Value.is_null() {
                let _ = CloseHandle(handle);
                return None;
            }
            let base = view.Value as *mut u8;
            std::ptr::write_bytes(base, 0, HEADER_SIZE as usize);
            let w32 = |off: usize, v: u32| (base.add(off) as *mut u32).write_volatile(v);
            w32(8, STATE_STARTING);
            for (i, o) in offsets.iter().enumerate() {
                w32(12 + i * 4, *o);
            }
            w32(24, 0); // type: video
            w32(28, width);
            w32(32, height);
            // Frame interval in 100 ns units, at offset 40 (8-byte aligned).
            (base.add(40) as *mut u64).write_volatile(10_000_000 / fps.max(1) as u64);
            Some(Self {
                handle,
                base,
                width,
                height,
                offsets,
                write_idx: 0,
            })
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Show one NV12 frame (`width` × `height`, Y plane then interleaved UV).
    pub fn write(&mut self, nv12: &[u8], timestamp_100ns: u64) {
        let frame = (self.width * self.height * 3 / 2) as usize;
        if nv12.len() < frame {
            return;
        }
        self.write_idx = self.write_idx.wrapping_add(1);
        let slot = self.offsets[(self.write_idx % 3) as usize] as usize;
        // SAFETY: slot and frame lie inside the mapping sized in new().
        unsafe {
            let p = self.base.add(slot);
            (p as *mut u64).write_volatile(timestamp_100ns);
            std::ptr::copy_nonoverlapping(nv12.as_ptr(), p.add(FRAME_HEADER_SIZE as usize), frame);
            (self.base as *mut u32).write_volatile(self.write_idx);
            (self.base.add(4) as *mut u32).write_volatile(self.write_idx);
            (self.base.add(8) as *mut u32).write_volatile(STATE_READY);
        }
    }
}

impl Drop for ObsVirtualCam {
    fn drop(&mut self) {
        // SAFETY: the mapping from new().
        unsafe {
            (self.base.add(8) as *mut u32).write_volatile(STATE_STOPPING);
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.base as *mut core::ffi::c_void,
            });
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    /// On a PC with OBS Studio: shows a magenta picture in OBS Virtual Camera for 10 s (run
    /// with --ignored, and look at the camera meanwhile).
    #[test]
    #[ignore = "needs OBS Virtual Camera"]
    fn feeds_obs_virtual_camera() {
        assert!(super::obs_virtual_camera_installed());
        let (w, h) = (1280u32, 720u32);
        let mut cam = super::ObsVirtualCam::new(w, h, 30).expect("queue in use");
        // Magenta: Y 107, U 202, V 222.
        let mut nv12 = vec![107u8; (w * h) as usize];
        for _ in 0..(w * h / 4) {
            nv12.extend_from_slice(&[202, 222]);
        }
        let start = std::time::Instant::now();
        let mut ts = 0u64;
        while start.elapsed() < std::time::Duration::from_secs(10) {
            cam.write(&nv12, ts);
            ts += 333_333;
            std::thread::sleep(std::time::Duration::from_millis(33));
        }
    }
}
