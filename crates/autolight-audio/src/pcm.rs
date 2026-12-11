//! Checked float32 sample access to private WAV caches. Hound owns header parsing.
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
};

/// Buffered or injected input positioned in one validated float32 WAV payload.
/// The caller retains its source/cache owner and performs file-version checks.
pub struct PcmReader<R = BufReader<File>> {
    input: R,
    spec: hound::WavSpec,
    samples: u32,
    remaining: u32,
    offset: u64,
}
impl<R: Read + Seek> PcmReader<R> {
    /// Parses the WAV header and accepts only the application's float32 cache format.
    pub fn new(input: R) -> Result<Self, String> {
        let mut reader =
            hound::WavReader::new(input).map_err(|e| format!("Cannot read audio: {e}"))?;
        let spec = reader.spec();
        if spec.sample_format != hound::SampleFormat::Float || spec.bits_per_sample != 32 {
            return Err("Expected a float32 PCM snapshot".into());
        }
        crate::validate_channels(usize::from(spec.channels))?;
        crate::validate_sample_rate(spec.sample_rate)?;
        let samples = reader.len();
        // Hound's storage width is private. A single typed read also rejects
        // padded float containers, which valid-bits/header checks alone accept.
        reader
            .samples::<f32>()
            .next()
            .transpose()
            .map_err(|e| e.to_string())?;
        reader.seek(0).map_err(|e| e.to_string())?;
        let mut input = reader.into_inner();
        let offset = input.stream_position().map_err(|e| e.to_string())?;
        Ok(Self {
            input,
            spec,
            samples,
            remaining: samples,
            offset,
        })
    }
    /// Seeks to a whole audio frame, including the position immediately after the last frame.
    pub fn seek(&mut self, frame: u32) -> io::Result<()> {
        if frame > self.duration() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "PCM seek is beyond audio",
            ));
        }
        let sample = u64::from(frame) * u64::from(self.spec.channels);
        self.input.seek(SeekFrom::Start(self.offset + sample * 4))?;
        self.remaining = self.samples - sample as u32;
        Ok(())
    }
}
impl<R> PcmReader<R> {
    pub fn spec(&self) -> hound::WavSpec {
        self.spec
    }
    /// Complete audio frames declared by the WAV header.
    pub fn duration(&self) -> u32 {
        self.samples / u32::from(self.spec.channels)
    }
    /// Total interleaved samples, independent of the current read position.
    pub fn sample_count(&self) -> u64 {
        u64::from(self.samples)
    }
    /// Match a checked float32 reader against the expected frame domain.
    pub fn matches_domain(&self, rate: u32, channels: u16, frames: u64) -> bool {
        self.spec.sample_rate == rate
            && self.spec.channels == channels
            && frames.checked_mul(u64::from(channels)) == Some(self.sample_count())
    }
    pub fn get_ref(&self) -> &R {
        &self.input
    }
    pub fn into_inner(self) -> R {
        self.input
    }
}
impl<R: Read> Iterator for PcmReader<R> {
    type Item = Result<f32, String>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        let mut bytes = [0; 4];
        if let Err(error) = self.input.read_exact(&mut bytes) {
            self.remaining = 0;
            return Some(Err(format!("Invalid WAV samples: {error}")));
        }
        let value = f32::from_le_bytes(bytes);
        if !value.is_finite() {
            self.remaining = 0;
            return Some(Err("WAV contains nonfinite samples".into()));
        }
        self.remaining -= 1;
        Some(Ok(value))
    }
}
/// Consumes exactly `count` finite samples or reports invalid/truncated input.
pub fn read_samples<R: Read>(
    reader: &mut PcmReader<R>,
    count: u64,
    mut consume: impl FnMut(f32),
) -> Result<(), String> {
    for _ in 0..count {
        consume(reader.next().ok_or("WAV sample data is truncated")??);
    }
    Ok(())
}
#[cfg(test)]
#[path = "tests/pcm.rs"]
mod tests;
