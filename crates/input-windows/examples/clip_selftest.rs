//! Real-clipboard self-test for pictures and file lists (Windows). Saves the current
//! clipboard (text, picture or files), writes test content through the same window-thread
//! path the app uses, reads it back, then restores what was there.
//!
//!     cargo run -p flowkvm-input-windows --example clip_selftest

#[cfg(windows)]
fn main() {
    use flowkvm_input_windows::{read_clipboard, ClipLimits, ClipboardContent, SysEventsThread};
    use std::path::PathBuf;
    use std::time::Duration;

    let limits = ClipLimits {
        max_text_bytes: 1 << 20,
        max_image_bytes: 64 << 20,
        images: true,
        files: true,
    };
    let saved = read_clipboard(limits).ok().flatten();
    println!(
        "saved current clipboard: {}",
        match &saved {
            Some(ClipboardContent::Text(_)) => "text",
            Some(ClipboardContent::Html { .. }) => "formatted text",
            Some(ClipboardContent::Image { .. }) => "picture",
            Some(ClipboardContent::Files(_)) => "files",
            None => "nothing restorable",
        }
    );
    let sys = SysEventsThread::spawn(Box::new(|_| {})).expect("window thread");
    let settle = || std::thread::sleep(Duration::from_millis(150));
    let mut ok = true;

    // 1. Picture with text (what a spreadsheet copy looks like).
    let (w, h) = (64u32, 40u32);
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| [(i % 256) as u8, (i * 3 % 256) as u8, 200, 255])
        .collect();
    let png = flowkvm_input_windows::dib::rgba_to_png(w, h, &rgba).unwrap();
    sys.set_clipboard(ClipboardContent::Image {
        png: png.clone(),
        text: Some("FlowKVM self-test".into()),
    });
    settle();
    match read_clipboard(limits) {
        Ok(Some(ClipboardContent::Image { png: back, text })) => {
            let same = flowkvm_input_windows::dib::png_to_rgba(&back).map(|(_, _, p)| p)
                == Some(rgba.clone());
            println!(
                "picture: read back {} bytes, pixels identical: {same}, text: {:?}",
                back.len(),
                text
            );
            ok &= same && text.as_deref() == Some("FlowKVM self-test");
        }
        other => {
            println!("picture: FAILED, read back {other:?}");
            ok = false;
        }
    }
    // 1b. The bitmap version alone (what apps without PNG support paste).
    let dib_only = unsafe { probe_dib() };
    println!("picture: bitmap (CF_DIB) available for other apps: {dib_only}");
    ok &= dib_only;

    // 2. File list (Explorer copy).
    let dir = std::env::temp_dir().join("flowkvm-clip-selftest");
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a ünï.txt");
    std::fs::write(&a, b"x").unwrap();
    let files: Vec<PathBuf> = vec![a.clone(), dir.clone()];
    sys.set_clipboard(ClipboardContent::Files(files.clone()));
    settle();
    match read_clipboard(limits) {
        Ok(Some(ClipboardContent::Files(back))) => {
            println!("files: read back {back:?}");
            ok &= back == files;
        }
        other => {
            println!("files: FAILED, read back {other:?}");
            ok = false;
        }
    }

    // Restore.
    match saved {
        Some(c) => sys.set_clipboard(c),
        None => sys.set_clipboard(ClipboardContent::Text(String::new())),
    }
    settle();
    let _ = std::fs::remove_dir_all(&dir);
    println!("{}", if ok { "ALL OK" } else { "FAILURES" });
    std::process::exit(if ok { 0 } else { 1 });
}

/// Is a CF_DIB bitmap on the clipboard (synthesized or ours)?
#[cfg(windows)]
unsafe fn probe_dib() -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
    IsClipboardFormatAvailable(8).is_ok()
}

#[cfg(not(windows))]
fn main() {}
