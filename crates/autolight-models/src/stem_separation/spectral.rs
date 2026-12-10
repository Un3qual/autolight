//! Outer transforms match the pinned research checkpoints; learned work stays in the model.
use super::catalog::Model;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;
pub(super) struct Transform {
    pub model: Model,
    pub fft: usize,
    pub hop: usize,
    pub bins: usize,
    pub frames: usize,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>,
    weights: Vec<f32>,
    fft_samples: Vec<f32>,
    fft_bins: Vec<Complex32>,
    fft_scratch: Vec<Complex32>,
}
fn reflect(mut at: isize, length: usize) -> usize {
    if length < 2 {
        return 0;
    }
    let period = 2 * (length - 1) as isize;
    at = at.rem_euclid(period);
    if at >= length as isize {
        (period - at) as usize
    } else {
        at as usize
    }
}
impl Transform {
    pub fn new(model: Model) -> Self {
        let fft = if model == Model::BsRoformer {
            2048
        } else {
            4096
        };
        let hop = if model == Model::BsRoformer {
            441
        } else {
            1024
        };
        let frames = match model {
            Model::ScnetSmall | Model::ScnetLarge => 338,
            Model::HtDemucs => 336,
            Model::BsRoformer => 1101,
        };
        let bins = if model == Model::HtDemucs {
            fft / 2
        } else {
            fft / 2 + 1
        };
        let mut planner = RealFftPlanner::new();
        let window: Vec<f32> = (0..fft)
            .map(|i| {
                if matches!(model, Model::ScnetSmall | Model::ScnetLarge) {
                    1.0
                } else {
                    0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / fft as f32).cos()
                }
            })
            .collect();
        let mut weights = vec![0.0; model.chunk()];
        let mut add_weights = |frame: isize| {
            for (i, &value) in window.iter().enumerate() {
                let position = frame * hop as isize + i as isize - fft as isize / 2
                    + if model == Model::HtDemucs { 512 } else { 0 };
                if position >= 0 && (position as usize) < weights.len() {
                    weights[position as usize] += value * value;
                }
            }
        };
        for frame in 0..frames {
            add_weights(frame as isize);
        }
        if model == Model::HtDemucs {
            // Padded zero spectra contribute window energy, even without samples.
            for frame in [-2, -1, frames as isize, frames as isize + 1] {
                add_weights(frame);
            }
        }
        let forward = planner.plan_fft_forward(fft);
        let inverse = planner.plan_fft_inverse(fft);
        let fft_bins = forward.make_output_vec();
        let fft_scratch = vec![
            Complex32::new(0.0, 0.0);
            forward.get_scratch_len().max(inverse.get_scratch_len())
        ];
        Self {
            model,
            fft,
            hop,
            bins,
            frames,
            forward,
            inverse,
            window,
            weights,
            fft_samples: vec![0.0; fft],
            fft_bins,
            fft_scratch,
        }
    }
    pub fn spectrum_len(&self) -> usize {
        4 * self.bins * self.frames
    }
    fn index(&self, channel: usize, complex: usize, bin: usize, frame: usize) -> usize {
        if self.model == Model::BsRoformer {
            ((bin * 2 + channel) * self.frames + frame) * 2 + complex
        } else {
            ((channel * 2 + complex) * self.bins + bin) * self.frames + frame
        }
    }
    pub fn encode_into(
        &mut self,
        waveform: &[f32],
        data: &mut [f32],
    ) -> Result<(f32, f32), String> {
        let chunk = self.model.chunk();
        if waveform.len() != chunk * 2 {
            return Err("Invalid model waveform shape".into());
        }
        if data.len() != self.spectrum_len() {
            return Err("Invalid model spectrum buffer shape".into());
        }
        let scnet = matches!(self.model, Model::ScnetSmall | Model::ScnetLarge);
        let padded = if scnet {
            (self.frames - 1) * self.hop
        } else {
            chunk
        };
        let scale = if self.model == Model::BsRoformer {
            1.0
        } else {
            1.0 / (self.fft as f32).sqrt()
        };
        for channel in 0..2 {
            for frame in 0..self.frames {
                // HTDemucs adds 1536 reflected samples, then drops two STFT frames.
                let position = frame as isize * self.hop as isize - self.fft as isize / 2
                    + if self.model == Model::HtDemucs {
                        512
                    } else {
                        0
                    };
                if position >= 0 && position as usize + self.fft <= chunk {
                    let start = channel * chunk + position as usize;
                    for ((value, sample), window) in self
                        .fft_samples
                        .iter_mut()
                        .zip(&waveform[start..start + self.fft])
                        .zip(&self.window)
                    {
                        *value = sample * window;
                    }
                } else {
                    for (i, value) in self.fft_samples.iter_mut().enumerate() {
                        let at = reflect(
                            position + i as isize,
                            if self.model == Model::HtDemucs {
                                chunk
                            } else {
                                padded
                            },
                        );
                        *value = if at < chunk {
                            waveform[channel * chunk + at] * self.window[i]
                        } else {
                            0.0
                        };
                    }
                }
                self.forward
                    .process_with_scratch(
                        &mut self.fft_samples,
                        &mut self.fft_bins,
                        &mut self.fft_scratch,
                    )
                    .map_err(|e| e.to_string())?;
                for (frequency, bin) in self.fft_bins.iter().enumerate().take(self.bins) {
                    data[self.index(channel, 0, frequency, frame)] = bin.re * scale;
                    data[self.index(channel, 1, frequency, frame)] = bin.im * scale;
                }
            }
        }
        let (mean, std) = if scnet { stats(data) } else { (0.0, 1.0) };
        if scnet {
            for v in data {
                *v = (*v - mean) / (std + 1e-5);
            }
        }
        Ok((mean, std))
    }
    pub fn decode_into(
        &mut self,
        spectra: &[f32],
        mean: f32,
        std: f32,
        time: &[f32],
        result: &mut Vec<Vec<f32>>,
    ) -> Result<(), String> {
        let count = self.model.stems().len();
        if spectra.len() != count * self.spectrum_len()
            || (self.model == Model::HtDemucs && time.len() != count * 2 * self.model.chunk())
        {
            return Err("Invalid predicted spectrum shape".into());
        }
        let length = self.model.chunk();
        result.resize_with(count, || vec![0.0; length * 2]);
        for values in result.iter_mut() {
            values.resize(length * 2, 0.0);
            values.fill(0.0);
        }
        let scale = if self.model == Model::BsRoformer {
            1.0 / self.fft as f32
        } else {
            1.0 / (self.fft as f32).sqrt()
        };
        for (stem, values) in result.iter_mut().enumerate() {
            for channel in 0..2 {
                for frame in 0..self.frames {
                    self.fft_bins.fill(Complex32::new(0.0, 0.0));
                    for frequency in 0..self.bins {
                        let offset = stem * self.spectrum_len();
                        self.fft_bins[frequency] = Complex32::new(
                            spectra[offset + self.index(channel, 0, frequency, frame)] * std + mean,
                            spectra[offset + self.index(channel, 1, frequency, frame)] * std + mean,
                        );
                    }
                    // The imaginary part of DC/Nyquist cannot contribute to a real inverse.
                    self.fft_bins[0].im = 0.0;
                    self.fft_bins[self.fft / 2].im = 0.0;
                    self.inverse
                        .process_with_scratch(
                            &mut self.fft_bins,
                            &mut self.fft_samples,
                            &mut self.fft_scratch,
                        )
                        .map_err(|e| e.to_string())?;
                    for (i, &sample) in self.fft_samples.iter().enumerate() {
                        let position = frame as isize * self.hop as isize + i as isize
                            - self.fft as isize / 2
                            + if self.model == Model::HtDemucs {
                                512
                            } else {
                                0
                            };
                        if position >= 0 && (position as usize) < length {
                            let at = position as usize;
                            values[at * 2 + channel] += sample * scale * self.window[i];
                        }
                    }
                }
                for (frame, weight) in self.weights.iter().enumerate() {
                    if *weight < 1e-8 {
                        return Err("Incomplete inverse transform coverage".into());
                    }
                    values[frame * 2 + channel] /= *weight;
                    if self.model == Model::HtDemucs {
                        values[frame * 2 + channel] += time[(stem * 2 + channel) * length + frame];
                    }
                }
            }
        }
        Ok(())
    }
}
pub(super) fn stats(values: &[f32]) -> (f32, f32) {
    let mean = values.iter().map(|v| f64::from(*v)).sum::<f64>() / values.len().max(1) as f64;
    let variance = values
        .iter()
        .map(|v| (f64::from(*v) - mean).powi(2))
        .sum::<f64>()
        / values.len().saturating_sub(1).max(1) as f64;
    (mean as f32, variance.sqrt() as f32)
}

#[cfg(test)]
#[path = "../tests/stem_separation/spectral.rs"]
mod tests;
