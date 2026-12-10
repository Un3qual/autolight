//! Continuous independent-channel analysis; colors use energy, never a stereo downmix.
use biquad::{Biquad, Coefficients, DirectForm2Transposed, Q_BUTTERWORTH_F64, Type};

#[derive(Clone, Copy, Debug, Default)]
pub struct BandBin {
    pub energy: [f32; 3],
    pub peaks: [f32; 3],
    pub rms: f32,
    pub frames: u64,
}
impl BandBin {
    pub fn merge(self, other: Self) -> Self {
        if self.frames == 0 {
            return other;
        }
        if other.frames == 0 {
            return self;
        }
        let frames = self.frames + other.frames;
        let average =
            |a: f64, b: f64| (a * self.frames as f64 + b * other.frames as f64) / frames as f64;
        Self {
            energy: std::array::from_fn(|i| {
                average(f64::from(self.energy[i]), f64::from(other.energy[i])) as f32
            }),
            peaks: std::array::from_fn(|i| self.peaks[i].max(other.peaks[i])),
            rms: average(f64::from(self.rms).powi(2), f64::from(other.rms).powi(2)).sqrt() as f32,
            frames,
        }
    }
}
#[derive(Debug)]
pub struct FeatureLevel {
    pub frames_per_bin: u64,
    pub bins: Vec<BandBin>,
}
#[derive(Clone)]
struct Channel {
    low: DirectForm2Transposed<f64>,
    mid_high: DirectForm2Transposed<f64>,
    mid_low: DirectForm2Transposed<f64>,
    high: DirectForm2Transposed<f64>,
}
/// Builds independent-channel waveform features from finite interleaved PCM.
pub struct FeatureBuilder {
    channels: [Channel; 2],
    channel_count: usize,
    samples: u64,
    energy: [f64; 3],
    peaks: [f64; 3],
    total: f64,
    bins: Vec<BandBin>,
}
impl FeatureBuilder {
    /// Requires an 8–384 kHz sample rate and mono or stereo audio.
    pub fn new(rate: u32, channels: u16) -> Result<Self, String> {
        crate::validate_channels(usize::from(channels))?;
        crate::validate_sample_rate(rate)?;
        let filter = |cutoff, kind| {
            Coefficients::from_normalized_params(
                kind,
                2.0 * cutoff / f64::from(rate),
                Q_BUTTERWORTH_F64,
            )
            .map(DirectForm2Transposed::new)
            .map_err(|error| format!("Invalid waveform crossover: {error:?}"))
        };
        let channel = Channel {
            low: filter(200.0, Type::LowPass)?,
            mid_high: filter(200.0, Type::HighPass)?,
            mid_low: filter(2000.0, Type::LowPass)?,
            high: filter(2000.0, Type::HighPass)?,
        };
        Ok(Self {
            channels: [channel.clone(), channel],
            channel_count: usize::from(channels),
            samples: 0,
            energy: [0.0; 3],
            peaks: [0.0; 3],
            total: 0.0,
            bins: vec![],
        })
    }
    /// Appends one finite sample in channel order. Finish after complete frames.
    pub fn add(&mut self, sample: f32) {
        let index = self.samples as usize % self.channel_count;
        let channel = &mut self.channels[index];
        let input = f64::from(sample);
        let middle = channel.mid_high.run(input);
        let bands = [
            channel.low.run(input),
            channel.mid_low.run(middle),
            channel.high.run(input),
        ];
        for (i, value) in bands.into_iter().enumerate() {
            self.energy[i] += value * value;
            self.peaks[i] = self.peaks[i].max(value.abs());
        }
        self.total += input * input;
        self.samples += 1;
        if self.samples == 256 * self.channel_count as u64 {
            self.flush();
        }
    }
    fn flush(&mut self) {
        if self.samples == 0 {
            return;
        }
        let finite = |v: f64| v.min(f64::from(f32::MAX)) as f32;
        self.bins.push(BandBin {
            energy: self.energy.map(|v| finite(v / self.samples as f64)),
            peaks: self.peaks.map(finite),
            rms: finite((self.total / self.samples as f64).sqrt()),
            frames: self.samples / self.channel_count as u64,
        });
        self.samples = 0;
        self.energy = [0.0; 3];
        self.peaks = [0.0; 3];
        self.total = 0.0;
    }
    pub fn finish(mut self) -> Vec<FeatureLevel> {
        self.flush();
        let mut levels = vec![FeatureLevel {
            frames_per_bin: 256,
            bins: self.bins,
        }];
        while let Some(previous) = levels.last() {
            if previous.bins.len() <= 1 {
                break;
            }
            let next = FeatureLevel {
                frames_per_bin: previous.frames_per_bin * 2,
                bins: previous
                    .bins
                    .chunks(2)
                    .map(|pair| {
                        if pair.len() == 2 {
                            pair[0].merge(pair[1])
                        } else {
                            pair[0]
                        }
                    })
                    .collect(),
            };
            levels.push(next);
        }
        levels
    }
}

#[cfg(test)]
#[path = "tests/frequency.rs"]
mod tests;
