use super::{FEATURE_COUNT, Measurements, Profile, STEP_SECONDS, check_cancel};
use crate::pcm::read_chunks;
use autolight_audio::source::WaveformSource;
use ebur128::{EbuR128, Mode};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex64};
use std::sync::{Arc, OnceLock, atomic::AtomicBool};
pub fn analyze(
    source: &WaveformSource,
    cancel: &AtomicBool,
    progress: &crate::job_progress::JobProgress,
) -> Result<Profile, String> {
    check_cancel(cancel)?;
    if !source.duration_seconds().is_finite() || source.duration_seconds() > 3600.0 {
        return Err("Energy analysis supports audio up to 60 minutes long.".into());
    }
    let mut reader = source.open_pcm()?;
    let spec = reader.spec();
    let mut stream = Stream::new(spec.sample_rate, spec.channels)?;
    read_chunks(
        &mut reader,
        source.frames,
        progress,
        || check_cancel(cancel),
        |samples| stream.push(samples, cancel),
    )?;
    progress.indeterminate();
    let profile = stream.finish(cancel)?;
    source.validate_audio(reader.into_inner().get_ref())?;
    check_cancel(cancel)?;
    Ok(profile)
}

pub(super) struct Stream {
    rate: u32,
    channels: usize,
    bin_frames: usize,
    total_samples: usize,
    samples: Vec<f32>,
    window: Vec<f64>,
    fft: Arc<dyn RealToComplex<f64>>,
    buffer: Vec<f64>,
    spectrum: Vec<Complex64>,
    scratch: Vec<Complex64>,
    spectral_powers: Vec<f64>,
    previous: Option<[f32; FEATURE_COUNT]>,
    meter: EbuR128,
    profile: Measurements,
}
impl Stream {
    pub(super) fn new(rate: u32, channels: u16) -> Result<Self, String> {
        autolight_audio::validate_channels(usize::from(channels))?;
        autolight_audio::validate_sample_rate(rate)?;
        let bin_frames = (f64::from(rate) * STEP_SECONDS).round() as usize;
        let n = bin_frames.next_power_of_two();
        let fft = RealFftPlanner::new().plan_fft_forward(n);
        let meter = EbuR128::new(u32::from(channels), rate, Mode::M)
            .map_err(|e| format!("Cannot initialize LUFS: {e}"))?;
        Ok(Self {
            rate,
            channels: usize::from(channels),
            bin_frames,
            total_samples: 0,
            samples: Vec::with_capacity(bin_frames * usize::from(channels)),
            window: (0..bin_frames)
                .map(|i| {
                    autolight_audio::window::WindowFunction::Hann
                        .coefficient(std::f64::consts::TAU * i as f64 / bin_frames as f64)
                })
                .collect(),
            buffer: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            spectral_powers: vec![0.0; n / 2 + 1],
            previous: None,
            meter,
            profile: Measurements {
                powers: Vec::new(),
                band_powers: Vec::new(),
                momentary_lufs: Vec::new(),
                positive_flux: Vec::new(),
                rhythmic_floor: OnceLock::new(),
                features: Vec::new(),
                duration: 0.0,
                step_seconds: bin_frames as f64 / f64::from(rate),
            },
        })
    }
    pub(super) fn push(&mut self, samples: &[f32], cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        for &sample in samples {
            if !sample.is_finite() {
                return Err("Audio contains nonfinite samples.".into());
            }
            self.samples.push(sample);
            self.total_samples += 1;
            if self.samples.len() == self.bin_frames * self.channels {
                self.flush(cancel)?;
            }
        }
        Ok(())
    }
    fn flush(&mut self, cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        let frames = self.samples.len() / self.channels;
        let power: f64 = self
            .samples
            .iter()
            .map(|s| f64::from(*s).powi(2))
            .sum::<f64>()
            / self.samples.len() as f64;
        self.profile.powers.push(power);
        self.meter
            .add_frames_f32(&self.samples)
            .map_err(|e| format!("Cannot measure LUFS: {e}"))?;
        let lufs = self
            .meter
            .loudness_momentary()
            .map_err(|e| format!("Cannot measure LUFS: {e}"))?;
        self.profile.momentary_lufs.push(lufs.max(-120.0) as f32);
        self.spectral_powers.fill(0.0);
        if frames < self.bin_frames {
            // A short tail needs its own window; the first point of a full Hann window is zero.
            for (i, value) in self.window.iter_mut().enumerate().take(frames) {
                *value = if frames == 1 {
                    1.0
                } else {
                    autolight_audio::window::WindowFunction::Hann
                        .coefficient(std::f64::consts::TAU * i as f64 / frames as f64)
                };
            }
        }
        let window_power: f64 = self.window[..frames].iter().map(|v| v * v).sum();
        let denominator =
            (self.buffer.len() as f64 * window_power * self.channels as f64).max(f64::EPSILON);
        for channel in 0..self.channels {
            check_cancel(cancel)?;
            self.buffer.fill(0.0);
            for (i, value) in self.buffer.iter_mut().enumerate().take(frames) {
                *value = f64::from(self.samples[i * self.channels + channel]) * self.window[i];
            }
            self.fft
                .process_with_scratch(&mut self.buffer, &mut self.spectrum, &mut self.scratch)
                .map_err(|e| format!("Energy FFT failed: {e}"))?;
            for (i, (sum, value)) in self
                .spectral_powers
                .iter_mut()
                .zip(&self.spectrum)
                .enumerate()
            {
                let factor = if i == 0 || i == self.buffer.len() / 2 {
                    1.0
                } else {
                    2.0
                };
                *sum += value.norm_sqr() * factor / denominator;
            }
        }
        let mut bands = [0.0; 3];
        let mut features = [0.0_f64; FEATURE_COUNT];
        let upper = f64::from(self.rate) / 2.0;
        for (i, power) in self.spectral_powers.iter().enumerate() {
            let frequency = i as f64 * f64::from(self.rate) / self.buffer.len() as f64;
            let band = if frequency < 250.0 {
                0
            } else if frequency < 2000.0 {
                1
            } else {
                2
            };
            bands[band] += power;
            if frequency >= 30.0 {
                let feature = (((frequency / 30.0).ln() / (upper / 30.0).ln())
                    * FEATURE_COUNT as f64)
                    .floor() as usize;
                features[feature.min(FEATURE_COUNT - 1)] += power;
            }
        }
        let features = features.map(|v| (v.sqrt() * 100.0).ln_1p() as f32);
        let flux = self.previous.map_or(0.0, |previous| {
            features
                .iter()
                .zip(previous)
                .map(|(a, b)| (a - b).max(0.0))
                .sum::<f32>()
                / FEATURE_COUNT as f32
        });
        self.previous = Some(features);
        self.profile.features.push(features);
        self.profile.positive_flux.push(flux);
        self.profile.band_powers.push(bands);
        self.samples.clear();
        Ok(())
    }
    pub(super) fn finish(mut self, cancel: &AtomicBool) -> Result<Profile, String> {
        check_cancel(cancel)?;
        if !self.samples.len().is_multiple_of(self.channels) {
            return Err("Audio has an incomplete sample frame.".into());
        }
        if !self.samples.is_empty() {
            self.flush(cancel)?;
        }
        self.profile.duration =
            self.total_samples as f64 / self.channels as f64 / f64::from(self.rate);
        Ok(Profile::from_data(Arc::new(self.profile)))
    }
}
