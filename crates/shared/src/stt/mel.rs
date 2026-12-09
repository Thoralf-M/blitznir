//! Cohere Transcribe's front end: the reference processor's normalized log-mel features
//! (pre-emphasis 0.97, centered 512-point STFT of a 400-sample symmetric Hann window, hop 160,
//! 128 Slaney mel bands over 0–8 kHz, log, each band normalized over the clip), without dither.

use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const BANDS: usize = 128;
const N_FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const BINS: usize = N_FFT / 2 + 1;

pub struct Mel {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// BANDS × BINS, row-major.
    filters: Vec<f32>,
}

/// Slaney's mel scale: linear below 1 kHz, logarithmic above (librosa, htk=False).
fn hz_to_mel(hz: f64) -> f64 {
    let step = 6.4_f64.ln() / 27.0;
    match hz < 1000.0 {
        true => hz * 3.0 / 200.0,
        false => 15.0 + (hz / 1000.0).ln() / step,
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    let step = 6.4_f64.ln() / 27.0;
    match mel < 15.0 {
        true => mel * 200.0 / 3.0,
        false => 1000.0 * ((mel - 15.0) * step).exp(),
    }
}

/// librosa.filters.mel(sr=16000, n_fft=512, n_mels=128, norm="slaney").
fn filters() -> Vec<f32> {
    let top = hz_to_mel(8000.0);
    let hz: Vec<f64> = (0..BANDS + 2)
        .map(|i| mel_to_hz(top * i as f64 / (BANDS + 1) as f64))
        .collect();
    let mut out = vec![0.0; BANDS * BINS];
    for b in 0..BANDS {
        let (lo, mid, hi) = (hz[b], hz[b + 1], hz[b + 2]);
        let norm = 2.0 / (hi - lo);
        for k in 0..BINS {
            let f = 8000.0 * k as f64 / (BINS - 1) as f64;
            let w = ((f - lo) / (mid - lo)).min((hi - f) / (hi - mid)).max(0.0);
            out[b * BINS + k] = (w * norm) as f32;
        }
    }
    out
}

impl Mel {
    pub fn new() -> Mel {
        let pad = (N_FFT - WINDOW) / 2;
        let mut window = vec![0.0; N_FFT];
        for (n, w) in window[pad..pad + WINDOW].iter_mut().enumerate() {
            let x = 2.0 * std::f32::consts::PI * n as f32 / (WINDOW - 1) as f32;
            *w = 0.5 - 0.5 * x.cos();
        }
        Mel {
            fft: RealFftPlanner::new().plan_fft_forward(N_FFT),
            window,
            filters: filters(),
        }
    }

    /// One row of BANDS per 10 ms of `pcm` (16 kHz), row-major, normalized per band.
    pub fn features(&self, pcm: &[f32]) -> Vec<f32> {
        let frames = pcm.len() / HOP;
        let mut x = vec![0.0; pcm.len() + N_FFT];
        for (i, s) in pcm.iter().enumerate() {
            let prev = if i == 0 { 0.0 } else { 0.97 * pcm[i - 1] };
            x[i + N_FFT / 2] = s - prev;
        }
        let (mut input, mut spectrum) = (self.fft.make_input_vec(), self.fft.make_output_vec());
        let mut out = vec![0.0; frames * BANDS];
        for f in 0..frames {
            let start = f * HOP;
            for (i, v) in input.iter_mut().enumerate() {
                *v = x[start + i] * self.window[i];
            }
            if self.fft.process(&mut input, &mut spectrum).is_err() {
                continue; // the buffers come from this plan: never
            }
            let power: Vec<f32> = spectrum.iter().map(|c| c.norm_sqr()).collect();
            for b in 0..BANDS {
                let row = &self.filters[b * BINS..(b + 1) * BINS];
                let e: f32 = row.iter().zip(&power).map(|(w, p)| w * p).sum();
                out[f * BANDS + b] = (e + 2_f32.powi(-24)).ln();
            }
        }
        normalize(&mut out, frames);
        out
    }
}

/// Each band to mean 0 and (sample) standard deviation 1 over the frames.
fn normalize(out: &mut [f32], frames: usize) {
    if frames == 0 {
        return;
    }
    for b in 0..BANDS {
        let band = || (0..frames).map(|f| f * BANDS + b);
        let mean = band().map(|i| out[i]).sum::<f32>() / frames as f32;
        let var = match frames > 1 {
            true => band().map(|i| (out[i] - mean).powi(2)).sum::<f32>() / (frames - 1) as f32,
            false => 0.0,
        };
        let std = var.sqrt() + 1e-5;
        for i in band() {
            out[i] = (out[i] - mean) / std;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_match_the_reference_processor() {
        // values of the 128 × 257 matrix the reference ships (melser's frontend.f32)
        let f = filters();
        let at = |b: usize, k: usize| f[b * BINS + k];
        assert!((at(0, 1) - 0.028_377_542).abs() < 1e-6, "{}", at(0, 1));
        assert!((at(64, 54) - 0.011_216_706).abs() < 1e-6, "{}", at(64, 54));
        assert_eq!(at(64, 53), 0.0);
        assert_eq!(at(127, 0), 0.0);
    }

    #[test]
    fn features_are_normalized_rows_per_10_ms() {
        let pcm: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        let out = Mel::new().features(&pcm);
        assert_eq!(out.len(), 100 * BANDS);
        let mean: f32 = (0..100).map(|f| out[f * BANDS + 10]).sum::<f32>() / 100.0;
        assert!(mean.abs() < 1e-3);
    }
}
