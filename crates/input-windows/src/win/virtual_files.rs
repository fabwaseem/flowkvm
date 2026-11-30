//! Files on the clipboard whose bytes are read only when they are pasted ("virtual files",
//! the same mechanism Remote Desktop uses).
//!
//! The clipboard gets an OLE data object offering `FileGroupDescriptorW` (names, sizes,
//! folders) and `FileContents` (one stream per file). Explorer reads the descriptor when you
//! paste, creates the folders, and pulls each file through its stream, showing its own copy
//! progress. Nothing is transferred until then, and the data goes straight to where it is
//! pasted.
//!
//! OLE needs a single-threaded apartment that lives as long as the data object is on the
//! clipboard: a dedicated thread with a message loop owns it. Stream reads arrive on that
//! thread and block it while data comes over the network, which is fine: it does nothing else.

use crate::{VirtualEntry, VirtualSource};
use std::ffi::c_void;
use std::io::Read;
use std::mem::ManuallyDrop;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;
use windows::core::{implement, w, Result as WinResult, HRESULT};
use windows::Win32::Foundation::{
    BOOL, DV_E_FORMATETC, E_FAIL, E_NOTIMPL, E_POINTER, HGLOBAL, OLE_E_ADVISENOTSUPPORTED,
    STG_E_ACCESSDENIED, STG_E_INVALIDFUNCTION, S_FALSE, S_OK,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{
    IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, DATADIR_GET,
    DVASPECT_CONTENT, FORMATETC, LOCKTYPE, STATFLAG, STGC, STGMEDIUM, STGMEDIUM_0, TYMED,
    TYMED_HGLOBAL, TYMED_ISTREAM,
};
use windows::Win32::System::Com::{
    ISequentialStream_Impl, IStream, IStream_Impl, STATSTG, STGTY_STREAM, STREAM_SEEK,
    STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
use windows::Win32::System::Ole::{OleInitialize, OleSetClipboard};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    SHCreateStdEnumFmtEtc, FD_ATTRIBUTES, FD_FILESIZE, FD_PROGRESSUI, FD_UNICODE, FILEDESCRIPTORW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, TranslateMessage, MSG,
    PM_NOREMOVE, WM_APP, WM_USER,
};

type Job = Box<dyn FnOnce() + Send>;

/// The OLE thread: its id (to wake it) and its job queue.
struct OleThread {
    id: u32,
    jobs: Mutex<mpsc::Sender<Job>>,
}

static THREAD: OnceLock<Option<OleThread>> = OnceLock::new();
const WM_RUN_JOBS: u32 = WM_APP + 0x31;

fn ole_thread() -> Option<&'static OleThread> {
    THREAD
        .get_or_init(|| {
            let (jtx, jrx) = mpsc::channel::<Job>();
            let (itx, irx) = mpsc::channel::<u32>();
            std::thread::Builder::new()
                .name("flowkvm-ole".into())
                .spawn(move || {
                    // SAFETY: OLE init for this thread; message loop below runs until the
                    // process ends (the clipboard object must outlive any single paste).
                    unsafe {
                        if OleInitialize(None).is_err() {
                            return;
                        }
                        let mut msg = MSG::default();
                        // Create the message queue before announcing the thread id.
                        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                        let _ = itx.send(GetCurrentThreadId());
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            if msg.hwnd.0.is_null() && msg.message == WM_RUN_JOBS {
                                while let Ok(job) = jrx.try_recv() {
                                    job();
                                }
                                continue;
                            }
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                })
                .ok()?;
            let id = irx.recv_timeout(Duration::from_secs(5)).ok()?;
            Some(OleThread {
                id,
                jobs: Mutex::new(jtx),
            })
        })
        .as_ref()
}

/// Run `f` on the OLE thread and wait for its result.
fn on_ole_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let t = ole_thread()?;
    let (rtx, rrx) = mpsc::channel();
    t.jobs
        .lock()
        .ok()?
        .send(Box::new(move || {
            let _ = rtx.send(f());
        }))
        .ok()?;
    // SAFETY: plain call; the thread has a message queue.
    unsafe {
        PostThreadMessageW(t.id, WM_RUN_JOBS, None, None).ok()?;
    }
    rrx.recv_timeout(Duration::from_secs(10)).ok()
}

/// Put `entries` on the clipboard as files that are read from `source` when pasted.
pub fn set_virtual_files(
    entries: Vec<VirtualEntry>,
    source: Arc<dyn VirtualSource>,
) -> Result<(), String> {
    if entries.is_empty() {
        return Err("nothing to put on the clipboard".into());
    }
    on_ole_thread(move || {
        // SAFETY: registering well-known format names.
        let formats = unsafe {
            (
                RegisterClipboardFormatW(w!("FileGroupDescriptorW")) as u16,
                RegisterClipboardFormatW(w!("FileContents")) as u16,
                RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16,
            )
        };
        let obj: IDataObject = DataObject {
            entries,
            source,
            cf_descriptor: formats.0,
            cf_contents: formats.1,
            cf_effect: formats.2,
        }
        .into();
        // SAFETY: the object lives in this apartment, which runs until the process exits.
        unsafe { OleSetClipboard(&obj) }.map_err(|e| e.to_string())
    })
    .unwrap_or_else(|| Err("the clipboard thread is not available".into()))
}

