//! Diagnostics bundle: one zip with the logs, the settings (no keys), the paired PCs (names
//! and fingerprints only) and a snapshot of connection statistics, for bug reports.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Most bytes kept from each log file (the end of it).
const MAX_LOG_BYTES: usize = 4 << 20;
/// Newest log files included.
const MAX_LOGS: usize = 5;

/// A minimal zip writer (stored, no compression): enough for text files.
struct Zip<W: Write> {
    w: W,
    offset: u32,
    central: Vec<u8>,
    count: u16,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

impl<W: Write> Zip<W> {
    fn new(w: W) -> Self {
        Self {
            w,
            offset: 0,
            central: Vec::new(),
            count: 0,
        }
    }

    fn add(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let crc = crc32(data);
        let n = name.as_bytes();
        let size = data.len() as u32;
        let mut h = Vec::with_capacity(30 + n.len());
        h.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes()); // version needed
        h.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        h.extend_from_slice(&0u16.to_le_bytes()); // stored
        h.extend_from_slice(&0u32.to_le_bytes()); // time/date
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&size.to_le_bytes());
        h.extend_from_slice(&size.to_le_bytes());
        h.extend_from_slice(&(n.len() as u16).to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        h.extend_from_slice(n);
        self.w.write_all(&h)?;
        self.w.write_all(data)?;

        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes()); // made by
        c.extend_from_slice(&20u16.to_le_bytes()); // needed
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&(n.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0; 8]); // extra, comment, disk, internal attrs
        c.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        c.extend_from_slice(&self.offset.to_le_bytes());
        c.extend_from_slice(n);
        self.offset += h.len() as u32 + size;
        self.count += 1;
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<W> {
        self.w.write_all(&self.central)?;
        let mut e = Vec::with_capacity(22);
        e.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        e.extend_from_slice(&[0; 4]);
        e.extend_from_slice(&self.count.to_le_bytes());
        e.extend_from_slice(&self.count.to_le_bytes());
        e.extend_from_slice(&(self.central.len() as u32).to_le_bytes());
        e.extend_from_slice(&self.offset.to_le_bytes());
        e.extend_from_slice(&0u16.to_le_bytes());
        self.w.write_all(&e)?;
        Ok(self.w)
    }
}

/// The end of a file, at most `max` bytes.
fn tail(path: &Path, max: usize) -> Option<Vec<u8>> {
    let b = std::fs::read(path).ok()?;
    Some(if b.len() > max {
        b[b.len() - max..].to_vec()
    } else {
        b
    })
}

/// Write the bundle into `dir` and return its path. `texts` are extra (name, contents) files.
pub fn write(home: &Path, dir: &Path, texts: &[(&str, String)]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = crate::transfer::unique_in(dir, &format!("FlowKVM-diagnostics-{stamp}.zip"));
    let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut z = Zip::new(std::io::BufWriter::new(file));
    let io = |e: std::io::Error| e.to_string();
    for (name, text) in texts {
        z.add(name, text.as_bytes()).map_err(io)?;
    }
    // Settings: no secrets live in config.toml (keys are in separate, protected files).
    if let Some(b) = tail(&home.join("config.toml"), 1 << 20) {
        z.add("config.toml", &b).map_err(io)?;
    }
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(home.join("logs"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .collect()
        })
        .unwrap_or_default();
    logs.sort_by_key(|l| std::cmp::Reverse(l.0));
    for (_, p) in logs.into_iter().take(MAX_LOGS) {
        if let (Some(b), Some(name)) = (tail(&p, MAX_LOG_BYTES), p.file_name()) {
            z.add(&format!("logs/{}", name.to_string_lossy()), &b)
                .map_err(io)?;
        }
    }
    let mut w = z.finish().map_err(io)?;
    w.flush().map_err(io)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn writes_a_zip_with_logs_and_settings() {
        let home = std::env::temp_dir().join(format!("flowkvm-bundle-{}", std::process::id()));
        std::fs::create_dir_all(home.join("logs")).unwrap();
        std::fs::write(home.join("config.toml"), "role = \"host\"\n").unwrap();
        std::fs::write(home.join("logs").join("flowkvm.log.2026-12-01"), "hello").unwrap();
        let p = write(&home, &home.join("out"), &[("status.txt", "ok".into())]).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[..4], b"PK\x03\x04");
        assert_eq!(&b[b.len() - 22..b.len() - 18], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([b[b.len() - 12], b[b.len() - 11]]), 3);
        let _ = std::fs::remove_dir_all(&home);
    }
}
