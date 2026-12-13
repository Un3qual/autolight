//! Float32 PCM output with optional waveform construction.
use super::{DecodedAudio, FileVersion, WaveformSource};
use crate::waveform::WaveformBuilder;
use std::{fs::File, io::BufWriter, path::Path, sync::Arc};
/// Owns float32 PCM output and optionally builds its waveform in the same pass.
pub struct PcmWriter {
    cache: tempfile::NamedTempFile,
    writer: hound::WavWriter<BufWriter<File>>,
    waveform: Option<WaveformBuilder>,
    frames: u64,
    channels: u16,
}
impl PcmWriter {
    pub fn new(rate: u32, channels: u16) -> Result<Self, String> {
        Self::create(rate, channels, Some(WaveformBuilder::new(rate, channels)?))
    }
    pub fn raw(rate: u32, channels: u16) -> Result<Self, String> {
        // Raw output skips the waveform builder that validates the format.
        crate::validate_sample_rate(rate)?;
        crate::validate_channels(usize::from(channels))?;
        Self::create(rate, channels, None)
    }
    fn create(rate: u32, channels: u16, waveform: Option<WaveformBuilder>) -> Result<Self, String> {
        let cache = tempfile::Builder::new()
            .prefix("autolight-pcm-")
            .suffix(".wav")
            .tempfile()
            .map_err(|e| e.to_string())?;
        Self::in_cache(rate, channels, waveform, cache)
    }
    /// Writes a processed waveform into an already owned cache.
    pub fn with_cache(
        rate: u32,
        channels: u16,
        cache: tempfile::NamedTempFile,
    ) -> Result<Self, String> {
        Self::in_cache(
            rate,
            channels,
            Some(WaveformBuilder::new(rate, channels)?),
            cache,
        )
    }
    fn in_cache(
        rate: u32,
        channels: u16,
        waveform: Option<WaveformBuilder>,
        cache: tempfile::NamedTempFile,
    ) -> Result<Self, String> {
        let writer = hound::WavWriter::new(
            BufWriter::new(cache.reopen().map_err(|e| e.to_string())?),
            hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            cache,
            writer,
            waveform,
            frames: 0,
            channels,
        })
    }
    pub(crate) fn spec(&self) -> hound::WavSpec {
        self.writer.spec()
    }
    pub(crate) fn frames(&self) -> u64 {
        self.frames
    }
    pub fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        if !samples.len().is_multiple_of(usize::from(self.channels))
            || samples.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid PCM output".into());
        }
        let frames = self.frames + (samples.len() / usize::from(self.channels)) as u64;
        // RIFF has a 32-bit payload length. Check before writing, including unknown-length imports.
        if frames != 0 && !super::float32_wav_size_supported(frames, usize::from(self.channels)) {
            return Err("Decoded audio exceeds the 4 GB PCM limit".into());
        }
        for &sample in samples {
            self.writer
                .write_sample(sample)
                .map_err(|e| e.to_string())?;
            if let Some(waveform) = &mut self.waveform {
                waveform.add(sample);
            }
        }
        self.frames = frames;
        Ok(())
    }
    pub fn finish(
        mut self,
        source: &WaveformSource,
        expected: u64,
    ) -> Result<Arc<WaveformSource>, String> {
        let waveform = self.waveform.take().ok_or("Missing waveform output")?;
        let decoded = self.finish_pcm(expected)?;
        Ok(Arc::new(waveform.finish_cached(
            source.path.clone(),
            source.version.clone(),
            decoded,
        )?))
    }
    /// An imported source takes its identity from the finalized private PCM, not the original file.
    pub(crate) fn finish_import(mut self, path: &Path) -> Result<WaveformSource, String> {
        let waveform = self.waveform.take().ok_or("Missing waveform output")?;
        let frames = self.frames;
        let decoded = self.finish_pcm(frames)?;
        decoded.validate(decoded.file.as_file())?;
        waveform.finish_cached(path.to_path_buf(), decoded.version.clone(), decoded)
    }
    pub fn finish_pcm(self, expected: u64) -> Result<DecodedAudio, String> {
        if self.frames != expected || expected == 0 {
            return Err("Incomplete PCM output".into());
        }
        self.writer.finalize().map_err(|e| e.to_string())?;
        let version = FileVersion::from_metadata(
            &self.cache.as_file().metadata().map_err(|e| e.to_string())?,
        );
        Ok(DecodedAudio {
            file: self.cache,
            version,
        })
    }
}
