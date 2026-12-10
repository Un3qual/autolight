//! Checked source streaming and frame-accurate seeking.
use super::AudioError;
use autolight_audio::{pcm::PcmReader, source::WaveformSource};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    sync::Arc,
};
pub(super) struct WavStream<R: Read + Seek = BufReader<File>> {
    pub(super) reader: PcmReader<R>,
    pub(super) spec: hound::WavSpec,
    pub(super) error: AudioError,
    pub(super) _decoded: Arc<autolight_audio::source::DecodedAudio>,
}
impl WavStream {
    pub(super) fn open(
        source: &WaveformSource,
        seconds: f64,
        error: AudioError,
    ) -> Result<(Self, f64), String> {
        let reader = BufReader::new(source.open_audio()?);
        Self::from_reader(source, reader, seconds, error)
    }
}
impl<R: Read + Seek> WavStream<R> {
    pub(super) fn from_reader(
        source: &WaveformSource,
        reader: R,
        seconds: f64,
        error: AudioError,
    ) -> Result<(Self, f64), String> {
        let mut reader = PcmReader::new(reader)?;
        let spec = reader.spec();
        if !source.matches_pcm_domain(spec, reader.sample_count()) {
            return Err("The audio changed since import. Import it again.".into());
        }
        // Seek in whole frames; f64 avoids f32 precision loss on long WAVs.
        let frame = (seconds.clamp(0.0, source.duration_seconds()) * f64::from(spec.sample_rate))
            .floor() as u32;
        reader
            .seek(frame)
            .map_err(|e| format!("Cannot seek audio: {e}"))?;
        Ok((
            Self {
                reader,
                spec,
                error,
                _decoded: source.pcm().clone(),
            },
            f64::from(frame) / f64::from(spec.sample_rate),
        ))
    }
}
impl<R: Read + Seek> Iterator for WavStream<R> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        match self.reader.next()? {
            Ok(value) => Some(value),
            Err(_) => {
                *self.error.lock().unwrap() = Some(
                    "Audio sample data is invalid or truncated. Import the audio again.".into(),
                );
                None
            }
        }
    }
}
