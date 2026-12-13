use super::*;
use crate::test_support::fixture;
use std::sync::Arc;

#[test]
fn wav_import_rejects_more_than_stereo() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("surround.wav");
    for channels in [3, 8] {
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..channels * 4 {
            writer.write_sample(1000_i16).unwrap();
        }
        writer.finalize().unwrap();
        let error = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap_err();
        assert!(error.contains("mono or stereo"), "{error}");
    }
}

#[test]
fn decoded_import_rejects_more_than_stereo() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("surround.aiff");
    // A four-frame, three-channel, 16-bit AIFF at 44.1 kHz.
    let mut bytes = b"FORM\0\0\0\0AIFFCOMM\0\0\0\x12".to_vec();
    bytes.extend_from_slice(&3_u16.to_be_bytes());
    bytes.extend_from_slice(&4_u32.to_be_bytes());
    bytes.extend_from_slice(&16_u16.to_be_bytes());
    bytes.extend_from_slice(&[0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
    bytes.extend_from_slice(b"SSND\0\0\0\x20\0\0\0\0\0\0\0\0");
    bytes.extend_from_slice(&[0; 24]);
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let error = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap_err();
    assert!(error.contains("mono or stereo"), "{error}");
}

#[test]
fn decoded_waveforms_match_readback_of_the_same_cached_pcm() {
    for name in crate::test_support::FORMATS {
        let path = fixture(name);
        let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
        let readback = load_audio(
            source.audio_path(),
            &crate::job_progress::JobProgress::default(),
        )
        .unwrap();
        assert_eq!(source.path, path);
        assert_eq!(
            (source.sample_rate, source.channels, source.frames),
            (readback.sample_rate, readback.channels, readback.frames),
            "{name}",
        );
        assert_eq!(source.levels.len(), readback.levels.len(), "{name}");
        for (actual, expected) in source.levels.iter().zip(&readback.levels) {
            assert_eq!(actual.frames_per_peak, expected.frames_per_peak, "{name}");
            assert_eq!(actual.peaks, expected.peaks, "{name}");
        }
        assert_eq!(source.features.len(), readback.features.len(), "{name}");
        for (actual, expected) in source.features.iter().zip(&readback.features) {
            assert_eq!(actual.frames_per_bin, expected.frames_per_bin, "{name}");
            assert_eq!(actual.bins.len(), expected.bins.len(), "{name}");
            for (actual, expected) in actual.bins.iter().zip(&expected.bins) {
                assert_eq!(
                    (actual.energy, actual.peaks, actual.rms, actual.frames),
                    (
                        expected.energy,
                        expected.peaks,
                        expected.rms,
                        expected.frames
                    ),
                    "{name}",
                );
            }
        }
    }
}

#[test]
fn source_snapshot_rejects_replacement_after_decoder_open() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("song.mp3");
    std::fs::copy(fixture("tone.mp3"), &path).unwrap();
    let decoder_file = File::open(&path).unwrap();
    let replacement = folder.path().join("replacement.flac");
    std::fs::copy(fixture("tone.flac"), &replacement).unwrap();
    std::fs::rename(replacement, &path).unwrap();
    let result = load_audio_file(
        &path,
        decoder_file,
        FileVersion::capture(&path).unwrap(),
        &crate::job_progress::JobProgress::default(),
    );
    assert!(
        result.is_err(),
        "old decoder audio accepted under replacement version"
    );
}
#[test]
fn cache_lives_with_source_owners_and_rejects_pcm_changes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("song.M4A");
    std::fs::write(&path, std::fs::read(fixture("tone-aac.m4a")).unwrap()).unwrap();
    let source = Arc::new(load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap());
    let cache_path = source.audio_path().to_path_buf();
    assert_ne!(cache_path, path);
    let second = source.clone();
    drop(source);
    assert!(cache_path.exists());
    let replacement = folder.path().join("replacement.m4a");
    std::fs::copy(&path, &replacement).unwrap();
    std::fs::rename(replacement, &path).unwrap();
    assert!(second.open_audio().is_ok());
    drop(second);
    assert!(!cache_path.exists());
    assert!(path.exists());

    let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(source.audio_path())
        .unwrap()
        .set_len(80)
        .unwrap();
    assert!(source.open_audio().is_err());
}

