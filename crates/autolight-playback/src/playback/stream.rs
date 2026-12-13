//! Checked source streaming and frame-accurate seeking.

use autolight_audio::{pcm::PcmReader, source::WaveformSource};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    sync::Arc,
};
pub(super) struct WavStream<R: Read + Seek = BufReader<File>> {
    pub(super) reader: PcmReader<R>,
    pub(super) spec: hound::WavSpec,
    pub(super) start_frame: u32,
    pub(super) error: Option<String>,
    pub(super) _decoded: Arc<autolight_audio::source::DecodedAudio>,
}
impl WavStream {
    pub(super) fn open(source: &WaveformSource, seconds: f64) -> Result<Self, String> {
        let reader = BufReader::new(source.open_audio()?);
        Self::from_reader(source, reader, seconds)
    }
}
impl<R: Read + Seek> WavStream<R> {
    pub(super) fn from_reader(
        source: &WaveformSource,
        reader: R,
        seconds: f64,
    ) -> Result<Self, String> {
        let mut reader = PcmReader::new(reader)?;
        let spec = reader.spec();
        if !reader.matches_domain(source.sample_rate, source.channels, source.frames) {
            return Err("The audio changed since import. Import it again.".into());
        }
        // Recover exact frame times that round just below an integer on
        // multiplication. Arbitrary scrub positions still round down.
        let seconds = seconds.clamp(0.0, source.duration_seconds());
        let rate = f64::from(spec.sample_rate);
        let position = seconds * rate;
        let nearest = position.round();
        let frame = if nearest / rate == seconds {
            nearest
        } else {
            position.floor()
        } as u32;
        reader
            .seek(frame)
            .map_err(|e| format!("Cannot seek audio: {e}"))?;
        Ok(Self {
            reader,
            spec,
            start_frame: frame,
            error: None,
            _decoded: source.pcm().clone(),
        })
    }
}
impl<R: Read + Seek> Iterator for WavStream<R> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        match self.reader.next()? {
            Ok(value) => Some(value),
            Err(_) => {
                self.error = Some(
                    "Audio sample data is invalid or truncated. Import the audio again.".into(),
                );
                None
            }
        }
    }
}
