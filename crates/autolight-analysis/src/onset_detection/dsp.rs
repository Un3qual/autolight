//! SuperFlux-style logarithmic spectral flux with frequency-neighbour suppression.
//! Independent implementation of Böck & Widmer (DAFx 2013), not Python reference code.
use crate::centered_fft::CenteredFft;

pub use crate::signal_curve::SignalCurve as Strength;

struct Band {
    weights: Vec<(usize, f32)>,
}
pub struct Stream {
    rate: u32,
    stft: CenteredFft,
    magnitudes: Vec<f32>,
    bands: Vec<Band>,
    previous: [Vec<f32>; 2],
    current: Vec<f32>,
    strengths: Vec<f32>,
}
impl Stream {
    pub fn new(rate: u32, channels: u16) -> Result<Self, String> {
        autolight_audio::validate_channels(usize::from(channels))?;
        autolight_audio::validate_sample_rate(rate)?;
        let n = 2_usize.pow((f64::from(rate) * 2048.0 / 44100.0).log2().round() as u32);
        let hop = (f64::from(rate) * 0.005).round() as usize;
        let max_frequency = (f64::from(rate) / 2.0).min(17000.0);
        let mut centers: Vec<usize> = (0..)
            .map(|i| 30.0 * 2.0_f64.powf(i as f64 / 24.0))
            .take_while(|f| *f <= max_frequency)
            .map(|f| (f * n as f64 / f64::from(rate)).round() as usize)
            .collect();
        centers.dedup();
        let bands: Vec<_> = centers
            .windows(3)
            .map(|c| {
                let weights = (c[0]..=c[2])
                    .map(|bin| {
                        let weight = if bin <= c[1] {
                            (bin - c[0]) as f32 / (c[1] - c[0]) as f32
                        } else {
                            (c[2] - bin) as f32 / (c[2] - c[1]) as f32
                        };
                        (bin, weight)
                    })
                    .collect();
                Band { weights }
            })
            .collect();
        Ok(Self {
            rate,
            stft: CenteredFft::new(n, hop, channels),
            magnitudes: vec![0.0; n / 2 + 1],
            previous: [vec![0.0; bands.len()], vec![0.0; bands.len()]],
            current: vec![0.0; bands.len()],
            bands,
            strengths: Vec::new(),
        })
    }
    /// Accepts interleaved PCM, including chunks split within a frame.
    /// Rejects a nonfinite slice before processing any of it; finite samples clip to [-1, 1].
    pub fn push(&mut self, samples: &[f32]) -> Result<(), String> {
        if samples.iter().any(|sample| !sample.is_finite()) {
            return Err("Onset analysis requires finite audio samples.".into());
        }
        for &sample in samples {
            if self.stft.feed(sample.clamp(-1.0, 1.0)) {
                self.process()?;
                self.stft.next += self.stft.hop;
            }
        }
        Ok(())
    }
    fn process(&mut self) -> Result<(), String> {
        self.magnitudes.fill(0.0);
        let scale = 2048.0 / self.stft.n as f32;
        let channels = self.stft.channels;
        for channel in 0..channels {
            let spectrum = self
                .stft
                .transform(channel)
                .map_err(|error| format!("Onset FFT failed: {error}"))?;
            for (sum, bin) in self.magnitudes.iter_mut().zip(spectrum) {
                *sum += bin.norm() * scale / channels as f32;
            }
        }
        for (value, band) in self.current.iter_mut().zip(&self.bands) {
            *value = band
                .weights
                .iter()
                .map(|(i, w)| self.magnitudes[*i] * w)
                .sum::<f32>()
                .ln_1p();
        }
        // Keep the two-hop spectrum intact until flux is computed.
        let two_hop_slot = self.strengths.len() % 2;
        let reference = &self.previous[two_hop_slot];
        let flux = self
            .current
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let maximum = reference[i.saturating_sub(1)..(i + 2).min(reference.len())]
                    .iter()
                    .copied()
                    .fold(0.0_f32, f32::max);
                (value - maximum).max(0.0)
            })
            .sum::<f32>();
        self.strengths.push(flux);
        std::mem::swap(&mut self.previous[two_hop_slot], &mut self.current);
        Ok(())
    }
    pub fn finish(mut self) -> Result<Strength, String> {
        if self.stft.channel != 0 {
            return Err("Onset audio ends with an incomplete interleaved frame.".into());
        }
        let frames = self.stft.frames;
        // Centered windows need a trailing half-window; omit centers outside the real source.
        let padding = vec![0.0; self.stft.n / 2 * self.stft.channels];
        self.push(&padding)?;
        self.strengths.truncate(frames.div_ceil(self.stft.hop));
        let max = self.strengths.iter().copied().fold(0.0_f32, f32::max);
        if max > 1e-8 {
            for s in &mut self.strengths {
                *s /= max;
            }
        } else {
            self.strengths.fill(0.0);
        }
        Strength::new(
            self.strengths,
            self.stft.hop as f64 / f64::from(self.rate),
            frames as f64 / f64::from(self.rate),
        )
    }
}
#[cfg(test)]
#[path = "../tests/onset_detection/dsp.rs"]
mod tests;