#[cfg(unix)]
#[test]
fn decoded_cache_rejects_same_size_rewrite_and_replacement() {
    use std::io::{SeekFrom, Write};
    for replace in [false, true] {
        let source = load_audio(
            &fixture("tone.flac"),
            &crate::job_progress::JobProgress::default(),
        )
        .unwrap();
        let path = source.audio_path();
        if replace {
            let replacement = tempfile::NamedTempFile::new_in(path.parent().unwrap()).unwrap();
            std::fs::copy(path, replacement.path()).unwrap();
            std::fs::rename(replacement.path(), path).unwrap();
        } else {
            let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            let modified = file.metadata().unwrap().modified().unwrap();
            file.seek(SeekFrom::End(-4)).unwrap();
            file.write_all(&0.75_f32.to_le_bytes()).unwrap();
            file.set_times(std::fs::FileTimes::new().set_modified(modified))
                .unwrap();
        }
        assert!(source.open_audio().is_err());
    }
}

#[test]
fn truncated_known_length_audio_is_rejected() {
    for name in [
        "tone.mp3",
        "tone-aac.m4a",
        "tone-alac.m4a",
        "tone.flac",
        "tone.aiff",
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        let bytes = std::fs::read(fixture(name)).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(
            load_audio(&path, &crate::job_progress::JobProgress::default()).is_err(),
            "truncated {name} was accepted"
        );
    }
}

#[test]
fn aiff_sound_length_excludes_header_and_trailing_metadata() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("metadata.aiff");
    let mut bytes = std::fs::read(fixture("tone.aiff")).unwrap();
    bytes.extend_from_slice(b"ANNO\0\0\0\x08abcdefgh");
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
    assert_eq!(source.frames, 44100);
    assert_eq!(source.duration_seconds(), 1.0);
}

#[test]
fn wav_import_owns_a_float32_snapshot() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("pcm.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for _ in 0..64 {
        writer.write_sample(0.25_f32).unwrap();
    }
    writer.finalize().unwrap();
    let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
    assert_ne!(source.audio_path(), path);
    std::fs::remove_file(&path).unwrap();
    assert!(source.open_audio().is_ok());
    assert_eq!(source.frames, 64);
    assert_eq!(source.levels[0].peaks[0].max, 0.25);
}

#[test]
fn aifc_float_pcm_keeps_exact_frames_without_the_old_ssnd_workaround() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("float.aifc");
    let original = std::fs::read(fixture("tone.aiff")).unwrap();
    let mut common = original[20..38].to_vec();
    common[2..6].copy_from_slice(&64_u32.to_be_bytes());
    common[6..8].copy_from_slice(&32_u16.to_be_bytes());
    common.extend_from_slice(b"fl32\x07Float32");
    let mut bytes = b"FORM\0\0\0\0AIFC".to_vec();
    bytes.extend_from_slice(b"COMM");
    bytes.extend_from_slice(&(common.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&common);
    bytes.extend_from_slice(b"SSND");
    bytes.extend_from_slice(&(8_u32 + 64 * 2 * 4).to_be_bytes());
    bytes.extend_from_slice(&[0; 8]);
    for _ in 0..128 {
        bytes.extend_from_slice(&0.25_f32.to_be_bytes());
    }
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
    assert_eq!(
        (source.sample_rate, source.channels, source.frames),
        (44100, 2, 64)
    );
    let mut reader = hound::WavReader::new(source.open_audio().unwrap()).unwrap();
    assert_eq!(
        reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        vec![0.25; 128]
    );
}

#[test]
fn wav_dispatch_captures_content_once() {
    let audio = crate::test_support::AudioFixture::new(8000, 1, 1024, |_, _| 0.25);
    crate::source::tests::CAPTURES.with(|n| n.set(0));
    let loaded = load_audio(
        &audio.source.path,
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert_eq!(loaded.frames, 1024);
    assert_eq!(crate::source::tests::CAPTURES.with(|n| n.get()), 1);
}

#[test]
fn imported_snapshots_survive_original_move_rewrite_and_removal() {
    for name in crate::test_support::FORMATS {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        std::fs::copy(fixture(name), &path).unwrap();
        let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
        let expected = std::fs::read(source.audio_path()).unwrap();
        std::fs::rename(&path, folder.path().join("moved")).unwrap();
        assert!(source.open_audio().is_ok(), "{name}");
        std::fs::write(&path, b"a different file").unwrap();
        assert!(source.open_audio().is_ok(), "{name}");
        std::fs::remove_file(&path).unwrap();
        assert!(source.open_audio().is_ok(), "{name}");
        assert_eq!(
            std::fs::read(source.audio_path()).unwrap(),
            expected,
            "{name}"
        );
    }
}

#[test]
fn wav_integer_encodings_normalize_once_into_float32_pcm() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("pcm.wav");
    for channels in [1, 2] {
        for bits in [8, 16, 24, 32] {
            let spec = hound::WavSpec {
                channels,
                sample_rate: 48000,
                bits_per_sample: bits,
                sample_format: hound::SampleFormat::Int,
            };
            let scale = 2_f64.powi(i32::from(bits) - 1);
            let samples = [
                -(scale as i64) as i32,
                -(scale / 2.0) as i32,
                0,
                (scale as i64 - 1) as i32,
            ];
            let mut writer = hound::WavWriter::create(&path, spec).unwrap();
            for sample in samples {
                writer.write_sample(sample).unwrap();
            }
            writer.finalize().unwrap();
            let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
            let mut reader = hound::WavReader::new(source.open_audio().unwrap()).unwrap();
            assert_eq!(
                reader.spec().sample_format,
                hound::SampleFormat::Float,
                "{bits} bit"
            );
            assert_eq!(reader.spec().bits_per_sample, 32);
            assert_eq!(
                (source.sample_rate, source.channels, source.frames),
                (48000, channels, 4 / u64::from(channels))
            );
            let actual = reader
                .samples::<f32>()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            let expected: Vec<_> = samples
                .into_iter()
                .map(|s| (f64::from(s) / scale) as f32)
                .collect();
            assert_eq!(actual, expected, "{bits} bit, {channels} channels");
        }
    }
}

