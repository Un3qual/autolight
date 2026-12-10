use crate::{job_progress::JobProgress, spectrogram::*, test_support::AudioFixture};
use std::sync::atomic::AtomicBool;

fn key(compute: ComputeSettings, level: u8, index: u64) -> TileKey {
    TileKey {
        compute,
        level,
        index,
    }
}
fn tile(f: &AudioFixture, compute: ComputeSettings, level: u8, index: u64) -> Tile {
    read_tile(
        &f.source,
        key(compute, level, index),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap()
}
fn tone(frame: usize, bin: usize, fft: usize) -> f32 {
    (std::f64::consts::TAU * bin as f64 * frame as f64 / fft as f64).sin() as f32
}

#[test]
#[ignore = "paired release raw FFT tile probe"]
fn raw_tile_setup_timing() {
    use std::{
        hash::{DefaultHasher, Hash, Hasher},
        time::Instant,
    };

    let short = AudioFixture::new(48000, 2, 641, |i, ch| tone(i, 3 + ch, 256));
    let full = AudioFixture::new(48000, 2, 270_337, |i, ch| tone(i, 3 + ch, 256));
    for (name, sizes, fixture, index, rounds) in [
        ("short-mixed", FFT_SIZES, &short, 0, 100),
        ("full-small", &[256][..], &full, 4, 80),
        ("full-large", &[8192][..], &full, 0, 12),
    ] {
        let settings: Vec<_> = sizes
            .iter()
            .flat_map(|&fft_size| {
                [
                    WindowFunction::Hann,
                    WindowFunction::Hamming,
                    WindowFunction::Blackman,
                    WindowFunction::Rectangular,
                    WindowFunction::BlackmanHarris,
                    WindowFunction::FlatTop,
                ]
                .into_iter()
                .map(move |window| ComputeSettings {
                    fft_size,
                    window,
                    ..Default::default()
                })
            })
            .collect();
        let mut digest = DefaultHasher::new();
        let cold = Instant::now();
        let first: Vec<_> = settings
            .iter()
            .map(|&compute| tile(fixture, compute, 0, index))
            .collect();
        let cold = cold.elapsed().as_nanos() / settings.len() as u128;
        for result in first {
            result
                .powers
                .iter()
                .for_each(|p| p.to_bits().hash(&mut digest));
        }
        let start = Instant::now();
        for _ in 0..rounds {
            for &compute in &settings {
                std::hint::black_box(tile(fixture, compute, 0, index));
            }
        }
        eprintln!(
            "TILE_PROBE {name} ns={} first_ns={cold} hash={:016x}",
            start.elapsed().as_nanos() / (rounds * settings.len()) as u128,
            digest.finish()
        );
    }
}

#[test]
fn spectrogram_dsp_full_scale_tones_are_window_normalized_at_every_overlap() {
    for &fft_size in FFT_SIZES {
        let fft = usize::from(fft_size);
        let f = AudioFixture::new(48000, 1, fft * 2 + 1, |frame, _| tone(frame, 8, fft));
        for window in [
            WindowFunction::Hann,
            WindowFunction::Hamming,
            WindowFunction::Blackman,
            WindowFunction::Rectangular,
            WindowFunction::BlackmanHarris,
            WindowFunction::FlatTop,
        ] {
            for overlap in [
                Overlap::None,
                Overlap::Half,
                Overlap::ThreeQuarters,
                Overlap::SevenEighths,
            ] {
                let compute = ComputeSettings {
                    fft_size,
                    window,
                    overlap,
                    channel: Channel::Combined,
                };
                let t = tile(&f, compute, 0, 0);
                // The center one FFT into the file has complete context at every hop.
                let column = fft / compute.hop() as usize;
                let db = 10.0 * t.power(column, 8).log10();
                assert!(db.abs() < 0.15, "{fft_size}/{window:?}/{overlap:?}: {db}");
            }
        }
    }
}
#[test]
fn spectrogram_dsp_dc_and_nyquist_are_not_doubled() {
    for &fft_size in FFT_SIZES {
        let fft = usize::from(fft_size);
        for (bin, alternating) in [(0, false), (fft / 2, true)] {
            let f = AudioFixture::new(48000, 1, fft * 2 + 1, |frame, _| {
                if alternating && frame % 2 == 1 {
                    -1.0
                } else {
                    1.0
                }
            });
            let t = tile(
                &f,
                ComputeSettings {
                    fft_size,
                    ..Default::default()
                },
                0,
                0,
            );
            assert!(
                (t.power(4, bin) - 1.0).abs() < 1e-5,
                "{fft_size}: bin {bin}"
            );
        }
    }
}
#[test]
fn spectrogram_dsp_combined_preserves_antiphase_and_mid_side_are_explicit() {
    let f = AudioFixture::new(8192, 2, 2048, |frame, ch| {
        tone(frame, 8, 256) * if ch == 0 { 1.0 } else { -1.0 }
    });
    for (channel, power) in [
        (Channel::Combined, 1.0),
        (Channel::Left, 1.0),
        (Channel::Right, 1.0),
        (Channel::Mid, 1e-16),
        (Channel::Side, 1.0),
    ] {
        let t = tile(
            &f,
            ComputeSettings {
                fft_size: 256,
                channel,
                ..Default::default()
            },
            0,
            0,
        );
        assert!((t.power(8, 8) - power).abs() < 1e-5, "{channel:?}");
    }
}
#[test]
fn spectrogram_dsp_combined_averages_stereo_powers() {
    let f = AudioFixture::new(8192, 2, 2048, |frame, ch| {
        if ch == 0 { tone(frame, 8, 256) } else { 0.0 }
    });
    for (channel, expected) in [
        (Channel::Combined, 0.5),
        (Channel::Left, 1.0),
        (Channel::Right, 0.0),
    ] {
        let t = tile(
            &f,
            ComputeSettings {
                fft_size: 256,
                channel,
                ..Default::default()
            },
            0,
            0,
        );
        assert!((t.power(8, 8) - expected).abs() < 1e-5, "{channel:?}");
    }
}
#[test]
fn spectrogram_dsp_adjacent_tiles_include_the_same_boundary_context() {
    let f = AudioFixture::new(
        8192,
        1,
        17000,
        |frame, _| if frame == 16383 { 1.0 } else { 0.0 },
    );
    let compute = ComputeSettings {
        fft_size: 256,
        window: WindowFunction::Rectangular,
        ..Default::default()
    };
    let left = tile(&f, compute, 0, 0);
    let right = tile(&f, compute, 0, 1);
    assert_eq!(right.first_frame, 16384);
    assert_eq!(left.power(255, 8), 1.0 / 16384.0);
    assert_eq!(right.power(0, 8), 1.0 / 16384.0);
}
#[test]
fn spectrogram_dsp_overview_preserves_an_impulse_between_column_centers() {
    let f = AudioFixture::new(
        8192,
        1,
        2048,
        |frame, _| if frame == 128 { 1.0 } else { 0.0 },
    );
    let t = tile(
        &f,
        ComputeSettings {
            fft_size: 256,
            window: WindowFunction::Rectangular,
            ..Default::default()
        },
        2,
        0,
    );
    assert_eq!(t.power(0, 8), 1.0 / 16384.0);
}
#[test]
fn spectrogram_dsp_chirp_tracks_frequency_in_the_global_frame_domain() {
    let f = AudioFixture::new(8192, 1, 4096, |frame, _| {
        let seconds = frame as f64 / 8192.0;
        (std::f64::consts::TAU * (256.0 * seconds + 768.0 * seconds * seconds)).sin() as f32
    });
    let t = tile(
        &f,
        ComputeSettings {
            fft_size: 256,
            ..Default::default()
        },
        0,
        0,
    );
    for (column, expected) in [(16, 14), (32, 20), (48, 26)] {
        let bin = (0..t.bins)
            .max_by(|&a, &b| t.power(column, a).total_cmp(&t.power(column, b)))
            .unwrap();
        assert!(bin.abs_diff(expected) <= 1, "column={column}, bin={bin}");
    }
}
#[test]
fn spectrogram_dsp_silence_and_partial_tail_are_finite_without_extra_centers() {
    let f = AudioFixture::new(8192, 1, 257, |_, _| 0.0);
    let t = tile(
        &f,
        ComputeSettings {
            fft_size: 256,
            ..Default::default()
        },
        0,
        0,
    );
    assert_eq!(t.columns, 5);
    assert!(t.powers.iter().all(|&power| power == 1e-16));
    let short = AudioFixture::new(8192, 1, 1, |_, _| 1.0);
    assert_eq!(
        tile(
            &short,
            ComputeSettings {
                fft_size: 256,
                ..Default::default()
            },
            0,
            0
        )
        .columns,
        1
    );
}
#[test]
fn spectrogram_dsp_rejects_changed_audio_invalid_fft_and_canceled_reads() {
    let f = AudioFixture::new(8192, 1, 1024, |_, _| 0.0);
    let k = key(ComputeSettings::default(), 0, 0);
    assert!(
        read_tile(
            &f.source,
            k,
            &AtomicBool::new(true),
            &JobProgress::default()
        )
        .is_err()
    );
    assert!(
        read_tile(
            &f.source,
            key(
                ComputeSettings {
                    fft_size: 257,
                    ..Default::default()
                },
                0,
                0
            ),
            &AtomicBool::new(false),
            &JobProgress::default()
        )
        .is_err()
    );
    std::fs::write(f.source.audio_path(), b"changed").unwrap();
    assert!(
        read_tile(
            &f.source,
            k,
            &AtomicBool::new(false),
            &JobProgress::default()
        )
        .is_err()
    );
}
#[cfg(unix)]
#[test]
fn spectrogram_dsp_original_changes_keep_audio_valid_but_pcm_rewrites_do_not() {
    let f = crate::test_support::AudioFixture::new(8000, 1, 1000, |_, _| 0.2);
    let file = f.file.as_file();
    let before = file.metadata().unwrap();
    let mut permissions = before.permissions();
    permissions.set_readonly(true);
    file.set_permissions(permissions).unwrap();
    assert!(
        f.source.open_audio().is_ok(),
        "permission/access metadata changed, audio bytes did not"
    );
    // A same-size edit with a restored mtime must still be rejected.
    use std::io::{Seek, Write};
    file.set_permissions(before.permissions()).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(f.source.audio_path())
        .unwrap();
    let modified = file.metadata().unwrap().modified().unwrap();
    file.seek(std::io::SeekFrom::Start(80)).unwrap();
    file.write_all(&[0; 4]).unwrap();
    file.set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    assert!(f.source.open_audio().is_err());
}

#[test]
fn spectrogram_dsp_decoded_formats_support_repeated_fft_changes() {
    for name in crate::test_support::FORMATS {
        let source = crate::audio_import::load_audio(
            &crate::test_support::fixture(name),
            &crate::job_progress::JobProgress::default(),
        )
        .unwrap();
        for fft in [2048, 4096, 512, 8192] {
            let settings = ComputeSettings {
                fft_size: fft,
                ..Default::default()
            };
            let result = crate::spectrogram::read_tile(
                &source,
                TileKey {
                    compute: settings,
                    level: 0,
                    index: 0,
                },
                &std::sync::atomic::AtomicBool::new(false),
                &crate::job_progress::JobProgress::default(),
            );
            assert!(result.is_ok(), "{name} FFT {fft}: {result:?}");
        }
    }
}

#[test]
fn batch6_pooled_tiles_match_direct_powers_across_settings_and_eof() {
    let f = AudioFixture::new(48000, 2, 32769, |n, ch| {
        let gain = if n % 1000 < 100 { 0.8 } else { 0.1 };
        ((n as f32 * 0.173 + ch as f32 * 0.6).sin() * gain) + (n as f32 * 0.013).cos() * 0.05
    });
    let cancel = AtomicBool::new(false);
    let mut settings = Vec::new();
    for fft in FFT_SIZES {
        settings.push(ComputeSettings {
            fft_size: *fft,
            ..Default::default()
        });
    }
    for window in [
        WindowFunction::Hann,
        WindowFunction::Hamming,
        WindowFunction::Blackman,
        WindowFunction::Rectangular,
        WindowFunction::BlackmanHarris,
        WindowFunction::FlatTop,
    ] {
        settings.push(ComputeSettings {
            window,
            ..Default::default()
        });
    }
    for overlap in [
        Overlap::None,
        Overlap::Half,
        Overlap::ThreeQuarters,
        Overlap::SevenEighths,
    ] {
        settings.push(ComputeSettings {
            overlap,
            ..Default::default()
        });
    }
    for channel in [
        Channel::Combined,
        Channel::Right,
        Channel::Mid,
        Channel::Side,
    ] {
        settings.push(ComputeSettings {
            channel,
            ..Default::default()
        });
    }
    let mut seen = std::collections::HashSet::new();
    for compute in settings.into_iter().filter(|s| seen.insert(*s)) {
        for level in [1, 2] {
            let span = key(compute, level, 0).frames_per_column().unwrap() * TILE_COLUMNS;
            let last = (f.source.frames - 1) / span;
            let mut indices = vec![0, last];
            indices.dedup();
            for index in indices {
                let first = tile(&f, compute, level - 1, index * 2);
                let next_start = (index * 2 + 1) * TILE_COLUMNS * first.frames_per_column;
                let next = (next_start < f.source.frames)
                    .then(|| tile(&f, compute, level - 1, index * 2 + 1));
                let pooled = first.coarsen(next.as_ref(), &cancel).unwrap().unwrap();
                let direct = tile(&f, compute, level, index);
                assert_eq!(pooled.key, direct.key);
                assert_eq!(
                    (
                        pooled.first_frame,
                        pooled.frames_per_column,
                        pooled.columns,
                        pooled.bins
                    ),
                    (
                        direct.first_frame,
                        direct.frames_per_column,
                        direct.columns,
                        direct.bins
                    )
                );
                assert_eq!(
                    pooled
                        .powers
                        .iter()
                        .map(|v| v.to_bits())
                        .collect::<Vec<_>>(),
                    direct
                        .powers
                        .iter()
                        .map(|v| v.to_bits())
                        .collect::<Vec<_>>(),
                    "{compute:?}, level={level}, index={index}"
                );
            }
        }
    }
}

#[test]
fn batch6_pooled_tiles_reject_bad_coverage_and_cancellation() {
    let f = AudioFixture::new(48000, 1, 262144, |n, _| (n as f32 * 0.3).sin());
    let compute = ComputeSettings::default();
    let mut first = tile(&f, compute, 0, 0);
    let mut next = tile(&f, compute, 0, 1);
    let cancel = AtomicBool::new(false);
    next.key.index = 2;
    assert!(first.coarsen(Some(&next), &cancel).unwrap().is_none());
    next.key.index = 1;
    first.powers[0] = f32::NAN;
    assert!(first.coarsen(Some(&next), &cancel).unwrap().is_none());
    first.powers[0] = FLOOR;
    first.columns -= 1;
    assert!(first.coarsen(Some(&next), &cancel).unwrap().is_none());
    assert!(first.coarsen(None, &AtomicBool::new(true)).is_err());
}

#[test]
fn batch6_pooled_source_checks_pcm_domain_and_complete_fine_columns() {
    let mut f = AudioFixture::new(48000, 1, 262145, |n, _| (n as f32 * 0.3).sin());
    let compute = ComputeSettings::default();
    let first = tile(&f, compute, 0, 0);
    let next = tile(&f, compute, 0, 1);
    let cancel = AtomicBool::new(false);
    let progress = JobProgress::default();
    let coarse = key(compute, 1, 0);
    assert!(
        pool_tiles(&f.source, coarse, &first, None, &cancel, &progress)
            .unwrap()
            .is_none()
    );
    std::sync::Arc::get_mut(&mut f.source).unwrap().frames += 1;
    assert!(pool_tiles(&f.source, coarse, &first, Some(&next), &cancel, &progress).is_err());
    assert!(
        pool_tiles(
            &f.source,
            coarse,
            &first,
            Some(&next),
            &AtomicBool::new(true),
            &progress
        )
        .is_err()
    );
}
