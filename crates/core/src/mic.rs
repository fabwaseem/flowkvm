//! Microphone sharing: use one PC's microphone in apps on another PC.
//!
//! The PC with the microphone records its default input device and streams it over the
//! transfer link. The PC that uses it plays the sound into a virtual audio cable (VB-CABLE on
//! Windows, BlackHole on macOS), whose other end is a microphone that apps can choose.
//! Windows and macOS have no virtual microphone of their own, so a free cable driver is needed
//! on the receiving PC.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use flowkvm_input_windows::audio_convert::convert;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Playback devices that are the input end of a virtual cable, and what apps then pick as the
/// microphone: (part of the playback device's name, the microphone's name).
const CABLES: [(&str, &str); 4] = [
    ("cable input", "CABLE Output (VB-Audio Virtual Cable)"),
    ("voicemeeter input", "VoiceMeeter Output"),
    ("blackhole", "BlackHole"),
    ("loopback audio", "Loopback Audio"),
];

/// The virtual cable to play a shared microphone into: (playback device, the microphone apps
/// choose). `None` when no cable is installed.
pub fn virtual_mic() -> Option<(String, String)> {
    let devices = cpal::default_host().output_devices().ok()?;
    for d in devices {
        let Ok(name) = d.name() else { continue };
        let l = name.to_lowercase();
        if let Some((_, mic)) = CABLES.iter().find(|(k, _)| l.contains(k)) {
            return Some((name, mic.to_string()));
        }
    }
    None
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

/// Records the default microphone while it lives.
pub struct MicCapture {
    stop: Arc<AtomicBool>,
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Start recording the default microphone; `cb` gets (sample rate, channels, samples) about
/// every 10 ms.
pub fn start_capture(mut cb: crate::platform::AudioSink) -> Option<MicCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let (ok_tx, ok_rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("flowkvm-mic".into())
        .spawn(move || {
            let run = || -> Option<cpal::Stream> {
                let dev = cpal::default_host().default_input_device()?;
                let cfg = dev.default_input_config().ok()?;
                let (rate, ch) = (cfg.sample_rate().0, cfg.channels());
                let chunk = (rate as usize / 100) * ch as usize;
                let mut buf: Vec<i16> = Vec::with_capacity(chunk * 2);
                let err = |e| tracing::warn!(error = %e, "microphone");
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
        .recv_timeout(Duration::from_secs(5))
        .ok()
        .filter(|ok| *ok)
        .map(|_| MicCapture { stop })
}

/// Plays a shared microphone into the virtual cable.
pub struct MicPlayer {
    tx: mpsc::Sender<(u32, u16, Vec<i16>)>,
}

/// Most sound kept waiting (keeps the delay low; a call needs it short).
const MAX_BUFFERED_MS: usize = 80;

impl MicPlayer {
    pub fn new() -> Option<Self> {
        let (cable, _) = virtual_mic()?;
        let (tx, rx) = mpsc::channel::<(u32, u16, Vec<i16>)>();
        let (ok_tx, ok_rx) = mpsc::channel::<bool>();
        std::thread::Builder::new()
            .name("flowkvm-mic-play".into())
            .spawn(move || {
                let queue: Arc<Mutex<VecDeque<f32>>> = Arc::default();
                let q = queue.clone();
                let open = || -> Option<(cpal::Stream, u32, u16)> {
                    let dev = cpal::default_host()
                        .output_devices()
                        .ok()?
                        .find(|d| d.name().ok().as_deref() == Some(cable.as_str()))?;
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
                            |e| tracing::warn!(error = %e, "shared microphone playback"),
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

#[cfg(test)]
mod tests {
    /// On a real PC: records a second of the microphone (run with --ignored --nocapture).
    #[test]
    #[ignore = "needs a real microphone"]
    fn records_the_microphone() {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        use std::sync::Arc;
        println!("virtual cable: {:?}", super::virtual_mic());
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let cap = super::start_capture(Box::new(move |rate, ch, s| {
            if n2.fetch_add(s.len(), Relaxed) == 0 {
                println!("recording at {rate} Hz, {ch} channel(s)");
            }
        }));
        assert!(cap.is_some(), "no microphone");
        std::thread::sleep(std::time::Duration::from_secs(1));
        drop(cap);
        println!("samples in a second: {}", n.load(Relaxed));
        assert!(n.load(Relaxed) > 8000);
    }
}
