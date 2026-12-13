thread_local! { pub(crate) static CAPTURES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
use super::*;
use crate::{
    audio_import::load_audio,
    waveform::{Peak, WaveformBuilder},
};
use std::fs;

#[test]
fn raw_output_rejects_unsupported_pcm_formats() {
    assert!(PcmWriter::raw(48000, 3).is_err());
    assert!(PcmWriter::raw(7999, 1).is_err());
}

#[test]
fn owned_pcm_checks_the_expected_domain_and_file_version() {
    let mut writer = PcmWriter::raw(44100, 2).unwrap();
    writer.write(&[0.25, -0.5, 1.0, -1.0]).unwrap();
    let cache = writer.finish_pcm(2).unwrap();
    assert_eq!(
        cache
            .open_pcm(44100, 2, 2)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        [0.25, -0.5, 1.0, -1.0]
    );
    for (rate, channels, frames) in [
        (48000, 2, 2),
        (44100, 1, 2),
        (44100, 2, 1),
        (44100, 2, u64::MAX),
    ] {
        assert!(cache.open_pcm(rate, channels, frames).is_err());
    }
    let mut reader = cache.open_pcm(44100, 2, 2).unwrap();
    assert_eq!(reader.next().unwrap().unwrap(), 0.25);
    cache.validate(reader.get_ref().get_ref()).unwrap();
    let unrelated = tempfile::NamedTempFile::new().unwrap();
    assert!(cache.validate(unrelated.as_file()).is_err());
    // Validation checks both the path and the descriptor, even after opening.
    fs::write(cache.file.path(), b"changed").unwrap();
    assert!(cache.validate(reader.get_ref().get_ref()).is_err());
    assert!(cache.open_pcm(44100, 2, 2).is_err());
}

#[test]
fn retained_pcm_handle_keeps_cache_alive_without_the_waveform_or_original() {
    let (directory, source) = crate::test_support::pcm_fixture(2, 3);
    let path = source.audio_path().to_owned();
    let pcm = source.pcm().clone();
    let same_pcm = source.pcm().clone();
    assert!(Arc::ptr_eq(&pcm, &same_pcm));
    drop(source);
    drop(directory);
    assert_eq!(pcm.open_pcm(48000, 2, 3).unwrap().count(), 6);
    drop(pcm);
    assert!(path.exists());
    drop(same_pcm);
    assert!(!path.exists());
}

#[test]
fn derived_pcm_keeps_imported_identity_but_validates_its_own_cache() {
    let (_directory, source) = crate::test_support::pcm_fixture(1, 3);
    let mut writer = PcmWriter::new(48000, 1).unwrap();
    writer.write(&[0.25, -0.5, 0.75]).unwrap();
    let derived = writer.finish(&source, 3).unwrap();
    assert_eq!(derived.version, source.version);
    assert!(!Arc::ptr_eq(derived.pcm(), source.pcm()));
    let mut reader = derived.open_pcm().unwrap();
    assert_eq!(
        reader.by_ref().collect::<Result<Vec<_>, _>>().unwrap(),
        [0.25, -0.5, 0.75]
    );
    derived.pcm().validate(reader.get_ref().get_ref()).unwrap();
    assert!(source.pcm().validate(reader.get_ref().get_ref()).is_err());
    assert_eq!(
        derived.levels[0].peaks,
        [Peak {
            min: -0.5,
            max: 0.75
        }]
    );
}

#[test]
fn checked_pcm_reader_rejects_a_mismatched_frame_domain() {
    let (_directory, mut source) = crate::test_support::pcm_fixture(2, 3);
    assert_eq!(source.open_pcm().unwrap().duration(), 3);
    for (rate, channels, frames) in [(44100, 2, 3), (48000, 1, 3), (48000, 2, 2)] {
        source.sample_rate = rate;
        source.channels = channels;
        source.frames = frames;
        assert!(source.open_pcm().is_err());
    }
}

struct Fixture(tempfile::TempDir);
impl Fixture {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn path(&self) -> PathBuf {
        self.0.path().join("source.wav")
    }
    fn integer(&self, channels: u16, bits: u16, samples: &[i32]) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: 48000,
            bits_per_sample: bits,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(self.path(), spec).unwrap();
        for &value in samples {
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
    }
    fn float(&self, samples: &[f32]) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(self.path(), spec).unwrap();
        for &value in samples {
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
    }
}
#[cfg(unix)]
#[test]
fn source_snapshot_rejects_rewrite_after_validation_before_content_attachment() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), b"AAAA").unwrap();
    let descriptor = file.as_file();
    let metadata = descriptor.metadata().unwrap();
    let version = FileVersion::from_metadata(&metadata);
    let digest = content_digest(descriptor).unwrap();
    version.validate(descriptor, file.path()).unwrap();
    // Deterministically edit in the gap between validation and installing the digest.
    fs::write(file.path(), b"BBBB").unwrap();
    descriptor
        .set_times(std::fs::FileTimes::new().set_modified(metadata.modified().unwrap()))
        .unwrap();
    let version = version.with_content(digest);
    assert!(
        version.validate(descriptor, file.path()).is_err(),
        "unverified ctime accepted without checking content"
    );
}

