//! Bounded PCM collection for Sonara's native, fixed-parameter structure detector.
use autolight_audio::resample::{BLOCK_FRAMES as CHUNK, FftBlocks};
use ndarray::ArrayView1;
use sonara::analyze::{AnalysisConfig, analyze_signal};
use std::sync::atomic::{AtomicBool, Ordering};

const RATE: u32 = 22050;
const MAX_SECONDS: f64 = 600.0;
pub(super) const MINIMUM_SECONDS: f64 = 8.0;

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Section analysis cancelled.".into())
    } else {
        Ok(())
    }
}

pub(super) struct Stream {
    channels: usize,
    duration: f64,
    expected_samples: u64,
    read_samples: u64,
    channel: usize,
    sum: f64,
    output_length: usize,
    pending: Vec<f32>,
    mono: Vec<f32>,
    resampler: Option<FftBlocks>,
}

impl Stream {
    pub(super) fn new(rate: u32, channels: u16, duration: f64) -> Result<Self, String> {
        autolight_audio::validate_channels(usize::from(channels))?;
        autolight_audio::validate_sample_rate(rate)?;
        if !duration.is_finite() || !(0.0..=MAX_SECONDS).contains(&duration) {
            return Err("Sonara supports recordings up to 10 minutes.".into());
        }
        let frames = (duration * f64::from(rate)).round() as u64;
        let output_length =
            ((frames * u64::from(RATE) + u64::from(rate) / 2) / u64::from(rate)) as usize;
        let resampler = (rate != RATE)
            .then(|| FftBlocks::new(rate, RATE, 1, output_length as u64))
            .transpose()
            .map_err(|error| format!("Cannot initialize Sonara resampling: {error}"))?;
        Ok(Self {
            channels: usize::from(channels),
            duration,
            expected_samples: frames * u64::from(channels),
            read_samples: 0,
            channel: 0,
            sum: 0.0,
            output_length,
            pending: Vec::with_capacity(CHUNK),
            mono: Vec::with_capacity(output_length),
            resampler,
        })
    }

    /// Shares the source decoder's arbitrarily split, interleaved PCM chunks.
    pub(super) fn push(&mut self, samples: &[f32], cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        if samples.len() as u64 > self.expected_samples.saturating_sub(self.read_samples) {
            return Err("Sonara audio exceeds the imported duration.".into());
        }
        for (index, sample) in samples.iter().copied().enumerate() {
            if index % CHUNK == 0 {
                check_cancel(cancel)?;
            }
            if !sample.is_finite() {
                return Err("Sonara requires finite audio samples.".into());
            }
            self.sum += f64::from(sample);
            self.channel += 1;
            self.read_samples += 1;
            if self.channel == self.channels {
                // Match the app's bounded PCM contract for floating-point imports.
                self.pending
                    .push((self.sum / self.channels as f64).clamp(-1.0, 1.0) as f32);
                self.channel = 0;
                self.sum = 0.0;
                if self.pending.len() == CHUNK {
                    self.process_pending(cancel)?;
                }
            }
        }
        check_cancel(cancel)
    }

    fn process_pending(&mut self, cancel: &AtomicBool) -> Result<(), String> {
        check_cancel(cancel)?;
        if self.pending.is_empty() {
            return Ok(());
        }
        if let Some(resampler) = &mut self.resampler {
            self.pending.resize(CHUNK, 0.0);
            let (output, valid) = resampler
                .process(std::slice::from_ref(&self.pending))
                .map_err(|error| format!("Cannot resample Sonara audio: {error}"))?;
            self.mono.extend_from_slice(&output[0][valid]);
        } else {
            self.mono.extend_from_slice(&self.pending);
        }
        self.pending.clear();
        check_cancel(cancel)
    }

    fn finish_pcm(mut self, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
        check_cancel(cancel)?;
        if self.channel != 0 || self.read_samples != self.expected_samples {
            return Err("Sonara audio is incomplete or differs from the imported duration.".into());
        }
        self.process_pending(cancel)?;
        if let Some(resampler) = &self.resampler {
            for _ in 0..resampler.flush_blocks() {
                if self.mono.len() == self.output_length {
                    break;
                }
                check_cancel(cancel)?;
                self.pending.resize(CHUNK, 0.0);
                self.process_pending(cancel)?;
            }
        }
        if self.mono.len() != self.output_length {
            return Err("Sonara resampling did not cover the imported duration.".into());
        }
        check_cancel(cancel)?;
        Ok(self.mono)
    }

    /// Native Sonara has no cancellation callback; cancellation discards its result afterward.
    pub(super) fn finish(self, cancel: &AtomicBool) -> Result<Vec<f64>, String> {
        let duration = self.duration;
        let mono = self.finish_pcm(cancel)?;
        if duration < 2.0 * MINIMUM_SECONDS {
            return Ok(Vec::new());
        }
        let config = AnalysisConfig {
            features: Some(["structure".into()].into_iter().collect()),
            ..AnalysisConfig::default()
        };
        let analysis = analyze_signal(ArrayView1::from(&mono), RATE, &config);
        check_cancel(cancel)?;
        let analysis =
            analysis.map_err(|error| format!("Sonara section analysis failed: {error}"))?;
        let segments = analysis
            .segments
            .ok_or_else(|| "Sonara returned no structural analysis.".to_owned())?;
        let mut boundaries = Vec::new();
        for segment in segments.into_iter().skip(1) {
            let time = f64::from(segment.start_sec);
            if time.is_finite()
                && time >= MINIMUM_SECONDS
                && time <= duration - MINIMUM_SECONDS
                && boundaries
                    .last()
                    .is_none_or(|previous| time - previous >= MINIMUM_SECONDS)
            {
                boundaries.push(time);
            }
        }
        Ok(boundaries)
    }
}

#[cfg(test)]
#[path = "../tests/section_detection/sonara.rs"]
mod tests;
