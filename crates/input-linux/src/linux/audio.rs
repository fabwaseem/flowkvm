//! Sound that follows the pointer on Linux, through the sound server's own tools (PulseAudio,
//! or PipeWire with its PulseAudio layer, which every mainstream desktop has):
//!
//! - capture: `parec` records the default output's monitor (what this PC is playing);
//! - playback: `pacat` plays the other PC's sound.
//!
//! Both run as child processes fed or read through pipes, at 48 kHz stereo 16-bit.

use flowkvm_input_windows::audio_convert::convert;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Called with (sample rate, channels, interleaved samples) about every 10 ms.
pub type AudioCallback = Box<dyn FnMut(u32, u16, &[i16]) + Send>;

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// Samples per 10 ms chunk (both channels).
const CHUNK: usize = (RATE as usize / 100) * CHANNELS as usize;

/// Captures while it lives.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    child: Child,
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(cmd: &str, args: &[&str], capture: bool) -> Option<Child> {
    let mut c = Command::new(cmd);
    c.args(args).stderr(Stdio::null());
    if capture {
        c.stdout(Stdio::piped()).stdin(Stdio::null());
    } else {
        c.stdin(Stdio::piped()).stdout(Stdio::null());
    }
    c.spawn().ok()
}

/// Start capturing what the default output plays. `None` when the sound tools are missing
/// (the `pulseaudio-utils` package provides them).
pub fn start_audio_capture(mut cb: AudioCallback) -> Option<AudioCapture> {
    let rate = RATE.to_string();
    let ch = CHANNELS.to_string();
    let mut child = spawn(
        "parec",
        &[
            "--raw",
            "--format=s16le",
            &format!("--rate={rate}"),
            &format!("--channels={ch}"),
            "--latency-msec=20",
            "--device=@DEFAULT_MONITOR@",
            "--client-name=FlowKVM",
            "--stream-name=Sound for another PC",
        ],
        true,
    )?;
    // A tool that exits at once (no sound server) is no capture.
    std::thread::sleep(Duration::from_millis(150));
    if let Ok(Some(_)) = child.try_wait() {
        return None;
    }
    let mut out = child.stdout.take()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::Builder::new()
        .name("flowkvm-audio-capture".into())
        .spawn(move || {
            let mut bytes = vec![0u8; CHUNK * 2];
            let mut samples = vec![0i16; CHUNK];
            while !stop2.load(Relaxed) {
                if out.read_exact(&mut bytes).is_err() {
                    break;
                }
                for (s, b) in samples.iter_mut().zip(bytes.as_chunks::<2>().0) {
                    *s = i16::from_le_bytes(*b);
                }
                cb(RATE, CHANNELS, &samples);
            }
        })
        .ok()?;
    Some(AudioCapture { stop, child })
}

/// Plays sound from another PC on the default output.
pub struct AudioPlayer {
    tx: mpsc::SyncSender<(u32, u16, Vec<i16>)>,
}

impl AudioPlayer {
    pub fn new() -> Option<Self> {
        let rate = RATE.to_string();
        let ch = CHANNELS.to_string();
        let mut child = spawn(
            "pacat",
            &[
                "--playback",
                "--raw",
                "--format=s16le",
                &format!("--rate={rate}"),
                &format!("--channels={ch}"),
                "--latency-msec=60",
                "--client-name=FlowKVM",
                "--stream-name=Sound from another PC",
            ],
            false,
        )?;
        std::thread::sleep(Duration::from_millis(150));
        if let Ok(Some(_)) = child.try_wait() {
            return None;
        }
        let mut stdin = child.stdin.take()?;
        // A short queue: when playback falls behind, old sound is dropped (keeps it in sync).
        let (tx, rx) = mpsc::sync_channel::<(u32, u16, Vec<i16>)>(12);
        std::thread::Builder::new()
            .name("flowkvm-audio-play".into())
            .spawn(move || {
                while let Ok((rate, ch, pcm)) = rx.recv() {
                    let f = convert(&pcm, rate, ch, RATE, CHANNELS);
                    let bytes: Vec<u8> = f
                        .iter()
                        .flat_map(|v| ((v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes())
                        .collect();
                    if stdin.write_all(&bytes).is_err() {
                        break;
                    }
                }
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
            })
            .ok()?;
        Some(Self { tx })
    }

    pub fn play(&self, rate: u32, channels: u16, pcm: Vec<i16>) {
        let _ = self.tx.try_send((rate, channels, pcm));
    }
}
