//! What this Mac plays, without a loopback device: a Core Audio "process tap" (macOS 14.2+).
//!
//! A global tap of every app's sound is put in an aggregate device made only for FlowKVM
//! ("FlowKVM system sound"), which the capture in audio.rs then opens like any input. Both go
//! away when the [`SystemTap`] is dropped (and with the process). macOS asks once for
//! permission to record system audio (NSAudioCaptureUsageDescription in Info.plist).
//!
//! The tap functions only exist on macOS 14.2 and later, so they are looked up at run time:
//! older Macs fall back to a loopback device such as BlackHole.

use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, sel};
use std::ffi::{c_char, c_void, CStr, CString};

/// The aggregate device's name (what audio.rs looks for).
pub const DEVICE_NAME: &str = "FlowKVM system sound";

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFAllocatorRef = *const c_void;
type AudioObjectID = u32;
type OSStatus = i32;

#[repr(C)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn fourcc(s: &[u8; 4]) -> u32 {
    ((s[0] as u32) << 24) | ((s[1] as u32) << 16) | ((s[2] as u32) << 8) | s[3] as u32
}

const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
const SCOPE_GLOBAL: u32 = fourcc(b"glob");
const DEFAULT_OUTPUT: u32 = fourcc(b"dOut");
const DEVICE_UID: u32 = fourcc(b"uid ");
const PID_TO_PROCESS: u32 = fourcc(b"id2p");
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32: isize = 3;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    fn CFStringCreateWithCString(a: CFAllocatorRef, s: *const c_char, enc: u32) -> CFStringRef;
    fn CFNumberCreate(a: CFAllocatorRef, kind: isize, v: *const c_void) -> CFTypeRef;
    fn CFDictionaryCreateMutable(
        a: CFAllocatorRef,
        cap: isize,
        kcb: *const c_void,
        vcb: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(d: *mut c_void, k: CFTypeRef, v: CFTypeRef);
    fn CFArrayCreate(
        a: CFAllocatorRef,
        values: *const CFTypeRef,
        n: isize,
        cb: *const c_void,
    ) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(
        obj: AudioObjectID,
        addr: *const AudioObjectPropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> OSStatus;
    fn AudioHardwareCreateAggregateDevice(desc: CFTypeRef, out: *mut AudioObjectID) -> OSStatus;
    fn AudioHardwareDestroyAggregateDevice(dev: AudioObjectID) -> OSStatus;
}

type CreateTap = unsafe extern "C" fn(desc: *mut AnyObject, out: *mut AudioObjectID) -> OSStatus;
type DestroyTap = unsafe extern "C" fn(tap: AudioObjectID) -> OSStatus;

/// A Core Audio function that only exists on newer macOS.
fn core_audio_fn(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: dlopen/dlsym with NUL-terminated names.
    unsafe {
        let lib = libc::dlopen(
            c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio".as_ptr(),
            libc::RTLD_LAZY,
        );
        if lib.is_null() {
            return None;
        }
        let f = libc::dlsym(lib, name.as_ptr());
        (!f.is_null()).then_some(f)
    }
}

fn cfstr(s: &str) -> CFStringRef {
    let c = CString::new(s).unwrap_or_default();
    // SAFETY: valid C string; the caller releases the result.
    unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) }
}

fn cfint(v: i32) -> CFTypeRef {
    // SAFETY: points to a live i32; the caller releases the result.
    unsafe {
        CFNumberCreate(
            std::ptr::null(),
            K_CF_NUMBER_SINT32,
            (&v as *const i32).cast(),
        )
    }
}

/// A CFDictionary from (key, value) pairs; takes ownership of the values.
fn cfdict(pairs: &[(&str, CFTypeRef)]) -> CFTypeRef {
    // SAFETY: Core Foundation calls with valid objects; the dictionary retains what it holds,
    // so our references are released.
    unsafe {
        let d = CFDictionaryCreateMutable(
            std::ptr::null(),
            0,
            (&kCFTypeDictionaryKeyCallBacks as *const c_void).cast(),
            (&kCFTypeDictionaryValueCallBacks as *const c_void).cast(),
        );
        for (k, v) in pairs {
            let key = cfstr(k);
            CFDictionarySetValue(d, key, *v);
            CFRelease(key);
            CFRelease(*v);
        }
        d as CFTypeRef
    }
}

/// A CFArray; takes ownership of the values.
fn cfarray(values: &[CFTypeRef]) -> CFTypeRef {
    // SAFETY: as above.
    unsafe {
        let a = CFArrayCreate(
            std::ptr::null(),
            values.as_ptr(),
            values.len() as isize,
            (&kCFTypeArrayCallBacks as *const c_void).cast(),
        );
        for v in values {
            CFRelease(*v);
        }
        a
    }
}

/// This process's Core Audio object (to leave FlowKVM's own playback out of the tap: sound
/// from another PC playing here must not be sent back).
fn own_process_object() -> Option<AudioObjectID> {
    // SAFETY: plain property read with the pid as qualifier.
    unsafe {
        let pid = std::process::id() as i32;
        let mut obj: AudioObjectID = 0;
        let mut size = std::mem::size_of::<AudioObjectID>() as u32;
        let addr = AudioObjectPropertyAddress {
            selector: PID_TO_PROCESS,
            scope: SCOPE_GLOBAL,
            element: 0,
        };
        let st = AudioObjectGetPropertyData(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            std::mem::size_of::<i32>() as u32,
            (&pid as *const i32).cast(),
            &mut size,
            (&mut obj as *mut AudioObjectID).cast(),
        );
        (st == 0 && obj != 0).then_some(obj)
    }
}

