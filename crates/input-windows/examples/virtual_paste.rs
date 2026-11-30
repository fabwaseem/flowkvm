//! Manual check of files fetched on paste: puts two files (one in a folder) on the clipboard
//! as virtual files served slowly from memory, asks Explorer to paste them into a temp folder
//! (Explorer's Paste verb, the same copy engine as Ctrl+V), and compares what arrived.
//! Replaces the clipboard contents.
/// The pasting side: the destination folder's drop target receives the clipboard's data
/// object with "copy", which is what Ctrl+V in an Explorer window does.
#[cfg(windows)]
fn paste(dest: &std::path::Path) {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::POINTL;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Ole::{
        IDropTarget, OleGetClipboard, OleInitialize, DROPEFFECT_COPY,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = OleInitialize(None);
        let folder: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(dest.as_os_str()), None).unwrap();
        let target: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
        let data = OleGetClipboard().expect("clipboard");
        let mut effect = DROPEFFECT_COPY;
        let keys = MODIFIERKEYS_FLAGS(0);
        target
            .DragEnter(&data, keys, POINTL::default(), &mut effect)
            .expect("DragEnter");
        println!("drop target accepts: {:?}", effect);
        let mut effect = DROPEFFECT_COPY;
        target
            .Drop(&data, keys, POINTL::default(), &mut effect)
            .expect("Drop");
        println!("dropped; copying");
        // The shell may copy on this thread: keep messages flowing until the parent ends us.
        let t0 = std::time::Instant::now();
        while t0.elapsed().as_secs() < 40 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("paste") {
        paste(std::path::Path::new(&args[2]));
        return;
    }
    use flowkvm_input_windows::{set_virtual_files, VirtualEntry, VirtualSource};
    use std::io::Read;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::Arc;

    struct Slow {
        files: Vec<Vec<u8>>,
        opened: AtomicUsize,
    }
    struct SlowReader {
        data: Vec<u8>,
        pos: usize,
    }
    impl Read for SlowReader {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            // Like network data: arrives in pieces, with a little delay.
            std::thread::sleep(std::time::Duration::from_millis(2));
            let n = (self.data.len() - self.pos).min(out.len()).min(64 * 1024);
            out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }
    impl VirtualSource for Slow {
        fn open(&self, index: usize) -> Box<dyn Read + Send> {
            self.opened.fetch_add(1, SeqCst);
            // Entries: 0 = folder, 1 = folder/big.bin, 2 = note.txt
            let data = match index {
                1 => self.files[0].clone(),
                2 => self.files[1].clone(),
                _ => Vec::new(),
            };
            Box::new(SlowReader { data, pos: 0 })
        }
    }

    let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 249) as u8).collect();
    let note = b"hello from the other PC".to_vec();
    let src = Arc::new(Slow {
        files: vec![big.clone(), note.clone()],
        opened: AtomicUsize::new(0),
    });
    let entries = vec![
        VirtualEntry {
            path: "Shared ünï".into(),
            size: 0,
            dir: true,
        },
        VirtualEntry {
            path: "Shared ünï/big.bin".into(),
            size: big.len() as u64,
            dir: false,
        },
        VirtualEntry {
            path: "note.txt".into(),
            size: note.len() as u64,
            dir: false,
        },
    ];
    set_virtual_files(entries, src.clone()).expect("set clipboard");
    println!(
        "virtual files on the clipboard; opened so far: {}",
        src.opened.load(SeqCst)
    );

    let dest = std::env::temp_dir().join(format!("flowkvm-paste-{}", std::process::id()));
    std::fs::create_dir_all(&dest).unwrap();
    // Paste from another process with Explorer's copy engine (what Ctrl+V in Explorer does).
    let me = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(me)
        .arg("paste")
        .arg(&dest)
        .spawn()
        .expect("paste process");
    let t0 = std::time::Instant::now();
    let ok = loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let b = std::fs::read(dest.join("Shared ünï").join("big.bin")).unwrap_or_default();
        let n = std::fs::read(dest.join("note.txt")).unwrap_or_default();
        if b == big && n == note {
            break true;
        }
        if t0.elapsed().as_secs() > 40 {
            break false;
        }
    };
    let _ = child.kill();
    println!(
        "pasted: {} in {:.1}s; streams opened: {}",
        if ok { "OK, files identical" } else { "FAILED" },
        t0.elapsed().as_secs_f32(),
        src.opened.load(SeqCst)
    );
    let _ = std::fs::remove_dir_all(&dest);
    std::process::exit(if ok { 0 } else { 1 });
}

#[cfg(not(windows))]
fn main() {}
