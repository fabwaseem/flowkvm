//! Webcam sharing: use one PC's camera in apps on another PC.
//!
//! The PC with the camera captures it and sends JPEG frames over the transfer link: the
//! camera's own MJPEG frames as they come when it has them (no work for this PC), otherwise
//! frames it encodes. The PC that uses it decodes them to NV12 and hands them to a virtual
//! camera (OBS Virtual Camera on Windows), which apps choose like any camera.

use nokhwa::utils::{
    CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType, Resolution,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Frames go out at this size at most (and the virtual camera shows this size).
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
pub const FPS: u32 = 30;

/// A JPEG frame: (width, height, JPEG bytes).
pub type FrameSink = Box<dyn FnMut(u16, u16, Vec<u8>) + Send>;

/// Captures the camera while it lives.
pub struct CamCapture {
    stop: Arc<AtomicBool>,
}

impl Drop for CamCapture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Start capturing the first camera; `cb` gets each frame as JPEG.
pub fn start_capture(mut cb: FrameSink) -> Option<CamCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let (ok_tx, ok_rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("flowkvm-camera".into())
        .spawn(move || {
            // macOS: ask for camera access (once; Info.plist explains why).
            #[cfg(target_os = "macos")]
            {
                let (tx, rx) = mpsc::channel::<bool>();
                nokhwa::nokhwa_initialize(move |granted| {
                    let _ = tx.send(granted);
                });
                if !rx.recv_timeout(Duration::from_secs(60)).unwrap_or(false) {
                    tracing::warn!("camera access not allowed");
                    let _ = ok_tx.send(false);
                    return;
                }
            }
            let want = CameraFormat::new(Resolution::new(WIDTH, HEIGHT), FrameFormat::MJPEG, FPS);
            let formats = [FrameFormat::MJPEG, FrameFormat::YUYV, FrameFormat::NV12];
            let cam = nokhwa::Camera::new(
                CameraIndex::Index(0),
                RequestedFormat::with_formats(RequestedFormatType::Closest(want), &formats),
            );
            let mut cam = match cam {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(error = %e, "no camera");
                    let _ = ok_tx.send(false);
                    return;
                }
            };
            if let Err(e) = cam.open_stream() {
                tracing::warn!(error = %e, "couldn't open the camera");
                let _ = ok_tx.send(false);
                return;
            }
            let f = cam.camera_format();
            tracing::info!(format = %f, "sharing this PC's camera");
            let _ = ok_tx.send(true);
            while !stop2.load(Relaxed) {
                let frame = match cam.frame() {
                    Ok(f) => f,
                    Err(e) => {
                        tracing::warn!(error = %e, "camera frame");
                        std::thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                };
                let res = frame.resolution();
                let (w, h) = (res.width(), res.height());
                let jpeg = match frame.source_frame_format() {
                    FrameFormat::MJPEG => Some(frame.buffer().to_vec()),
                    FrameFormat::YUYV => encode_rgb(&yuyv_to_rgb(frame.buffer(), w, h), w, h),
                    FrameFormat::NV12 => encode_rgb(&nv12_to_rgb(frame.buffer(), w, h), w, h),
                    _ => None,
                };
                if let Some(j) = jpeg {
                    cb(w as u16, h as u16, j);
                }
            }
            let _ = cam.stop_stream();
        })
        .ok()?;
    ok_rx
        .recv_timeout(Duration::from_secs(8))
        .ok()
        .filter(|ok| *ok)
        .map(|_| CamCapture { stop })
}

fn encode_rgb(rgb: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let enc = jpeg_encoder::Encoder::new(&mut out, 75);
    enc.encode(rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(out)
}

fn clamp(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn yuv_to_rgb(y: i32, u: i32, v: i32) -> [u8; 3] {
    let (c, d, e) = (y - 16, u - 128, v - 128);
    [
        clamp((298 * c + 409 * e + 128) >> 8),
        clamp((298 * c - 100 * d - 208 * e + 128) >> 8),
        clamp((298 * c + 516 * d + 128) >> 8),
    ]
}

fn yuyv_to_rgb(b: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for p in b.as_chunks::<4>().0.iter().take((w * h / 2) as usize) {
        let (y0, u, y1, v) = (p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32);
        out.extend_from_slice(&yuv_to_rgb(y0, u, v));
        out.extend_from_slice(&yuv_to_rgb(y1, u, v));
    }
    out
}

fn nv12_to_rgb(b: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut out = Vec::with_capacity(w * h * 3);
    if b.len() < w * h * 3 / 2 {
        return out;
    }
    let (ys, uv) = b.split_at(w * h);
    for row in 0..h {
        for col in 0..w {
            let y = ys[row * w + col] as i32;
            let i = (row / 2) * w + (col & !1);
            out.extend_from_slice(&yuv_to_rgb(y, uv[i] as i32, uv[i + 1] as i32));
        }
    }
    out
}

/// Decode a JPEG frame into NV12 at `out_w` × `out_h` (scaled to fit), for the virtual
/// camera.
pub fn jpeg_to_nv12(jpeg: &[u8], out_w: u32, out_h: u32) -> Option<Vec<u8>> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(jpeg, opts);
    let rgb = dec.decode().ok()?;
    let (w, h) = dec.dimensions()?;
    if rgb.len() < w * h * 3 {
        return None;
    }
    let (ow, oh) = (out_w as usize, out_h as usize);
    let mut y_plane = vec![0u8; ow * oh];
    let mut uv_plane = vec![128u8; ow * oh / 2];
    let px = |ox: usize, oy: usize| -> [i32; 3] {
        let sx = (ox * w / ow).min(w - 1);
        let sy = (oy * h / oh).min(h - 1);
        let i = (sy * w + sx) * 3;
        [rgb[i] as i32, rgb[i + 1] as i32, rgb[i + 2] as i32]
    };
    for oy in 0..oh {
        for ox in 0..ow {
            let [r, g, b] = px(ox, oy);
            y_plane[oy * ow + ox] = clamp(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16);
            if oy % 2 == 0 && ox % 2 == 0 {
                let i = (oy / 2) * ow + ox;
                uv_plane[i] = clamp(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128);
                uv_plane[i + 1] = clamp(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128);
            }
        }
    }
    y_plane.extend_from_slice(&uv_plane);
    Some(y_plane)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jpeg_becomes_nv12_of_the_right_size() {
        // A 64×32 picture, red on the left half.
        let (w, h) = (64u32, 32u32);
        let mut rgb = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                rgb.extend_from_slice(if x < w / 2 {
                    &[255, 0, 0]
                } else {
                    &[0, 0, 255]
                });
            }
        }
        let jpeg = encode_rgb(&rgb, w, h).unwrap();
        let nv12 = jpeg_to_nv12(&jpeg, 32, 16).unwrap();
        assert_eq!(nv12.len(), 32 * 16 * 3 / 2);
        // Red: Y about 82, V high; blue: Y about 41, U high.
        assert!((70..95).contains(&nv12[0]), "Y of red {}", nv12[0]);
        let uv = &nv12[32 * 16..];
        assert!(uv[1] > 200, "V of red {}", uv[1]);
        assert!(uv[30] > 200, "U of blue {}", uv[30]);
    }

    /// On a real PC: captures a few frames from the camera (run with --ignored --nocapture).
    #[test]
    #[ignore = "needs a real camera"]
    fn captures_the_camera() {
        use std::sync::atomic::AtomicUsize;
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let cap = start_capture(Box::new(move |w, h, j| {
            if n2.fetch_add(1, Relaxed) == 0 {
                println!("first frame {w}×{h}, {} bytes of JPEG", j.len());
                let nv = jpeg_to_nv12(&j, WIDTH, HEIGHT);
                println!("decoded: {:?}", nv.map(|v| v.len()));
            }
        }));
        assert!(cap.is_some(), "no camera");
        std::thread::sleep(Duration::from_secs(2));
        drop(cap);
        println!("frames in 2 s: {}", n.load(Relaxed));
        assert!(n.load(Relaxed) > 5);
    }
}