/// The UID of the default output device (the aggregate device runs on its clock).
fn default_output_uid() -> Option<CFStringRef> {
    // SAFETY: plain property reads with correctly sized buffers.
    unsafe {
        let mut dev: AudioObjectID = 0;
        let mut size = std::mem::size_of::<AudioObjectID>() as u32;
        let addr = AudioObjectPropertyAddress {
            selector: DEFAULT_OUTPUT,
            scope: SCOPE_GLOBAL,
            element: 0,
        };
        if AudioObjectGetPropertyData(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            std::ptr::null(),
            &mut size,
            (&mut dev as *mut AudioObjectID).cast(),
        ) != 0
        {
            return None;
        }
        let mut uid: CFStringRef = std::ptr::null();
        let mut size = std::mem::size_of::<CFStringRef>() as u32;
        let addr = AudioObjectPropertyAddress {
            selector: DEVICE_UID,
            scope: SCOPE_GLOBAL,
            element: 0,
        };
        if AudioObjectGetPropertyData(
            dev,
            &addr,
            0,
            std::ptr::null(),
            &mut size,
            (&mut uid as *mut CFStringRef).cast(),
        ) != 0
            || uid.is_null()
        {
            return None;
        }
        Some(uid)
    }
}

/// A tap of everything this Mac plays, in an aggregate device named [`DEVICE_NAME`].
pub struct SystemTap {
    tap: AudioObjectID,
    device: AudioObjectID,
}

impl SystemTap {
    /// Set it up; `None` before macOS 14.2 or when it can't be made.
    pub fn new() -> Option<Self> {
        let create: CreateTap =
            // SAFETY: the symbol has this signature (CoreAudio/AudioHardware.h, macOS 14.2+).
            unsafe { std::mem::transmute(core_audio_fn(c"AudioHardwareCreateProcessTap")?) };
        let cls = AnyClass::get(c"CATapDescription")?;
        // SAFETY: Objective-C calls on the CATapDescription class (macOS 14.2+), checked to
        // exist above; the description object is released when done.
        unsafe {
            let nsarray = AnyClass::get(c"NSArray")?;
            let exclude: *mut AnyObject = match own_process_object() {
                Some(me) => {
                    let n: *mut AnyObject =
                        msg_send![AnyClass::get(c"NSNumber")?, numberWithUnsignedInt: me];
                    msg_send![nsarray, arrayWithObject: n]
                }
                None => msg_send![nsarray, array],
            };
            let desc: *mut AnyObject = msg_send![cls, alloc];
            let desc: *mut AnyObject =
                msg_send![desc, initStereoGlobalTapButExcludeProcesses: exclude];
            if desc.is_null() {
                return None;
            }
            let uuid: *mut AnyObject = msg_send![desc, UUID];
            let uuid_str: *mut AnyObject = msg_send![uuid, UUIDString];
            let utf8: *const c_char = msg_send![uuid_str, UTF8String];
            let tap_uid = CStr::from_ptr(utf8).to_string_lossy().into_owned();
            // Not shown in apps' device lists.
            if objc2::runtime::AnyObject::class(&*desc).responds_to(sel!(setPrivate:)) {
                let _: () = msg_send![desc, setPrivate: true];
            }
            let mut tap: AudioObjectID = 0;
            let status = create(desc, &mut tap);
            if status != 0 || tap == 0 {
                tracing_note(&format!("system sound tap not created ({status})"));
                return None;
            }
            let output = default_output_uid();
            let mut pairs: Vec<(&str, CFTypeRef)> = vec![
                ("name", cfstr(DEVICE_NAME)),
                ("uid", cfstr(&format!("flowkvm-tap-{}", std::process::id()))),
                ("private", cfint(0)),
                ("stacked", cfint(0)),
                ("tapautostart", cfint(1)),
                (
                    "taps",
                    cfarray(&[cfdict(&[("uid", cfstr(&tap_uid)), ("drift", cfint(1))])]),
                ),
            ];
            if let Some(out) = output {
                pairs.push(("master", out));
                pairs.push(("subdevices", cfarray(&[cfdict(&[("uid", out)])])));
                // `out` is held by both the main device entry and the sub-device list.
                let _ = CFRetain(out);
            }
            let desc = cfdict(&pairs);
            let mut device: AudioObjectID = 0;
            let status = AudioHardwareCreateAggregateDevice(desc, &mut device);
            CFRelease(desc);
            if status != 0 || device == 0 {
                destroy_tap(tap);
                tracing_note(&format!("system sound device not created ({status})"));
                return None;
            }
            Some(Self { tap, device })
        }
    }
}

impl Drop for SystemTap {
    fn drop(&mut self) {
        // SAFETY: ids this struct created.
        unsafe {
            let _ = AudioHardwareDestroyAggregateDevice(self.device);
        }
        destroy_tap(self.tap);
    }
}

fn destroy_tap(tap: AudioObjectID) {
    if let Some(f) = core_audio_fn(c"AudioHardwareDestroyProcessTap") {
        // SAFETY: the symbol has this signature (macOS 14.2+); tap is ours.
        unsafe {
            let f: DestroyTap = std::mem::transmute(f);
            let _ = f(tap);
        }
    }
}

fn tracing_note(msg: &str) {
    eprintln!("audio: {msg}");
}
