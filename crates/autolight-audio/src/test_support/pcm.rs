//! Deliberately incomplete or malformed snapshots for tests beyond the import boundary.
use super::{DecodedAudio, FileVersion, WaveformSource};
use std::{path::PathBuf, sync::Arc};

/// Metadata-only source for tests that must not read audio or generate large waveforms.
pub fn source_stub(path: impl Into<PathBuf>) -> WaveformSource {
    WaveformSource {
        path: path.into(),
        sample_rate: 48000,
        channels: 1,
        frames: 4800000,
        levels: vec![],
        features: vec![],
        version: FileVersion::default(),
        decoded: Arc::new(DecodedAudio {
            file: tempfile::NamedTempFile::new().unwrap(),
            version: FileVersion::default(),
        }),
    }
}

/// Adversarial escape hatch: accept a cache mutation to reach deeper format/sample checks.
/// The imported identity stays unchanged. Requires exclusive ownership of the PCM cache.
pub fn restamp_pcm(source: &mut WaveformSource) {
    let pcm = Arc::get_mut(&mut source.decoded).expect("test cache must be exclusively owned");
    pcm.version = FileVersion::from_metadata(&pcm.file.as_file().metadata().unwrap());
}
