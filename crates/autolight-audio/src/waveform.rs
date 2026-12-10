//! Waveform peak pyramids and builders; source ownership lives in `source`.
use crate::source::{DecodedAudio, FileVersion, WaveformSource};
pub mod detail;

use crate::frequency::{FeatureBuilder, FeatureLevel};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub min: f32,
    pub max: f32,
}
impl Peak {
    pub const EMPTY: Self = Self {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
    };
    pub fn include(&mut self, sample: f32) {
        self.min = self.min.min(sample);
        self.max = self.max.max(sample);
    }
    pub fn merge(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }
}
#[derive(Debug)]
pub struct PeakLevel {
    pub frames_per_peak: u64,
    pub peaks: Vec<Peak>,
}
pub fn peak_levels(peaks: Vec<Peak>, frames_per_peak: u64, max_frames: u64) -> Vec<PeakLevel> {
    let mut levels = vec![PeakLevel {
        frames_per_peak,
        peaks,
    }];
    while let Some(previous) = levels.last() {
        if previous.peaks.len() <= 1 || previous.frames_per_peak >= max_frames {
            break;
        }
        let next = PeakLevel {
            frames_per_peak: previous.frames_per_peak * 2,
            peaks: previous
                .peaks
                .chunks(2)
                .map(|pair| {
                    pair.iter()
                        .copied()
                        .reduce(Peak::merge)
                        .unwrap_or(Peak::EMPTY)
                })
                .collect(),
        };
        levels.push(next);
    }
    levels
}

/// Builds waveform peaks and features from finite interleaved PCM.
pub struct WaveformBuilder {
    features: FeatureBuilder,
    peaks: Vec<Peak>,
    peak: Peak,
    samples: u64,
    samples_per_peak: u64,
    sample_rate: u32,
    channels: u16,
}
impl WaveformBuilder {
    /// Requires an 8–384 kHz sample rate and mono or stereo audio.
    pub fn new(rate: u32, channels: u16) -> Result<Self, String> {
        Ok(Self {
            features: FeatureBuilder::new(rate, channels)?,
            peaks: Vec::new(),
            peak: Peak::EMPTY,
            samples: 0,
            samples_per_peak: 64 * u64::from(channels),
            sample_rate: rate,
            channels,
        })
    }
    /// Appends one finite sample in channel order. Finish after complete frames.
    pub fn add(&mut self, sample: f32) {
        self.features.add(sample);
        self.peak.include(sample);
        self.samples += 1;
        if self.samples.is_multiple_of(self.samples_per_peak) {
            self.peaks.push(self.peak);
            self.peak = Peak::EMPTY;
        }
    }
    /// Returns the peak pyramid and features, including the final partial bin.
    pub fn finish(mut self) -> (Vec<PeakLevel>, Vec<FeatureLevel>) {
        if !self.samples.is_multiple_of(self.samples_per_peak) {
            self.peaks.push(self.peak);
        }
        (
            peak_levels(self.peaks, 64, u64::MAX / 2),
            self.features.finish(),
        )
    }
    /// Finishes waveform data and attaches a finalized PCM cache.
    /// Derives the format and frame count from construction and appended samples, rejecting
    /// empty or incomplete interleaved frames. Callers still validate the expected source
    /// domain/version, finalize the cache and capture its metadata.
    pub fn finish_cached(
        self,
        path: PathBuf,
        version: FileVersion,
        decoded: DecodedAudio,
    ) -> Result<WaveformSource, String> {
        if self.samples == 0 || !self.samples.is_multiple_of(u64::from(self.channels)) {
            return Err("WAV has no complete audio frames".into());
        }
        let sample_rate = self.sample_rate;
        let channels = self.channels;
        let frames = self.samples / u64::from(channels);
        let (levels, features) = self.finish();
        Ok(WaveformSource {
            path,
            sample_rate,
            channels,
            frames,
            levels,
            features,
            version,
            decoded: Arc::new(decoded),
        })
    }
}
