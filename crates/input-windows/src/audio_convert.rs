//! Sound format conversion shared by every system's sound code (portable).

/// Interleaved i16 at (rate, ch) → interleaved f32 at (out_rate, out_ch): channel mapping
/// (mono ↔ stereo, extra channels dropped) and linear resampling.
pub fn convert(pcm: &[i16], rate: u32, ch: u16, out_rate: u32, out_ch: u16) -> Vec<f32> {
    let (ch, out_ch) = (ch.max(1) as usize, out_ch.max(1) as usize);
    let frames = pcm.len() / ch;
    let sample = |f: usize, c: usize| -> f32 {
        let c = if c < ch { c } else { c % ch };
        pcm[f * ch + c] as f32 / i16::MAX as f32
    };
    let out_frames = if rate == out_rate {
        frames
    } else {
        (frames as u64 * out_rate as u64 / rate.max(1) as u64) as usize
    };
    let mut out = Vec::with_capacity(out_frames * out_ch);
    for i in 0..out_frames {
        let pos = i as f64 * rate as f64 / out_rate as f64;
        let f0 = (pos as usize).min(frames.saturating_sub(1));
        let f1 = (f0 + 1).min(frames.saturating_sub(1));
        let t = (pos - f0 as f64) as f32;
        for c in 0..out_ch {
            let v = if ch == 1 || out_ch > 1 || c > 0 {
                sample(f0, c) * (1.0 - t) + sample(f1, c) * t
            } else {
                // stereo → mono: average the first two channels
                ((sample(f0, 0) + sample(f0, 1)) / 2.0) * (1.0 - t)
                    + ((sample(f1, 0) + sample(f1, 1)) / 2.0) * t
            };
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::convert;

    #[test]
    fn converts_channels_and_rates() {
        // Same format: values only rescale.
        let v = convert(&[16384, -16384], 48_000, 2, 48_000, 2);
        assert!((v[0] - 0.5).abs() < 0.01 && (v[1] + 0.5).abs() < 0.01);
        // Mono → stereo duplicates.
        let v = convert(&[16384], 48_000, 1, 48_000, 2);
        assert_eq!(v.len(), 2);
        assert!((v[0] - v[1]).abs() < 1e-6);
        // 48 kHz → 96 kHz doubles the frames.
        assert_eq!(convert(&[0; 480], 48_000, 1, 96_000, 1).len(), 960);
    }
}
