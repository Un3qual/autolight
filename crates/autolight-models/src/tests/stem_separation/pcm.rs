use crate::stem_separation::{
    Model,
    pcm::{PcmWriter, prepare_input, resample},
};
use autolight_audio::test_support::{AudioFixture, pcm_fixture};

#[test]
#[ignore = "paired release PCM resampling probe"]
fn pcm_resample_timing() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let source = AudioFixture::new(48000, 2, 384007, |frame, channel| {
        ((frame + channel) as f32 / 73.0).sin()
    });
    for (rate, channels) in [(44100, 2), (22051, 1), (48000, 1)] {
        let frames = 384007;
        let expected = (frames * rate + 24000) / 48000;
        let convert = |emit: &mut dyn FnMut(&[f32]) -> Result<(), String>| {
            resample(
                &mut source.source.open_pcm().unwrap(),
                frames,
                rate as u32,
                channels,
                expected,
                || Ok(()),
                emit,
            )
            .unwrap();
        };
        let mut digest = DefaultHasher::new();
        let mut length = 0;
        convert(&mut |block| {
            length += block.len();
            block.iter().for_each(|s| s.to_bits().hash(&mut digest));
            Ok(())
        });
        let started = std::time::Instant::now();
        for _ in 0..20 {
            convert(&mut |block| {
                std::hint::black_box(block);
                Ok(())
            });
        }
        eprintln!(
            "PCM_PROBE stem-{rate}-{channels} ns={} length={length} hash={:016x}",
            started.elapsed().as_nanos() / 20,
            digest.finish()
        );
    }
}

#[test]
fn equal_rate_channel_conversion_preserves_a_changed_partial_final_block() {
    for (input_channels, channels, first, last) in [
        (1, 2, vec![0.25, 0.25], vec![0.5, 0.5]),
        (2, 1, vec![0.25], vec![0.5]),
    ] {
        let fixture = AudioFixture::new(44100, input_channels, 1025, |frame, channel| {
            if frame == 1024 {
                0.5
            } else if input_channels == 1 {
                0.25
            } else if channel == 0 {
                0.75
            } else {
                -0.25
            }
        });
        let mut actual = Vec::new();
        resample(
            &mut fixture.source.open_pcm().unwrap(),
            1025,
            44100,
            channels,
            1025,
            || Ok(()),
            |block| {
                actual.extend_from_slice(block);
                Ok(())
            },
        )
        .unwrap();
        let mut expected = first.repeat(1024);
        expected.extend_from_slice(&last);
        assert_eq!(actual, expected);
    }
}

