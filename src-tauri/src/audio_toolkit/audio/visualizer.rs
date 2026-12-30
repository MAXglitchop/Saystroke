use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::sync::Arc;

// `db` below is not true dBFS: it's a per-bin average divided by the FFT
// window size, which lands ~20 dB low for speech. So this window is calibrated
// against measured mic audio (dictation ~-32 dBFS, room tone ~-48 dBFS) rather
// than absolute dBFS. The old -55/-8 left speech ~1 px above the overlay's
// floor, which reads as a frozen waveform (#1694). Not lowered past -68: at
// -70 a noisy room starts making the idle waveform twitch.
const DB_MIN: f32 = -68.0;
const DB_MAX: f32 = -30.0;
const GAIN: f32 = 1.3;
const CURVE_POWER: f32 = 0.7;

pub struct AudioVisualiser {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bucket_ranges: Vec<(usize, usize)>,
    fft_input: Vec<Complex32>,
    noise_floor: Vec<f32>,
    buffer: Vec<f32>,
    window_size: usize,
    buckets: usize,
}

impl AudioVisualiser {
    pub fn new(
        sample_rate: u32,
        window_size: usize,
        buckets: usize,
        freq_min: f32,
        freq_max: f32,
    ) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(window_size);

        // Pre-compute Hann window
        let window: Vec<f32> = (0..window_size)
            .map(|i| {
                0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / window_size as f32).cos())
            })
            .collect();

        // Pre-compute bucket frequency ranges with true perceptual log spacing
        let nyquist = sample_rate as f32 / 2.0;
        let freq_min = freq_min.max(1.0).min(nyquist);
        let freq_max = freq_max.max(freq_min + 1.0).min(nyquist);
        let ratio = freq_max / freq_min;

        let mut bucket_ranges = Vec::with_capacity(buckets);

        for b in 0..buckets {
            let start_hz = freq_min * ratio.powf(b as f32 / buckets as f32);
            let end_hz = freq_min * ratio.powf((b + 1) as f32 / buckets as f32);

            let start_bin = ((start_hz * window_size as f32) / sample_rate as f32) as usize;
            let mut end_bin = ((end_hz * window_size as f32) / sample_rate as f32) as usize;

            // Ensure each bucket has at least one bin
            if end_bin <= start_bin {
                end_bin = start_bin + 1;
            }

            // Clamp to valid range
            let start_bin = start_bin.min(window_size / 2 - 1);
            let end_bin = end_bin.min(window_size / 2).max(start_bin + 1);

            bucket_ranges.push((start_bin, end_bin));
        }

        Self {
            fft,
            window,
            bucket_ranges,
            fft_input: vec![Complex32::new(0.0, 0.0); window_size],
            noise_floor: vec![-40.0; buckets], // Initialize to reasonable noise floor
            buffer: Vec::with_capacity(window_size * 2),
            window_size,
            buckets,
        }
    }

    pub fn feed(&mut self, samples: &[f32]) -> Option<Vec<f32>> {
        // Add new samples to buffer
        self.buffer.extend_from_slice(samples);

        // Only process if we have enough samples
        if self.buffer.len() < self.window_size {
            return None;
        }

        // Take the required window of samples
        let window_samples = &self.buffer[..self.window_size];

        // Remove DC component
        let mean = window_samples.iter().sum::<f32>() / self.window_size as f32;

        // Apply window function and prepare FFT input
        for (i, &sample) in window_samples.iter().enumerate() {
            let windowed_sample = (sample - mean) * self.window[i];
            self.fft_input[i] = Complex32::new(windowed_sample, 0.0);
        }

        // Perform FFT
        self.fft.process(&mut self.fft_input);

        // Compute power spectrum and bucket levels
        let mut buckets = vec![0.0; self.buckets];

        for (bucket_idx, &(start_bin, end_bin)) in self.bucket_ranges.iter().enumerate() {
            if start_bin >= end_bin || end_bin > self.fft_input.len() / 2 {
                continue;
            }

            // Calculate average power in this frequency range
            let mut power_sum = 0.0;
            for bin_idx in start_bin..end_bin {
                let magnitude = self.fft_input[bin_idx].norm();
                power_sum += magnitude * magnitude;
            }

            let avg_power = power_sum / (end_bin - start_bin) as f32;

            // Convert to dB with proper scaling
            let db = if avg_power > 1e-12 {
                20.0 * (avg_power.sqrt() / self.window_size as f32).log10()
            } else {
                -80.0 // Very low floor for zero power
            };

            // Only update noise floor when signal is quiet (below current floor + 10dB)
            if db < self.noise_floor[bucket_idx] + 10.0 {
                const NOISE_ALPHA: f32 = 0.001; // Very slow adaptation
                self.noise_floor[bucket_idx] =
                    NOISE_ALPHA * db + (1.0 - NOISE_ALPHA) * self.noise_floor[bucket_idx];
            }

            // Map configurable dB range to 0-1 with gain, gentle upper-frequency
            // vocal presence tilt, and curve shaping so harmonics/consonants keep
            // lively balance alongside lower vocal fundamentals.
            let norm_idx = if self.buckets > 1 {
                bucket_idx as f32 / (self.buckets - 1) as f32
            } else {
                0.0
            };
            let tilt = 1.0 + 0.65 * norm_idx;
            let normalized = ((db - DB_MIN) / (DB_MAX - DB_MIN)).clamp(0.0, 1.0);
            buckets[bucket_idx] = (normalized * GAIN * tilt).powf(CURVE_POWER).clamp(0.0, 1.0);
        }

        // Fold low->high speech bands center-outward with odd/even interleaving so
        // voice energy blooms symmetrically across center, left, and right bars
        // instead of clustering solely on the left edge.
        let n = buckets.len();
        let mut out = vec![0.0; n];
        if n >= 2 {
            let pairs = n / 2;
            let mid_l = pairs - 1;
            let mid_r = n - pairs;
            for p in 0..pairs {
                out[mid_l - p] = buckets[p * 2];
                out[mid_r + p] = buckets[p * 2 + 1];
            }
            if n % 2 == 1 {
                out[pairs] = buckets[n - 1];
            }
        } else if n == 1 {
            out[0] = buckets[0];
        }

        // Symmetric neighbor smoothing (non-in-place so left & right match identically)
        let mut smoothed = out.clone();
        for i in 0..n {
            if n < 3 {
                break;
            }
            let l = if i > 0 { out[i - 1] } else { out[i] };
            let r = if i + 1 < n { out[i + 1] } else { out[i] };
            smoothed[i] = out[i] * 0.62 + l * 0.19 + r * 0.19;
        }

        // Clear processed samples from buffer
        self.buffer.clear();

        Some(smoothed)
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        // Reset noise floor to initial values
        self.noise_floor.fill(-40.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocal_tone_balances_across_center_left_and_right() {
        let sr = 16_000u32;
        let win = 512usize;
        let mut vis = AudioVisualiser::new(sr, win, 30, 120.0, 3800.0);
        // Synthesize realistic voiced speech harmonic stack (200 Hz + 500 Hz + 1100 Hz + 2200 Hz)
        let samples: Vec<f32> = (0..win)
            .map(|i| {
                let t = i as f32 / sr as f32;
                0.08 * (std::f32::consts::TAU * 200.0 * t).sin()
                    + 0.05 * (std::f32::consts::TAU * 500.0 * t).sin()
                    + 0.03 * (std::f32::consts::TAU * 1100.0 * t).sin()
                    + 0.015 * (std::f32::consts::TAU * 2200.0 * t).sin()
            })
            .collect();
        let bars = vis.feed(&samples).expect("full window emits 30 bars");
        assert_eq!(bars.len(), 30);
        let left_avg: f32 = bars[..15].iter().sum::<f32>() / 15.0;
        let right_avg: f32 = bars[15..].iter().sum::<f32>() / 15.0;
        let outer_max = bars[..8].iter().chain(bars[22..].iter()).copied().fold(0.0_f32, f32::max);
        assert!(left_avg > 0.1 && right_avg > 0.1, "both halves active: L={left_avg}, R={right_avg}");
        assert!((left_avg - right_avg).abs() < 0.18, "balanced L/R: L={left_avg}, R={right_avg}");
        assert!(outer_max > 0.1, "outer wings react to harmonics: {outer_max}");

        // Digital silence stays flat
        let silence = vec![0.0_f32; win];
        let quiet = vis.feed(&silence).expect("silence emits 30 bars");
        assert!(quiet.iter().all(|&v| v == 0.0));
    }
}