fn write_rate_fixture(path: &Path, rate: u32) {
    if path.extension().unwrap() == "wav" {
        let mut writer = hound::WavWriter::create(
            path,
            hound::WavSpec {
                channels: 2,
                sample_rate: rate.max(1),
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..128 {
            writer.write_sample(8192_i16).unwrap();
        }
        writer.finalize().unwrap();
        if rate == 0 {
            let mut bytes = std::fs::read(path).unwrap();
            bytes[24..32].fill(0);
            std::fs::write(path, bytes).unwrap();
        }
    } else {
        let mut bytes = std::fs::read(fixture("tone.aiff")).unwrap();
        let mut extended = [0; 10];
        if rate != 0 {
            let exponent = 31 - rate.leading_zeros();
            extended[..2].copy_from_slice(&((exponent + 16383) as u16).to_be_bytes());
            extended[2..].copy_from_slice(&(u64::from(rate) << (63 - exponent)).to_be_bytes());
        }
        bytes[28..38].copy_from_slice(&extended);
        std::fs::write(path, bytes).unwrap();
    }
}

#[test]
fn imports_reject_rates_outside_analysis_domain() {
    let folder = tempfile::tempdir().unwrap();
    for format in ["wav", "aiff"] {
        let path = folder.path().join(format!("rate.{format}"));
        for rate in [7999, 384001, 0, 1, 1000000] {
            write_rate_fixture(&path, rate);
            let error =
                load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap_err();
            assert!(
                error.contains("8–384 kHz"),
                "{format} at {rate} Hz: {error}"
            );
        }
    }
}

#[test]
fn imports_keep_supported_sample_rates_without_resampling() {
    let folder = tempfile::tempdir().unwrap();
    for format in ["wav", "aiff"] {
        let path = folder.path().join(format!("rate.{format}"));
        for rate in [8000, 44100, 48000, 96000, 192000, 384000] {
            write_rate_fixture(&path, rate);
            let source = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
            assert_eq!(source.sample_rate, rate, "{format}");
            assert_eq!(source.channels, 2, "{format}");
            assert_eq!(
                source.frames,
                if format == "wav" { 64 } else { 44100 },
                "{format}"
            );
        }
    }
}

#[test]
fn captured_audio_loader_rewinds_the_validated_descriptor() {
    use std::io::{Read, Seek};
    let f = crate::test_support::AudioFixture::new(48000, 1, 3, |i, _| [0.25, -0.5, 0.75][i]);
    let mut file = File::open(f.file.path()).unwrap();
    let mut header = [0; 12];
    file.read_exact(&mut header).unwrap();
    assert_eq!(file.stream_position().unwrap(), 12);
    let version = FileVersion::capture_file(f.file.path(), &mut file).unwrap();
    assert_eq!(version, FileVersion::capture(f.file.path()).unwrap());
    assert_eq!(
        file.stream_position().unwrap(),
        file.metadata().unwrap().len()
    );
    let loaded = load_audio_file(
        f.file.path(),
        file,
        version,
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert_eq!(loaded.frames, 3);
    loaded
        .version
        .validate(&loaded.open_audio().unwrap(), loaded.audio_path())
        .unwrap();
    assert_eq!(
        loaded.levels[0].peaks[0],
        crate::waveform::Peak {
            min: -0.5,
            max: 0.75
        }
    );
}
#[test]
fn captured_audio_loader_rejects_a_descriptor_from_before_path_replacement() {
    let f = crate::test_support::AudioFixture::new(48000, 1, 3, |i, _| [0.25, -0.5, 0.75][i]);
    let old = File::open(f.file.path()).unwrap();
    let original = FileVersion::capture(f.file.path()).unwrap();
    let replacement = tempfile::NamedTempFile::new().unwrap();
    std::fs::copy(f.file.path(), replacement.path()).unwrap();
    std::fs::rename(replacement.path(), f.file.path()).unwrap();
    let new_version = FileVersion::capture(f.file.path()).unwrap();
    for (file, version) in [
        (old, new_version),
        (File::open(f.file.path()).unwrap(), original),
    ] {
        assert!(
            load_audio_file(
                f.file.path(),
                file,
                version,
                &crate::job_progress::JobProgress::default()
            )
            .is_err()
        );
    }
}

#[test]
fn wav_import_rejects_incomplete_pcm_payloads() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("partial.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for _ in 0..4 {
        writer.write_sample(0.25_f32).unwrap();
    }
    writer.finalize().unwrap();
    let complete = std::fs::read(&path).unwrap();
    let data = complete.windows(4).position(|b| b == b"data").unwrap();
    for missing in [1, 4] {
        let mut bytes = complete[..complete.len() - missing].to_vec();
        let riff_len = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff_len.to_le_bytes());
        let data_len = (bytes.len() - data - 8) as u32;
        bytes[data + 4..data + 8].copy_from_slice(&data_len.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        assert!(
            load_audio(&path, &crate::job_progress::JobProgress::default()).is_err(),
            "accepted an incomplete sample/frame missing {missing} bytes"
        );
    }
}

#[test]
fn float_pcm_preserves_finite_values_outside_unit_range() {
    let file = crate::test_support::AudioFixture::new(48000, 1, 4, |i, _| {
        [-1.5, 2.25, f32::MAX, f32::MIN][i]
    });
    let mut reader = hound::WavReader::new(file.source.open_audio().unwrap()).unwrap();
    assert_eq!(
        reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        [-1.5, 2.25, f32::MAX, f32::MIN]
    );
}

#[test]
fn wav_import_rejects_oversize_float32_expansion_before_decoding() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("oversize.wav");
    write_rate_fixture(&path, 48000);
    let mut bytes = std::fs::read(&path).unwrap();
    let data = bytes.windows(4).position(|b| b == b"data").unwrap();
    bytes[data + 4..data + 8].copy_from_slice(&3_000_000_000_u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&(3_000_000_000_u32 + data as u32).to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    let error = load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap_err();
    assert!(error.contains("4 GB PCM limit"), "{error}");
}

#[test]
fn vorbis_import_trims_to_the_declared_final_granule() {
    let source = load_audio(
        &fixture("tone.ogg"),
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    // The checked-in fixture contains one second, with a final granule of 44,100.
    // Symphonia 0.5.5 emitted another 1,020 padded frames after that position.
    assert_eq!(source.frames, 44100);
}

#[test]
fn wav_24_bit_packed_and_padded_containers_preserve_every_sample() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("pcm24.wav");
    for channels in [1, 2] {
        let samples: Vec<i32> = (0..2049 * channels)
            .map(|i| [-8388608, -4194304, -96, 0, 23052, 8388607][usize::from(i) % 6])
            .collect();
        for bytes_per_sample in [3, 4] {
            let mut bytes = Vec::new();
            let mut writer = hound::WavWriter::new_with_spec_ex(
                std::io::Cursor::new(&mut bytes),
                hound::WavSpecEx {
                    spec: hound::WavSpec {
                        channels,
                        sample_rate: 48000,
                        bits_per_sample: 24,
                        sample_format: hound::SampleFormat::Int,
                    },
                    bytes_per_sample,
                },
            )
            .unwrap();
            for &sample in &samples {
                writer.write_sample(sample).unwrap();
            }
            writer.finalize().unwrap();
            for legacy in [false, true] {
                let mut encoded = bytes.clone();
                if legacy {
                    let fmt = encoded.windows(4).position(|b| b == b"fmt ").unwrap();
                    encoded[fmt + 8..fmt + 10].copy_from_slice(&1_u16.to_le_bytes());
                    encoded[fmt + 22..fmt + 24].copy_from_slice(&24_u16.to_le_bytes());
                }
                std::fs::write(&path, encoded).unwrap();
                let source =
                    load_audio(&path, &crate::job_progress::JobProgress::default()).unwrap();
                assert_eq!((source.channels, source.frames), (channels, 2049));
                let mut reader = hound::WavReader::new(source.open_audio().unwrap()).unwrap();
                let actual = reader
                    .samples::<f32>()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert_eq!(actual.len(), samples.len());
                for (i, (&actual, &sample)) in actual.iter().zip(&samples).enumerate() {
                    assert_eq!(
                        actual,
                        (f64::from(sample) / 8388608.0) as f32,
                        "sample {i}, {channels} channels, {bytes_per_sample} bytes/sample, legacy={legacy}"
                    );
                }
            }
        }
    }
}
