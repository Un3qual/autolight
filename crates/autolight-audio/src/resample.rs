//! Delay-compensated fixed-input FFT resampling for offline PCM processing.
use rubato::{Fft, FixedSync, Resampler, audioadapter_buffers::direct::SequentialSliceOfVecs};
use std::ops::Range;

pub const BLOCK_FRAMES: usize = 1024;

pub struct FftBlocks {
    fft: Fft<f32>,
    output: Vec<Vec<f32>>,
    delay: usize,
    remaining: u64,
    flush_blocks: u64,
}

impl FftBlocks {
    pub fn new(
        input_rate: u32,
        output_rate: u32,
        channels: usize,
        frames: u64,
    ) -> Result<Self, String> {
        crate::validate_sample_rate(input_rate)?;
        crate::validate_sample_rate(output_rate)?;
        crate::validate_channels(channels)?;
        let fft = Fft::new(
            input_rate as usize,
            output_rate as usize,
            BLOCK_FRAMES,
            1,
            channels,
            FixedSync::Input,
        )
        .map_err(|error| error.to_string())?;
        let delay = fft.output_delay();
        let capacity = fft.output_frames_max();
        // The extra frame and block cover rounded output length and input block alignment.
        let tail = (delay as u64 + capacity as u64 + 1) * u64::from(input_rate);
        let flush_blocks = tail
            .div_ceil(u64::from(output_rate))
            .div_ceil(BLOCK_FRAMES as u64)
            + 1;
        Ok(Self {
            fft,
            output: vec![vec![0.0; capacity]; channels],
            delay,
            remaining: frames,
            flush_blocks,
        })
    }

    pub fn output_capacity(&self) -> usize {
        self.fft.output_frames_max()
    }

    pub fn flush_blocks(&self) -> u64 {
        self.flush_blocks
    }

    /// Convert one planar block, returning the valid range of each reusable output channel.
    pub fn process(&mut self, input: &[Vec<f32>]) -> Result<(&[Vec<f32>], Range<usize>), String> {
        let channels = self.fft.nbr_channels();
        let input = SequentialSliceOfVecs::new(input, channels, BLOCK_FRAMES)
            .map_err(|error| error.to_string())?;
        let length = self.fft.output_frames_next();
        let mut output = SequentialSliceOfVecs::new_mut(&mut self.output, channels, length)
            .map_err(|error| error.to_string())?;
        let (_, written) = self
            .fft
            .process_into_buffer(&input, &mut output, None)
            .map_err(|error| error.to_string())?;
        let start = self.delay.min(written);
        self.delay -= start;
        let length = ((written - start) as u64).min(self.remaining);
        self.remaining -= length;
        Ok((&self.output, start..start + length as usize))
    }
}
