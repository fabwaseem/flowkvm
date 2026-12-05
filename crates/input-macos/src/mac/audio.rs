//! Sound that follows the pointer on macOS (Core Audio through cpal).
//!
//! - playback: sound from another PC plays on the default output;
//! - capture: on macOS 14.2 and later, a system audio tap records what this Mac plays (see
//!   tap.rs); before that, a loopback device when one is installed (BlackHole, Loopback,
//!   Soundflower, Background Music). Without either, other PCs still play their sound here.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use flowkvm_input_windows::audio_convert::convert;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Called with (sample rate, channels, interleaved samples) about every 10 ms.
pub type AudioCallback = Box<dyn FnMut(u32, u16, &[i16]) + Send>;

/// Names of loopback devices that carry what the Mac plays.
const LOOPBACK_NAMES: [&str; 4] = ["blackhole", "loopback", "soundflower", "background music"];

/// Captures while it lives.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    /// The system audio tap the sound comes from (macOS 14.2+), removed when capture stops.
    _tap: Option<super::tap::SystemTap>,
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

/// The installed loopback device, if any.
pub fn loopback_device_name() -> Option<String> {
    cpal::default_host()
        .input_devices()
        .ok()?
        .filter_map(|d| d.name().ok())
        .find(|n| {
            let l = n.to_lowercase();
            LOOPBACK_NAMES.iter().any(|k| l.contains(k))
        })
}

/// Start capturing this Mac's sound: from a system audio tap (macOS 14.2+), or else from a
/// loopback device. `None` when neither is available.
pub fn start_audio_capture(cb: AudioCallback) -> Option<AudioCapture> {
    if let Some(tap) = super::tap::SystemTap::new() {
        // The new device shows up in the device list a moment later.
        for _ in 0..20 {
            let listed = cpal::default_host()
                .input_devices()
                .ok()
                .is_some_and(|mut d| {
                    d.any(|d| d.name().ok().as_deref() == Some(super::tap::DEVICE_NAME))
                });
            if listed {
                return capture_from(super::tap::DEVICE_NAME.to_string(), cb, Some(tap));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        eprintln!("audio: the system sound device didn't appear; trying a loopback device");
    }
    capture_from(loopback_device_name()?, cb, None)
}

fn capture_from(
    name: String,
    mut cb: AudioCallback,
    tap: Option<super::tap::SystemTap>,
) -> Option<AudioCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let (ok_tx, ok_rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("flowkvm-audio-capture".into())
        .spawn(move || {
            let run = || -> Option<cpal::Stream> {
                let dev = cpal::default_host()
                    .input_devices()
                    .ok()?
                    .find(|d| d.name().ok().as_deref() == Some(name.as_str()))?;
                let cfg = dev.default_input_config().ok()?;
                let (rate, ch) = (cfg.sample_rate().0, cfg.channels());
                let chunk = (rate as usize / 100) * ch as usize; // 10 ms
                let mut buf: Vec<i16> = Vec::with_capacity(chunk * 2);
                let err = |e| eprintln!("audio capture: {e}");
                let stream = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => dev.build_input_stream(
                        &cfg.config(),
                        move |data: &[f32], _: &_| {
                            buf.extend(data.iter().map(|&v| to_i16(v)));
                            if buf.len() >= chunk {
                                cb(rate, ch, &buf);
                                buf.clear();
                            }
                        },
                        err,
                        None,
                    ),
                    cpal::SampleFormat::I16 => dev.build_input_stream(
                        &cfg.config(),
                        move |data: &[i16], _: &_| {
                            buf.extend_from_slice(data);
                            if buf.len() >= chunk {
                                cb(rate, ch, &buf);
                                buf.clear();
                            }
                        },
                        err,
                        None,
                    ),
                    _ => return None,
                }
                .ok()?;
                stream.play().ok()?;
                Some(stream)
            };
            let stream = run();
            let _ = ok_tx.send(stream.is_some());
            while stream.is_some() && !stop2.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            drop(stream);
        })
        .ok()?;
    ok_rx
        .recv_timeout(Duration::from_secs(3))
        .ok()
        .filter(|ok| *ok)
        .map(|_| AudioCapture { stop, _tap: tap })
}

/// Plays sound from another PC on the default output device.
pub struct AudioPlayer {
    tx: mpsc::Sender<(u32, u16, Vec<i16>)>,
}

/// Most sound kept waiting to be played (keeps the delay low).
const MAX_BUFFERED_MS: usize = 120;

impl AudioPlayer {
    pub fn new() -> Option<Self> {
        let (tx, rx) = mpsc::channel::<(u32, u16, Vec<i16>)>();
        let (ok_tx, ok_rx) = mpsc::channel::<bool>();
        std::thread::Builder::new()
            .name("flowkvm-audio-play".into())
            .spawn(move || {
                let queue: Arc<Mutex<VecDeque<f32>>> = Arc::default();
                let q = queue.clone();
                let open = || -> Option<(cpal::Stream, u32, u16)> {
                    let dev = cpal::default_host().default_output_device()?;
                    let cfg = dev.default_output_config().ok()?;
                    if cfg.sample_format() != cpal::SampleFormat::F32 {
                        return None;
                    }
                    let (rate, ch) = (cfg.sample_rate().0, cfg.channels());
                    let stream = dev
                        .build_output_stream(
                            &cfg.config(),
                            move |out: &mut [f32], _: &_| {
                                let mut q = q.lock().unwrap_or_else(|e| e.into_inner());
                                for s in out.iter_mut() {
                                    *s = q.pop_front().unwrap_or(0.0);
                                }
                            },
                            |e| eprintln!("audio playback: {e}"),
                            None,
                        )
                        .ok()?;
                    stream.play().ok()?;
                    Some((stream, rate, ch))
                };
                let Some((_stream, out_rate, out_ch)) = open() else {
                    let _ = ok_tx.send(false);
                    return;
                };
                let _ = ok_tx.send(true);
                let max = out_rate as usize * out_ch as usize * MAX_BUFFERED_MS / 1000;
                while let Ok((rate, ch, pcm)) = rx.recv() {
                    let frames = convert(&pcm, rate, ch, out_rate, out_ch);
                    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                    q.extend(frames);
                    let extra = q.len().saturating_sub(max);
                    q.drain(..extra);
                }
            })
            .ok()?;
        ok_rx
            .recv_timeout(Duration::from_secs(3))
            .ok()
            .filter(|ok| *ok)
            .map(|_| Self { tx })
    }

    pub fn play(&self, rate: u32, channels: u16, pcm: Vec<i16>) {
        let _ = self.tx.send((rate, channels, pcm));
    }
}
