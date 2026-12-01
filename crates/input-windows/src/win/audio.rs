//! Sound that follows the pointer: capture what this PC plays (WASAPI loopback) and play sound
//! from another PC. Streams live on their own threads (they can't move between threads).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Called with (sample rate, channels, interleaved samples) about every 10 ms.
pub type AudioCallback = Box<dyn FnMut(u32, u16, &[i16]) + Send>;

/// Captures while it lives.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

/// Start capturing what the default output device plays. `None` when there is no device.
pub fn start_audio_capture(mut cb: AudioCallback) -> Option<AudioCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let (ok_tx, ok_rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("flowkvm-audio-capture".into())
        .spawn(move || {
            let run = || -> Option<cpal::Stream> {
                let dev = cpal::default_host().default_output_device()?;
                let cfg = dev.default_output_config().ok()?;
                let (rate, ch) = (cfg.sample_rate().0, cfg.channels());
                let chunk = (rate as usize / 100) * ch as usize; // 10 ms
                let mut buf: Vec<i16> = Vec::with_capacity(chunk * 2);
                let err = |e| eprintln!("audio capture: {e}");
                // Building an input stream on an output device captures what it plays.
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
        .map(|_| AudioCapture { stop })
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

pub use crate::audio_convert::convert;