#[implement(IDataObject)]
struct DataObject {
    entries: Vec<VirtualEntry>,
    source: Arc<dyn VirtualSource>,
    cf_descriptor: u16,
    cf_contents: u16,
    cf_effect: u16,
}

fn formatetc(cf: u16, tymed: TYMED, lindex: i32) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex,
        tymed: tymed.0 as u32,
    }
}

/// An HGLOBAL holding `bytes`.
fn hglobal(bytes: &[u8]) -> WinResult<HGLOBAL> {
    // SAFETY: allocate, copy, unlock. Ownership passes to the STGMEDIUM.
    unsafe {
        let h = GlobalAlloc(GHND, bytes.len().max(1))?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            return Err(E_FAIL.into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}

impl DataObject {
    fn descriptor(&self) -> Vec<u8> {
        let n = self.entries.len();
        let mut out = Vec::with_capacity(4 + n * std::mem::size_of::<FILEDESCRIPTORW>());
        out.extend_from_slice(&(n as u32).to_le_bytes());
        for e in &self.entries {
            // SAFETY: FILEDESCRIPTORW is plain data; zero is a valid starting value.
            let mut d: FILEDESCRIPTORW = unsafe { std::mem::zeroed() };
            d.dwFlags = (FD_ATTRIBUTES.0 | FD_FILESIZE.0 | FD_PROGRESSUI.0 | FD_UNICODE.0) as u32;
            d.dwFileAttributes = if e.dir {
                FILE_ATTRIBUTE_DIRECTORY.0
            } else {
                FILE_ATTRIBUTE_NORMAL.0
            };
            if !e.dir {
                d.nFileSizeHigh = (e.size >> 32) as u32;
                d.nFileSizeLow = e.size as u32;
            }
            // The struct is packed: build the name in a local array, then copy it in.
            let mut file_name = [0u16; 260];
            let name: Vec<u16> = e.path.replace('/', "\\").encode_utf16().collect();
            let len = name.len().min(file_name.len() - 1);
            file_name[..len].copy_from_slice(&name[..len]);
            d.cFileName = file_name;
            // SAFETY: viewing a plain struct as bytes.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    &d as *const FILEDESCRIPTORW as *const u8,
                    std::mem::size_of::<FILEDESCRIPTORW>(),
                )
            };
            out.extend_from_slice(bytes);
        }
        out
    }

    fn offered(&self) -> [FORMATETC; 3] {
        [
            formatetc(self.cf_descriptor, TYMED_HGLOBAL, -1),
            formatetc(self.cf_contents, TYMED_ISTREAM, -1),
            formatetc(self.cf_effect, TYMED_HGLOBAL, -1),
        ]
    }
}

