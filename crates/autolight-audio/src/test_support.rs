//! Offline fixtures for library and application tests.
pub use crate::source::test_support::{restamp_pcm, source_stub};
use crate::{audio_import::load_audio, job_progress::JobProgress, source::WaveformSource};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
pub const FORMATS: &[&str] = &[
    "tone.mp3",
    "tone-aac.m4a",
    "tone-alac.m4a",
    "tone.flac",
    "tone.aiff",
    "tone.ogg",
];
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/tests/fixtures/audio")
        .join(name)
}
pub fn pcm_fixture(
    channels: u16,
    frames: usize,
) -> (tempfile::TempDir, crate::source::WaveformSource) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..frames {
        let value = (std::f64::consts::TAU * 440.0 * i as f64 / 48000.0).sin() as f32 * 0.25;
        for channel in 0..channels {
            writer
                .write_sample(if channel % 2 == 0 { value } else { -value })
                .unwrap();
        }
    }
    writer.finalize().unwrap();
    let source =
        crate::audio_import::load_audio(&path, &crate::job_progress::JobProgress::default())
            .unwrap();
    (directory, source)
}

pub struct AudioFixture {
    pub file: tempfile::NamedTempFile,
    pub source: Arc<WaveformSource>,
}
impl AudioFixture {
    pub fn new(
        rate: u32,
        channels: u16,
        frames: usize,
        sample: impl Fn(usize, usize) -> f32,
    ) -> Self {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut writer = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for frame in 0..frames {
            for channel in 0..usize::from(channels) {
                writer.write_sample(sample(frame, channel)).unwrap();
            }
        }
        writer.finalize().unwrap();
        let source = Arc::new(load_audio(file.path(), &JobProgress::default()).unwrap());
        Self { file, source }
    }
}

pub struct DetailFixture(pub tempfile::NamedTempFile);
impl DetailFixture {
    pub fn new(frames: usize) -> Self {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut writer = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for frame in 0..frames {
            let value: i16 = if frame % 64 == 3 {
                16384
            } else if frame % 64 == 27 {
                -8192
            } else {
                0
            };
            writer.write_sample(value).unwrap();
            writer.write_sample(-value).unwrap();
        }
        writer.finalize().unwrap();
        Self(file)
    }
    pub fn source(&self) -> Arc<WaveformSource> {
        Arc::new(
            crate::audio_import::load_audio(
                self.0.path(),
                &crate::job_progress::JobProgress::default(),
            )
            .unwrap(),
        )
    }
}