#[test]
fn stereo_extrema_survive_opposing_phase_and_partial_bins() {
    let file = Fixture::new();
    let samples: Vec<i32> = (0..150).flat_map(|_| [16384, -16384]).collect();
    file.integer(2, 16, &samples);
    let source = load_audio(&file.path(), &crate::job_progress::JobProgress::default()).unwrap();
    assert_eq!(source.frames, 150);
    let feature = source.feature_at(0, 64);
    assert_eq!(feature.frames, 150);
    assert_eq!(feature.rms, 0.5);
    assert!(feature.energy.iter().sum::<f32>() > 0.01);
    assert_eq!(source.duration_seconds(), 0.003125);
    assert_eq!(
        source.levels[0].peaks,
        vec![
            Peak {
                min: -0.5,
                max: 0.5
            };
            3
        ]
    );
    assert_eq!(
        source.levels.last().unwrap().peaks,
        vec![Peak {
            min: -0.5,
            max: 0.5
        }]
    );
}

#[test]
fn waveform_builder_keeps_channel_extrema_and_a_one_frame_tail() {
    for (channels, full, tail, squares, samples) in [
        (
            1,
            Peak {
                min: 0.25,
                max: 0.25,
            },
            Peak {
                min: -1.0,
                max: -1.0,
            },
            5.0_f32,
            65.0,
        ),
        (
            2,
            Peak {
                min: -0.5,
                max: 0.25,
            },
            Peak {
                min: -1.0,
                max: 1.5,
            },
            23.25,
            130.0,
        ),
    ] {
        let mut waveform = WaveformBuilder::new(48000, channels).unwrap();
        for _ in 0..64 {
            for &sample in &[0.25, -0.5][..usize::from(channels)] {
                waveform.add(sample);
            }
        }
        for &sample in &[-1.0, 1.5][..usize::from(channels)] {
            waveform.add(sample);
        }
        let (levels, features) = waveform.finish();
        assert_eq!(levels[0].peaks, [full, tail]);
        assert_eq!(features[0].bins[0].frames, 65);
        assert!((features[0].bins[0].rms - (squares / samples).sqrt()).abs() < 1e-6);
    }
}

#[test]
fn integer_formats_normalize_by_their_bit_depth() {
    for (bits, values) in [
        (8, vec![-64, 64]),
        (16, vec![-16384, 16384]),
        (24, vec![-4194304, 4194304]),
        (32, vec![-1073741824, 1073741824]),
    ] {
        let file = Fixture::new();
        file.integer(1, bits, &values);
        assert_eq!(
            load_audio(&file.path(), &crate::job_progress::JobProgress::default())
                .unwrap()
                .levels[0]
                .peaks,
            vec![Peak {
                min: -0.5,
                max: 0.5
            }]
        );
    }
}

#[test]
fn float_audio_preserves_extrema_and_rejects_nonfinite_samples() {
    let file = Fixture::new();
    file.float(&[-0.25, 0.75]);
    assert_eq!(
        load_audio(&file.path(), &crate::job_progress::JobProgress::default())
            .unwrap()
            .levels[0]
            .peaks,
        vec![Peak {
            min: -0.25,
            max: 0.75
        }]
    );
    file.float(&[f32::NAN]);
    assert!(load_audio(&file.path(), &crate::job_progress::JobProgress::default()).is_err());
}

#[test]
fn visible_range_stays_bounded_and_includes_source_edges() {
    let file = Fixture::new();
    file.integer(1, 16, &vec![16000; 96000]);
    let source = load_audio(&file.path(), &crate::job_progress::JobProgress::default()).unwrap();
    let view = Viewport::new(2.0, 100.0);
    let (level, range) = source.visible_range(&view, 100.0, 1.0);
    assert!(!range.is_empty() && range.len() <= 204);
    assert_eq!(range.start, 0);
    assert_eq!(range.end, source.levels[level].peaks.len());
}

#[test]
fn truncated_file_is_rejected() {
    let file = Fixture::new();
    file.integer(1, 16, &[0, 123, 456]);
    let bytes = fs::read(file.path()).unwrap();
    fs::write(file.path(), &bytes[..bytes.len() - 2]).unwrap();
    assert!(load_audio(&file.path(), &crate::job_progress::JobProgress::default()).is_err());
}

fn finish_builder(channels: u16, samples: &[f32]) -> Result<WaveformSource, String> {
    let mut builder = WaveformBuilder::new(44100, channels)?;
    for &sample in samples {
        builder.add(sample);
    }
    let file = tempfile::NamedTempFile::new().unwrap();
    let version = FileVersion::from_metadata(&file.as_file().metadata().unwrap());
    builder.finish_cached(
        PathBuf::from("original.mp3"),
        FileVersion::default(),
        DecodedAudio { file, version },
    )
}

#[test]
fn cached_builder_owns_format_and_complete_frame_count() {
    let output = finish_builder(2, &[0.1, -0.1, 0.2, -0.2, 0.3, -0.3]).unwrap();
    assert_eq!(
        (output.sample_rate, output.channels, output.frames),
        (44100, 2, 3)
    );
    assert_eq!(output.path, PathBuf::from("original.mp3"));
    assert_eq!(
        output.levels[0].peaks,
        vec![Peak {
            min: -0.3,
            max: 0.3
        }]
    );
    assert!(output.audio_path().exists());
}

#[test]
fn cached_builder_rejects_empty_or_incomplete_interleaved_frames() {
    for samples in [&[][..], &[0.1][..], &[0.1, 0.2, 0.3][..]] {
        assert_eq!(
            finish_builder(2, samples).unwrap_err(),
            "WAV has no complete audio frames"
        );
    }
}
