//! Shared centered Hann-windowed f32 transforms. Consumers own validation, spectral math and tails.
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;

pub(crate) struct CenteredFft {
    pub(crate) n: usize,
    pub(crate) hop: usize,
    pub(crate) channels: usize,
    pub(crate) frames: usize,
    pub(crate) next: usize,
    pub(crate) channel: usize,
    pub(crate) rings: Vec<Vec<f32>>,
    pub(crate) buffer: Vec<f32>,
    pub(crate) scratch: Vec<Complex32>,
    write: usize,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f32>>,
    spectrum: Vec<Complex32>,
}
impl CenteredFft {
    pub(crate) fn new(n: usize, hop: usize, channels: u16) -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(n);
        Self {
            n,
            hop,
            channels: usize::from(channels),
            frames: 0,
            next: n / 2,
            channel: 0,
            rings: vec![vec![0.0; n]; usize::from(channels)],
            buffer: vec![0.0; n],
            scratch: fft.make_scratch_vec(),
            write: n / 2,
            window: (0..n)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())
                .collect(),
            spectrum: fft.make_output_vec(),
            fft,
        }
    }
    /// Feed a finite, already clipped sample. A true result completes the next centered window.
    pub(crate) fn feed(&mut self, sample: f32) -> bool {
        self.rings[self.channel][self.write] = sample;
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            self.write = (self.write + 1) % self.n;
            self.frames += 1;
            return self.frames == self.next;
        }
        false
    }
    /// The returned channel spectrum is overwritten by the next transform.
    pub(crate) fn transform(&mut self, channel: usize) -> Result<&[Complex32], realfft::FftError> {
        let ring = &self.rings[channel];
        for (i, value) in self.buffer.iter_mut().enumerate() {
            *value = ring[(self.write + i) % self.n] * self.window[i];
        }
        self.fft
            .process_with_scratch(&mut self.buffer, &mut self.spectrum, &mut self.scratch)?;
        Ok(&self.spectrum)
    }
}