#[test]
fn resampling_propagates_cancellation_and_emit_failure_before_more_output() {
    use std::cell::Cell;
    let fixture = AudioFixture::new(48000, 2, 8193, |_, _| 0.25);
    for cancel in [true, false] {
        let checks = Cell::new(0);
        let blocks = Cell::new(0);
        let result = resample(
            &mut fixture.source.open_pcm().unwrap(),
            8193,
            44100,
            2,
            7527,
            || {
                checks.set(checks.get() + 1);
                if cancel && checks.get() == 3 {
                    Err("cancelled".into())
                } else {
                    Ok(())
                }
            },
            |_| {
                blocks.set(blocks.get() + 1);
                if !cancel && blocks.get() == 3 {
                    Err("emit failed".into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(
            result,
            Err(if cancel { "cancelled" } else { "emit failed" }.into())
        );
        assert_eq!(
            (checks.get(), blocks.get()),
            (3, if cancel { 2 } else { 3 })
        );
    }
}

#[cfg(unix)]
#[test]
fn matching_model_input_reuses_the_snapshot_without_a_pcm_copy() {
    use std::os::unix::fs::MetadataExt;
    let fixture = AudioFixture::new(44100, 2, 333, |frame, channel| {
        (frame + channel) as f32 / 400.0
    });
    let prepared = prepare_input(&fixture.source, Model::ScnetSmall, || Ok(())).unwrap();
    let file = prepared.reader.into_inner().into_inner();
    let expected = fixture.source.open_audio().unwrap().metadata().unwrap();
    let actual = file.metadata().unwrap();
    assert_eq!(
        (actual.dev(), actual.ino()),
        (expected.dev(), expected.ino())
    );
}

#[test]
fn roformer_skips_unused_waveform_normalization() {
    let fixture = AudioFixture::new(48000, 1, 8193, |frame, _| 0.25 + (frame % 7) as f32 * 0.01);
    let prepared = prepare_input(&fixture.source, Model::BsRoformer, || Ok(())).unwrap();
    assert_eq!((prepared.mean, prepared.std), (0.0, 1.0));
}

#[test]
fn preparation_preserves_normalization_for_signal_silence_dc_and_antiphase() {
    for (samples, expected) in [
        (
            vec![[1.0, 1.0], [2.0, 2.0], [4.0, 4.0]],
            (7.0_f32 / 3.0, 1.5275252_f32),
        ),
        (
            vec![[1.0, -1.0], [2.0, -2.0], [3.0, -3.0]],
            (0.0, 2.1602468),
        ),
        (vec![[0.25, 0.25]; 3], (0.25, 1e-8)),
        (vec![[0.0, 0.0]], (0.0, 1e-8)),
    ] {
        let fixture = AudioFixture::new(44100, 2, samples.len(), |f, c| samples[f][c]);
        let prepared = prepare_input(&fixture.source, Model::HtDemucs, || Ok(())).unwrap();
        assert_eq!((prepared.mean, prepared.std), expected);
    }
}

#[test]
fn near_silent_dc_retains_the_centered_fallback_across_a_partial_block() {
    let epsilon = f32::EPSILON / 4.0;
    let fixture = AudioFixture::new(44100, 2, 1025, |frame, _| {
        if frame % 2 == 0 {
            0.25 + epsilon
        } else {
            0.25 - epsilon
        }
    });
    let prepared = prepare_input(&fixture.source, Model::ScnetSmall, || Ok(())).unwrap();
    // 513 positive and 512 negative perturbations. Independent centered variance
    // is epsilon² * (1 - 1/1025²); std below is rounded once to f32.
    assert_eq!((prepared.mean, prepared.std), (0.25, 2.9802308e-8));
}

#[test]
fn preparation_preserves_pcm_across_domains_and_partial_tails() {
    for channels in [1, 2] {
        for rate in [44100, 48000, 32000] {
            for frames in [1, 333, 8193] {
                let fixture = AudioFixture::new(rate, channels, frames, |f, c| {
                    (f as f32 * 0.1).sin() * if c == 0 { 0.25 } else { 0.125 }
                });
                let mut prepared =
                    prepare_input(&fixture.source, Model::ScnetSmall, || Ok(())).unwrap();
                let mut expected = Vec::new();
                resample(
                    &mut fixture.source.open_pcm().unwrap(),
                    frames as u64,
                    44100,
                    2,
                    prepared.frames,
                    || Ok(()),
                    |block| {
                        expected.extend_from_slice(block);
                        Ok(())
                    },
                )
                .unwrap();
                // Incumbent two-pass arithmetic, independent of the new accumulator.
                let mut sum = 0.0_f64;
                let mut squares = 0.0_f64;
                for frame in expected.chunks_exact(2) {
                    let mono = (f64::from(frame[0]) + f64::from(frame[1])) * 0.5;
                    sum += mono;
                    squares += mono * mono;
                }
                let mean = sum / prepared.frames as f64;
                let variance = ((squares - sum * mean)
                    / prepared.frames.saturating_sub(1).max(1) as f64)
                    .max(0.0);
                let std = if variance > 1e-12 {
                    (variance.sqrt() as f32).max(1e-8)
                } else {
                    let mut centered = 0.0_f64;
                    for &sample in &expected {
                        centered += (f64::from(sample) - mean).powi(2);
                    }
                    ((centered / expected.len() as f64).sqrt() as f32).max(1e-8)
                };
                assert_eq!((prepared.mean, prepared.std), (mean as f32, std));
                let actual = prepared
                    .reader
                    .by_ref()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert_eq!(actual, expected, "{channels}ch/{rate}Hz/{frames}frames");
            }
        }
    }
}

#[test]
fn preparation_rejects_cancelled_or_changed_source() {
    for model in [Model::ScnetSmall, Model::BsRoformer] {
        let fixture = AudioFixture::new(44100, 2, 333, |_, _| 0.25);
        assert!(prepare_input(&fixture.source, model, || Err("cancelled".into())).is_err());
        std::fs::write(fixture.source.audio_path(), b"changed").unwrap();
        assert!(prepare_input(&fixture.source, model, || Ok(())).is_err());
    }
}

#[test]
fn final_writer_preserves_visual_features_and_raw_writer_rejects_invalid_audio() {
    let fixture = AudioFixture::new(48000, 2, 333, |f, c| {
        (f as f32 * 0.1).sin() * if c == 0 { 0.25 } else { -0.125 }
    });
    let samples = fixture
        .source
        .open_pcm()
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut writer = PcmWriter::new(48000, 2).unwrap();
    for block in samples.chunks(10) {
        writer.write(block).unwrap();
    }
    let output = writer.finish(&fixture.source, 333).unwrap();
    assert_eq!(
        format!("{:?}", output.levels),
        format!("{:?}", fixture.source.levels)
    );
    assert_eq!(
        format!("{:?}", output.features),
        format!("{:?}", fixture.source.features)
    );
    let mut writer = PcmWriter::raw(44100, 2).unwrap();
    assert!(writer.write(&[0.0]).is_err());
    assert!(writer.write(&[f32::NAN, 0.0]).is_err());
    writer.write(&[1.0, -1.0]).unwrap();
    assert!(writer.finish_pcm(2).is_err());
}

#[test]
fn skipping_roformer_statistics_still_rejects_nonfinite_pcm_before_inference() {
    use std::{cell::Cell, sync::Arc};
    let fixture = AudioFixture::new(44100, 2, 3, |_, _| 0.25);
    let mut source = Arc::try_unwrap(fixture.source).unwrap();
    let mut writer = hound::WavWriter::create(
        source.audio_path(),
        hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for value in [0.25, 0.25, f32::NAN, 0.25, 0.25, 0.25] {
        writer.write_sample(value).unwrap();
    }
    writer.finalize().unwrap();
    // Deliberately construct a version-current snapshot with invalid sample data,
    // so this exercises finite checks rather than the earlier mutation guard.
    autolight_audio::test_support::restamp_pcm(&mut source);
    assert!(prepare_input(&source, Model::ScnetSmall, || Ok(())).is_err());
    let mut prepared = prepare_input(&source, Model::BsRoformer, || Ok(())).unwrap();
    let inferred = Cell::new(false);
    let result = crate::stem_separation::stream::process_chunks(
        &mut prepared.reader,
        prepared.frames,
        16,
        4,
        || Ok(()),
        |_, _, stems| {
            inferred.set(true);
            *stems = vec![vec![0.0; 32]];
            Ok(())
        },
        |_| Ok(()),
    );
    assert!(result.is_err());
    assert!(!inferred.get());
}

#[test]
fn prepared_input_detects_changes_after_preparation_and_cancels_mid_scan() {
    use std::cell::Cell;
    for rate in [44100, 48000] {
        let fixture = AudioFixture::new(rate, 2, 8193, |_, _| 0.25);
        let checks = Cell::new(0);
        assert!(
            prepare_input(&fixture.source, Model::ScnetSmall, || {
                checks.set(checks.get() + 1);
                if checks.get() == 3 {
                    Err("cancelled".into())
                } else {
                    Ok(())
                }
            })
            .is_err()
        );
    }
    let fixture = AudioFixture::new(44100, 2, 333, |_, _| 0.25);
    let prepared = prepare_input(&fixture.source, Model::ScnetSmall, || Ok(())).unwrap();
    std::fs::write(fixture.source.audio_path(), b"changed after preparation").unwrap();
    assert!(prepared.validate(&fixture.source).is_err());
}
#[test]
fn resampling_roundtrip_retains_source_domain_and_mono_layout() {
    for channels in [1, 2] {
        for frames in [1, 333, 8193] {
            let (_dir, source) = pcm_fixture(channels, frames);
            let mut reader = source.open_pcm().unwrap();
            let count = (source.frames * 44100 + 24000) / 48000;
            let count = count.max(1);
            let mut writer = PcmWriter::new(44100, 2).unwrap();
            resample(
                &mut reader,
                source.frames,
                44100,
                2,
                count,
                || Ok(()),
                |block| writer.write(block),
            )
            .unwrap();
            let converted = writer.finish(&source, count).unwrap();
            let mut reader = converted.open_pcm().unwrap();
            let mut writer = PcmWriter::new(48000, channels).unwrap();
            resample(
                &mut reader,
                count,
                48000,
                channels,
                source.frames,
                || Ok(()),
                |block| writer.write(block),
            )
            .unwrap();
            let back = writer.finish(&source, source.frames).unwrap();
            assert_eq!(
                (back.frames, back.sample_rate, back.channels),
                (frames as u64, 48000, channels)
            );
            let data = back
                .open_pcm()
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>();
            assert!(data.iter().all(|v| v.is_finite()));
            if frames > 1 {
                assert!(data.iter().any(|v| v.abs() > 0.01));
            }
        }
    }
}
