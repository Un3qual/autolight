use super::{FEATURE_COUNT, Profile, STEP_SECONDS, TIMBRE_COUNT, check_cancel};
use crate::centered_fft::CenteredFft;
use std::sync::atomic::AtomicBool;
const MEL_COUNT: usize = 40;
pub struct Stream {
    rate: u32,
    pub(super) stft: CenteredFft,
    pub(super) powers: Vec<f64>,
    mel_filters: Vec<Vec<(usize, f64)>>,
    pitch_filters: Vec<(usize, usize, f64)>,
    dct: [[f64; MEL_COUNT]; TIMBRE_COUNT],
    pub(super) features: Vec<[f32; FEATURE_COUNT]>,
    levels_db: Vec<f32>,
    level_sum: f64,
    sum: [f64; FEATURE_COUNT],
    count: usize,
}

impl Stream {
    pub fn new(rate: u32, channels: u16) -> Result<Self, String> {
        autolight_audio::validate_channels(usize::from(channels))?;
        autolight_audio::validate_sample_rate(rate)?;
        let n = 2_usize.pow((f64::from(rate) * 2048.0 / 22050.0).log2().round() as u32);
        let hop = (f64::from(rate) * 512.0 / 22050.0).round() as usize;
        let frequencies: Vec<_> = (0..=n / 2)
            .map(|i| i as f64 * f64::from(rate) / n as f64)
            .collect();
        let mel: Vec<_> = frequencies
            .iter()
            .map(|frequency| 2595.0 * (1.0 + frequency / 700.0).log10())
            .collect();
        // Preserve the measured 22.05 kHz prototype's mel range at native rates.
        let mel_max = 2595.0 * (1.0 + (f64::from(rate) / 2.0).min(11025.0) / 700.0).log10();
        let edges: Vec<_> = (0..MEL_COUNT + 2)
            .map(|i| i as f64 * mel_max / (MEL_COUNT + 1) as f64)
            .collect();
        let mel_filters = edges
            .windows(3)
            .map(|edge| {
                mel.iter()
                    .enumerate()
                    .filter_map(|(i, value)| {
                        let weight = ((value - edge[0]) / (edge[1] - edge[0]))
                            .min((edge[2] - value) / (edge[2] - edge[1]));
                        (weight > 0.0).then_some((i, weight))
                    })
                    .collect()
            })
            .collect();
        let pitch_filters = frequencies
            .iter()
            .enumerate()
            .filter_map(|(i, frequency)| {
                if !(55.0..=4000.0).contains(frequency) {
                    return None;
                }
                let pitch = 69.0 + 12.0 * (frequency / 440.0).log2();
                let note = pitch.round() as i32;
                Some((
                    i,
                    note.rem_euclid(12) as usize,
                    (1.0 - (pitch - f64::from(note)).abs()).max(0.0),
                ))
            })
            .collect();
        let dct = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                (2.0 / MEL_COUNT as f64).sqrt()
                    * (std::f64::consts::PI * (j as f64 + 0.5) * (i + 1) as f64 / MEL_COUNT as f64)
                        .cos()
            })
        });
        Ok(Self {
            rate,
            stft: CenteredFft::new(n, hop, channels),
            powers: vec![0.0; n / 2 + 1],
            mel_filters,
            pitch_filters,
            dct,
            features: Vec::new(),
            levels_db: Vec::new(),
            level_sum: 0.0,
            sum: [0.0; FEATURE_COUNT],
            count: 0,
        })
    }

    /// Accepts arbitrarily split interleaved chunks; all input samples must be finite.
    pub fn push(&mut self, samples: &[f32], cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        for (i, sample) in samples.iter().copied().enumerate() {
            if i % 1024 == 0 {
                check_cancel(cancel)?;
            }
            if !sample.is_finite() {
                return Err("Section analysis requires finite audio samples.".into());
            }
            // Floating-point decoders may exceed full scale; bound FFT power without overflow.
            if self.stft.feed(sample.clamp(-1.0, 1.0)) {
                self.process(cancel)?;
                self.stft.next += self.stft.hop;
            }
        }
        check_cancel(cancel)
    }

    fn process(&mut self, cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        self.powers.fill(0.0);
        let scale = (2048.0 / self.stft.n as f64).powi(2) / self.stft.channels as f64;
        for channel in 0..self.stft.channels {
            check_cancel(cancel)?;
            let spectrum = self
                .stft
                .transform(channel)
                .map_err(|error| format!("Section FFT failed: {error}"))?;
            check_cancel(cancel)?;
            for (sum, bin) in self.powers.iter_mut().zip(spectrum) {
                *sum += f64::from(bin.norm_sqr()) * scale;
            }
        }
        let mel: [f64; MEL_COUNT] = std::array::from_fn(|i| {
            self.mel_filters[i]
                .iter()
                .map(|(bin, weight)| self.powers[*bin] * weight)
                .sum::<f64>()
                .ln_1p()
        });
        let mut feature = [0.0; FEATURE_COUNT];
        for (value, weights) in feature[..TIMBRE_COUNT].iter_mut().zip(&self.dct) {
            *value = mel
                .iter()
                .zip(weights)
                .map(|(power, weight)| power * weight)
                .sum();
        }
        for &(bin, pitch, weight) in &self.pitch_filters {
            feature[TIMBRE_COUNT + pitch] += self.powers[bin] * weight;
        }
        let total = feature[TIMBRE_COUNT..].iter().sum::<f64>().max(1e-10);
        for value in &mut feature[TIMBRE_COUNT..] {
            *value /= total;
        }
        let center = self.stft.frames - self.stft.n / 2;
        let bin = (center as f64 / f64::from(self.rate) / STEP_SECONDS).floor() as usize;
        if bin > self.features.len() {
            self.flush();
        }
        self.level_sum += self
            .stft
            .rings
            .iter()
            .flat_map(|r| r.iter())
            .map(|v| f64::from(*v).powi(2))
            .sum::<f64>()
            / (self.stft.n * self.stft.channels) as f64;
        for (sum, value) in self.sum.iter_mut().zip(feature) {
            *sum += value;
        }
        self.count += 1;
        Ok(())
    }

    fn flush(&mut self) {
        if self.count > 0 {
            self.features
                .push(self.sum.map(|value| (value / self.count as f64) as f32));
            self.levels_db
                .push((10.0 * (self.level_sum / self.count as f64).max(1e-10).log10()) as f32);
            self.level_sum = 0.0;
            self.sum.fill(0.0);
            self.count = 0;
        }
    }

    pub fn finish(mut self, cancel: &AtomicBool) -> Result<Profile, String> {
        check_cancel(cancel)?;
        if self.stft.channel != 0 {
            return Err("Section audio ended with an incomplete interleaved frame.".into());
        }
        let real_frames = self.stft.frames;
        // Complete centered windows only while their centers remain inside the real source.
        while self.stft.next - self.stft.n / 2 < real_frames {
            check_cancel(cancel)?;
            while self.stft.frames < self.stft.next {
                for _ in 0..self.stft.channels {
                    self.stft.feed(0.0);
                }
            }
            self.process(cancel)?;
            self.stft.next += self.stft.hop;
        }
        self.flush();
        let duration = real_frames as f64 / f64::from(self.rate);
        let bins = (duration / STEP_SECONDS).ceil() as usize;
        // A sub-hop tail has no extra FFT center; extend its neighbouring descriptor.
        let last = self
            .features
            .last()
            .copied()
            .unwrap_or([0.0; FEATURE_COUNT]);
        self.features.resize(bins, last);
        let last_level = self.levels_db.last().copied().unwrap_or(-100.0);
        self.levels_db.resize(bins, last_level);
        check_cancel(cancel)?;
        Ok(Profile {
            features: self.features,
            levels_db: self.levels_db,
            sonara_boundaries: None,
            duration,
            step_seconds: STEP_SECONDS,
        })
    }
}