#[allow(non_snake_case)]
impl IDataObject_Impl for DataObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> WinResult<STGMEDIUM> {
        // SAFETY: COM guarantees a valid pointer for the call.
        let f = unsafe { pformatetcin.as_ref() }.ok_or(E_POINTER)?;
        let hg = |h: HGLOBAL| STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: h },
            pUnkForRelease: ManuallyDrop::new(None),
        };
        if f.cfFormat == self.cf_descriptor && f.tymed & TYMED_HGLOBAL.0 as u32 != 0 {
            return Ok(hg(hglobal(&self.descriptor())?));
        }
        if f.cfFormat == self.cf_effect && f.tymed & TYMED_HGLOBAL.0 as u32 != 0 {
            return Ok(hg(hglobal(&1u32.to_le_bytes())?)); // DROPEFFECT_COPY
        }
        if f.cfFormat == self.cf_contents && f.tymed & TYMED_ISTREAM.0 as u32 != 0 {
            let i = usize::try_from(f.lindex).map_err(|_| DV_E_FORMATETC)?;
            let e = self
                .entries
                .get(i)
                .filter(|e| !e.dir)
                .ok_or(DV_E_FORMATETC)?;
            let stream: IStream = Stream {
                source: self.source.clone(),
                index: i,
                size: e.size,
                state: Mutex::new(StreamState::default()),
            }
            .into();
            return Ok(STGMEDIUM {
                tymed: TYMED_ISTREAM.0 as u32,
                u: STGMEDIUM_0 {
                    pstm: ManuallyDrop::new(Some(stream)),
                },
                pUnkForRelease: ManuallyDrop::new(None),
            });
        }
        Err(DV_E_FORMATETC.into())
    }

    fn GetDataHere(&self, _f: *const FORMATETC, _m: *mut STGMEDIUM) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        // SAFETY: COM guarantees a valid pointer for the call.
        let Some(f) = (unsafe { pformatetc.as_ref() }) else {
            return E_POINTER;
        };
        let ok = self
            .offered()
            .iter()
            .any(|o| o.cfFormat == f.cfFormat && o.tymed & f.tymed != 0);
        if ok {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn GetCanonicalFormatEtc(&self, _in: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        // SAFETY: COM output pointer.
        if let Some(o) = unsafe { out.as_mut() } {
            o.ptd = std::ptr::null_mut();
        }
        windows::Win32::Foundation::DATA_S_SAMEFORMATETC
    }

    fn SetData(&self, _f: *const FORMATETC, _m: *const STGMEDIUM, _r: BOOL) -> WinResult<()> {
        // Explorer reports what it did with the files (performed/paste succeeded): fine.
        Ok(())
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> WinResult<IEnumFORMATETC> {
        if dwdirection != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        // SAFETY: copies the array.
        unsafe { SHCreateStdEnumFmtEtc(&self.offered()) }
    }

    fn DAdvise(&self, _f: *const FORMATETC, _a: u32, _s: Option<&IAdviseSink>) -> WinResult<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _c: u32) -> WinResult<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> WinResult<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

#[derive(Default)]
struct StreamState {
    reader: Option<Box<dyn Read + Send>>,
    /// Bytes handed out so far.
    consumed: u64,
    /// Where the caller wants to read next (it may seek before reading).
    pos: u64,
    failed: bool,
}

/// One file's data, fetched from the other PC as it is read.
#[implement(IStream)]
struct Stream {
    source: Arc<dyn VirtualSource>,
    index: usize,
    size: u64,
    state: Mutex<StreamState>,
}

#[allow(non_snake_case)]
impl ISequentialStream_Impl for Stream_Impl {
    fn Read(&self, pv: *mut c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        let Ok(mut st) = self.state.lock() else {
            return E_FAIL;
        };
        if st.failed {
            return E_FAIL;
        }
        if st.pos < st.consumed {
            return STG_E_INVALIDFUNCTION; // can't go back over data already fetched
        }
        if st.reader.is_none() {
            st.reader = Some(self.source.open(self.index));
        }
        // SAFETY: COM gives a buffer of `cb` bytes.
        let out = unsafe { std::slice::from_raw_parts_mut(pv as *mut u8, cb as usize) };
        // Skip forward if the caller seeked ahead.
        while st.consumed < st.pos {
            let mut skip = [0u8; 8192];
            let want = ((st.pos - st.consumed) as usize).min(skip.len());
            match st.reader.as_mut().unwrap().read(&mut skip[..want]) {
                Ok(0) => break,
                Ok(n) => st.consumed += n as u64,
                Err(_) => {
                    st.failed = true;
                    return E_FAIL;
                }
            }
        }
        let mut filled = 0usize;
        while filled < out.len() {
            match st.reader.as_mut().unwrap().read(&mut out[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(_) => {
                    st.failed = true;
                    return E_FAIL;
                }
            }
        }
        st.consumed += filled as u64;
        st.pos = st.consumed;
        // SAFETY: optional COM output pointer.
        if let Some(r) = unsafe { pcbread.as_mut() } {
            *r = filled as u32;
        }
        if filled == out.len() {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Write(&self, _pv: *const c_void, _cb: u32, _written: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

#[allow(non_snake_case)]
impl IStream_Impl for Stream_Impl {
    fn Seek(
        &self,
        dlibmove: i64,
        dworigin: STREAM_SEEK,
        plibnewposition: *mut u64,
    ) -> WinResult<()> {
        let mut st = self.state.lock().map_err(|_| E_FAIL)?;
        let base = match dworigin {
            STREAM_SEEK_SET => 0i64,
            STREAM_SEEK_CUR => st.pos as i64,
            STREAM_SEEK_END => self.size as i64,
            _ => return Err(STG_E_INVALIDFUNCTION.into()),
        };
        let to = base
            .checked_add(dlibmove)
            .filter(|v| *v >= 0)
            .ok_or(STG_E_INVALIDFUNCTION)?;
        st.pos = to as u64;
        // SAFETY: optional COM output pointer.
        if let Some(p) = unsafe { plibnewposition.as_mut() } {
            *p = st.pos;
        }
        Ok(())
    }

    fn SetSize(&self, _n: u64) -> WinResult<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn CopyTo(
        &self,
        _pstm: Option<&IStream>,
        _cb: u64,
        _read: *mut u64,
        _written: *mut u64,
    ) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn Commit(&self, _flags: &STGC) -> WinResult<()> {
        Ok(())
    }

    fn Revert(&self) -> WinResult<()> {
        Ok(())
    }

    fn LockRegion(&self, _o: u64, _cb: u64, _t: &LOCKTYPE) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn UnlockRegion(&self, _o: u64, _cb: u64, _t: u32) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn Stat(&self, pstatstg: *mut STATSTG, _flag: &STATFLAG) -> WinResult<()> {
        // SAFETY: COM output pointer.
        let s = unsafe { pstatstg.as_mut() }.ok_or(E_POINTER)?;
        // SAFETY: STATSTG is plain data.
        *s = unsafe { std::mem::zeroed() };
        s.r#type = STGTY_STREAM.0 as u32;
        s.cbSize = self.size;
        Ok(())
    }

    fn Clone(&self) -> WinResult<IStream> {
        Err(E_NOTIMPL.into())
    }
}
