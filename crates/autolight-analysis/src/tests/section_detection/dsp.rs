use super::*;
use super::{correlation::checkerboard, profile::gaussian_checkerboard_kernel};
use std::sync::Arc;

fn scored_profile() -> Arc<Profile> {
    Arc::new(Profile {
        features: (0..120)
            .map(|i| {
                let mut values = [0.0; FEATURE_COUNT];
                values[0] = if i / 20 % 2 == 0 { 2.0 } else { -2.0 };
                values
            })
            .collect(),
        levels_db: (0..120)
            .map(|i| if i / 20 % 2 == 0 { -20.0 } else { -10.0 })
            .collect(),
        sonara_boundaries: Some(vec![10.0, 30.0, 50.0]),
        duration: 60.0,
        step_seconds: STEP_SECONDS,
    })
}

#[test]
fn retained_scores_match_standalone_selection_for_every_algorithm() {
    let profile = scored_profile();
    let cancel = AtomicBool::new(false);
    for algorithm in Algorithm::ALL {
        for (context_seconds, groups) in [(2.0, 2), (3.0, 3)] {
            let settings = Settings {
                algorithm,
                context_seconds,
                groups,
                minimum_seconds: 120.0,
                ..Default::default()
            };
            let scores = Scores::new(profile.clone(), settings, &cancel).unwrap();
            for (sensitivity, minimum_seconds) in [(0.0, 120.0), (50.0, 8.0), (100.0, 1.0)] {
                let edit = Settings {
                    sensitivity,
                    minimum_seconds,
                    ..settings
                };
                assert!(scores.matches(&profile, edit).unwrap());
                assert_eq!(
                    scores.derive(edit, &cancel).unwrap(),
                    profile.derive(edit, &cancel).unwrap()
                );
            }
            assert!(
                !scores
                    .derive(
                        Settings {
                            sensitivity: 100.0,
                            minimum_seconds: 1.0,
                            ..settings
                        },
                        &cancel
                    )
                    .unwrap()
                    .is_empty()
            );
            assert!(
                scores
                    .derive(settings, &AtomicBool::new(true))
                    .unwrap_err()
                    .contains("cancelled")
            );
        }
    }
}

#[test]
fn score_keys_use_effective_parameters_and_retain_the_exact_profile() {
    let mut profile = scored_profile();
    let settings = Settings {
        context_seconds: 2.0,
        ..Default::default()
    };
    let scores = Scores::new(profile.clone(), settings, &AtomicBool::new(false)).unwrap();
    assert!(
        scores
            .matches(
                &profile,
                Settings {
                    context_seconds: 2.1,
                    groups: 12,
                    ..settings
                }
            )
            .unwrap()
    );
    assert!(
        !scores
            .matches(
                &profile,
                Settings {
                    context_seconds: 2.5,
                    ..settings
                }
            )
            .unwrap()
    );
    assert!(
        !scores
            .matches(
                &profile,
                Settings {
                    algorithm: Algorithm::Energy,
                    ..settings
                }
            )
            .unwrap()
    );
    assert!(
        scores
            .matches(
                &profile,
                Settings {
                    context_seconds: f32::NAN,
                    ..settings
                }
            )
            .is_err()
    );
    assert!(Arc::get_mut(&mut profile).is_none());
    Arc::make_mut(&mut profile).features[0][0] = 1.0;
    assert!(!scores.matches(&profile, settings).unwrap());
    let spectral = Scores::new(
        profile.clone(),
        Settings {
            algorithm: Algorithm::Spectral,
            groups: 2,
            ..settings
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(
        !spectral
            .matches(
                &profile,
                Settings {
                    algorithm: Algorithm::Spectral,
                    groups: 3,
                    ..settings
                }
            )
            .unwrap()
    );
}

#[test]
fn timbre_absolute_floor_stays_in_selection_and_flat_energy_stays_empty() {
    let mut profile = (*scored_profile()).clone();
    for frame in &mut profile.features {
        frame[0] *= 0.01;
    }
    let profile = Arc::new(profile);
    let cancel = AtomicBool::new(false);
    let strict = Settings {
        sensitivity: 0.0,
        context_seconds: 2.0,
        minimum_seconds: 1.0,
        ..Default::default()
    };
    let scores = Scores::new(profile.clone(), strict, &cancel).unwrap();
    assert!(scores.derive(strict, &cancel).unwrap().is_empty());
    let sensitive = Settings {
        sensitivity: 100.0,
        ..strict
    };
    let selected = scores.derive(sensitive, &cancel).unwrap();
    assert!(!selected.is_empty());
    assert_eq!(selected, profile.derive(sensitive, &cancel).unwrap());
    let mut flat = (*profile).clone();
    flat.levels_db.fill(-20.0);
    let settings = Settings {
        algorithm: Algorithm::Energy,
        ..sensitive
    };
    let scores = Scores::new(Arc::new(flat), settings, &cancel).unwrap();
    assert!(scores.derive(settings, &cancel).unwrap().is_empty());
}

#[test]
fn audit_sonara_cached_boundaries_are_validated() {
    let mut profile = Profile {
        features: vec![[0.0; FEATURE_COUNT]; 80],
        levels_db: vec![-20.0; 80],
        sonara_boundaries: None,
        duration: 40.0,
        step_seconds: 0.5,
    };
    let settings = Settings {
        algorithm: Algorithm::Sonara,
        ..Default::default()
    };
    for boundaries in [
        vec![f64::NAN],
        vec![-1.0],
        vec![40.0],
        vec![0.0],
        vec![16.0, 8.0],
        vec![8.0, 8.0],
        vec![1.0],
        vec![8.0, 10.0],
    ] {
        profile.sonara_boundaries = Some(boundaries);
        assert!(profile.derive(settings, &AtomicBool::new(false)).is_err());
    }
    profile.sonara_boundaries = Some(vec![8.0, 16.0, 32.0]);
    assert_eq!(
        profile.derive(settings, &AtomicBool::new(false)).unwrap(),
        vec![8.0, 16.0, 32.0]
    );
}

fn audio_profile(rate: u32, seconds: f64, channels: u16, sample: impl Fn(f64) -> f32) -> Profile {
    let cancel = AtomicBool::new(false);
    let mut stream = Stream::new(rate, channels).unwrap();
    let mut chunk = Vec::with_capacity(2048);
    for i in 0..(seconds * f64::from(rate)) as usize {
        let value = sample(i as f64 / f64::from(rate));
        for channel in 0..channels {
            chunk.push(if channel % 2 == 0 { value } else { -value });
        }
        if chunk.len() >= 2048 {
            stream.push(&chunk, &cancel).unwrap();
            chunk.clear();
        }
    }
    stream.push(&chunk, &cancel).unwrap();
    stream.finish(&cancel).unwrap()
}

fn tone(time: f64, frequency: f64) -> f32 {
    (std::f64::consts::TAU * frequency * time).sin() as f32
}

fn boundaries(profile: &Profile) -> Vec<f64> {
    profile
        .derive(Settings::default(), &AtomicBool::new(false))
        .unwrap()
}

#[test]
fn settings_and_stream_inputs_are_validated() {
    assert_eq!(
        Settings::default().validate().unwrap(),
        Settings {
            sensitivity: 50.0,
            minimum_seconds: 8.0,
            context_seconds: 8.0,
            ..Settings::default()
        }
    );
    for settings in [
        Settings {
            sensitivity: f32::NAN,
            ..Settings::default()
        },
        Settings {
            sensitivity: 101.0,
            ..Settings::default()
        },
        Settings {
            minimum_seconds: 0.0,
            ..Settings::default()
        },
        Settings {
            minimum_seconds: 121.0,
            ..Settings::default()
        },
        Settings {
            context_seconds: f32::INFINITY,
            ..Settings::default()
        },
        Settings {
            context_seconds: 31.0,
            ..Settings::default()
        },
    ] {
        assert!(settings.validate().is_err());
    }
    for (rate, channels) in [(7999, 1), (384001, 1), (44100, 0), (44100, 3)] {
        assert!(Stream::new(rate, channels).is_err());
    }
    let cancel = AtomicBool::new(false);
    assert!(
        Stream::new(8000, 1)
            .unwrap()
            .push(&[f32::NAN], &cancel)
            .is_err()
    );
    let mut incomplete = Stream::new(8000, 2).unwrap();
    incomplete.push(&[0.0], &cancel).unwrap();
    assert!(incomplete.finish(&cancel).is_err());
}

#[test]
fn cancellation_stops_push_finish_and_derive() {
    let cancel = AtomicBool::new(true);
    assert!(
        Stream::new(8000, 1)
            .unwrap()
            .push(&[0.0; 4096], &cancel)
            .is_err()
    );
    assert!(Stream::new(8000, 1).unwrap().finish(&cancel).is_err());
    let profile = Profile {
        levels_db: vec![-20.0; 80],
        sonara_boundaries: None,
        features: vec![[0.0; FEATURE_COUNT]; 80],
        duration: 40.0,
        step_seconds: STEP_SECONDS,
    };
    assert!(profile.derive(Settings::default(), &cancel).is_err());
}

#[test]
fn silence_constant_tone_and_repeating_progression_do_not_invent_sections() {
    for profile in [
        audio_profile(8000, 40.0, 1, |_| 0.0),
        audio_profile(8000, 40.0, 1, |t| 0.3 * tone(t, 261.626)),
        audio_profile(8000, 120.0, 1, |t| {
            0.3 * tone(
                t,
                [261.626, 349.228, 391.995, 440.0][t.floor() as usize % 4],
            )
        }),
    ] {
        assert!(
            boundaries(&profile).is_empty(),
            "{:?}",
            boundaries(&profile)
        );
    }
}

#[test]
fn equal_level_timbre_harmony_and_level_changes_are_found() {
    for kind in 0..3 {
        let profile = audio_profile(22050, 120.0, 1, |t| {
            let alternate = (t / 24.0).floor() as usize % 2 == 1;
            match kind {
                0 => {
                    0.2 * (tone(t, 130.813)
                        + 0.7 * tone(t, if alternate { 1046.504 } else { 261.626 }))
                }
                1 => {
                    let frequencies = if alternate {
                        [293.665, 369.994, 440.0]
                    } else {
                        [261.626, 329.628, 391.995]
                    };
                    frequencies.into_iter().map(|f| tone(t, f)).sum::<f32>() * 0.15
                }
                _ => {
                    [261.626, 329.628, 391.995]
                        .into_iter()
                        .map(|f| tone(t, f))
                        .sum::<f32>()
                        * if alternate { 0.2 } else { 0.04 }
                }
            }
        });
        let found = boundaries(&profile);
        assert_eq!(found.len(), 4, "kind={kind}, found={found:?}");
        assert!(
            found
                .iter()
                .zip([24.0, 48.0, 72.0, 96.0])
                .all(|(found, expected)| (found - expected).abs() <= 0.5),
            "kind={kind}, found={found:?}"
        );
    }
}

#[test]
fn opposite_phase_stereo_matches_mono_without_cancellation() {
    let sample = |t: f64| 0.3 * tone(t, if t < 20.0 { 261.626 } else { 440.0 });
    let mono = audio_profile(8000, 40.0, 1, sample);
    let stereo = audio_profile(8000, 40.0, 2, sample);
    assert_eq!(mono.features, stereo.features);
    assert_eq!(boundaries(&mono), boundaries(&stereo));
    let found = boundaries(&stereo);
    assert_eq!(found.len(), 1);
    assert!((found[0] - 20.0).abs() <= STEP_SECONDS);
}

#[test]
fn native_rates_preserve_controlled_timbre_boundaries() {
    for rate in [44100, 48000] {
        let profile = audio_profile(rate, 60.0, 1, |t| {
            0.2 * (tone(t, 130.813) + 0.7 * tone(t, if t < 30.0 { 261.626 } else { 1046.504 }))
        });
        let found = boundaries(&profile);
        assert_eq!(found.len(), 1, "rate={rate}, found={found:?}");
        assert!(
            (found[0] - 30.0).abs() <= STEP_SECONDS,
            "rate={rate}, found={found:?}"
        );
    }
}

#[test]
fn sensitivity_and_context_change_real_descriptor_suggestions() {
    let features: Vec<_> = (0..80)
        .map(|i| {
            let mut frame = [0.0; FEATURE_COUNT];
            frame[0] = if i < 40 { 0.05 } else { -0.05 };
            frame
        })
        .collect();
    let profile = Profile {
        levels_db: vec![-20.0; features.len()],
        sonara_boundaries: None,
        features,
        duration: 40.0,
        step_seconds: STEP_SECONDS,
    };
    let cancel = AtomicBool::new(false);
    assert!(
        profile
            .derive(
                Settings {
                    sensitivity: 0.0,
                    ..Settings::default()
                },
                &cancel
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        profile
            .derive(
                Settings {
                    sensitivity: 100.0,
                    ..Settings::default()
                },
                &cancel
            )
            .unwrap()
            .len(),
        1
    );
    assert!(
        profile
            .derive(
                Settings {
                    sensitivity: 100.0,
                    context_seconds: 30.0,
                    ..Settings::default()
                },
                &cancel
            )
            .unwrap()
            .is_empty()
    );
}

#[test]
fn cancellation_is_observed_during_descriptor_and_audio_work() {
    let cancel = AtomicBool::new(false);
    let profile = Profile {
        levels_db: vec![-20.0; 200000],
        sonara_boundaries: None,
        features: vec![[0.5; FEATURE_COUNT]; 200000],
        duration: 100000.0,
        step_seconds: STEP_SECONDS,
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1));
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(
            profile
                .derive(Settings::default(), &cancel)
                .unwrap_err()
                .contains("cancelled")
        );
    });
    cancel.store(false, Ordering::Relaxed);
    let mut stream = Stream::new(8000, 1).unwrap();
    let samples = vec![0.5; 1000000];
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1));
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(
            stream
                .push(&samples, &cancel)
                .unwrap_err()
                .contains("cancelled")
        );
    });
}

#[test]
fn arbitrary_interleaved_chunks_produce_the_same_descriptors() {
    let cancel = AtomicBool::new(false);
    let samples: Vec<_> = (0..8017)
        .flat_map(|i| {
            let value = tone(i as f64 / 8000.0, 440.0);
            [value, -value]
        })
        .collect();
    let mut whole = Stream::new(8000, 2).unwrap();
    whole.push(&samples, &cancel).unwrap();
    let mut chunked = Stream::new(8000, 2).unwrap();
    for chunk in samples.chunks(333) {
        chunked.push(chunk, &cancel).unwrap();
    }
    let whole = whole.finish(&cancel).unwrap();
    let chunked = chunked.finish(&cancel).unwrap();
    assert_eq!(whole.features, chunked.features);
    assert_eq!(whole.duration, 1.002125);
}

#[test]
fn retained_audio_is_fixed_and_descriptors_grow_at_two_per_second() {
    let cancel = AtomicBool::new(false);
    let mut stream = Stream::new(8000, 1).unwrap();
    let storage = stream.stft.rings.iter().map(Vec::len).sum::<usize>()
        + stream.stft.buffer.len()
        + stream.stft.scratch.len()
        + stream.powers.len();
    for _ in 0..120 {
        stream.push(&[0.0; 8000], &cancel).unwrap();
    }
    assert_eq!(
        storage,
        stream.stft.rings.iter().map(Vec::len).sum::<usize>()
            + stream.stft.buffer.len()
            + stream.stft.scratch.len()
            + stream.powers.len()
    );
    assert!(stream.features.len() <= 240);
    let profile = stream.finish(&cancel).unwrap();
    assert_eq!(profile.features.len(), 240);
}

#[test]
fn empty_short_tails_and_supported_rate_extremes_remain_finite() {
    let cancel = AtomicBool::new(false);
    assert!(
        Stream::new(8000, 1)
            .unwrap()
            .finish(&cancel)
            .unwrap()
            .features
            .is_empty()
    );
    for rate in [8000, 22050, 44101, 384000] {
        let mut stream = Stream::new(rate, 1).unwrap();
        stream.push(&[f32::MAX], &cancel).unwrap();
        let profile = stream.finish(&cancel).unwrap();
        assert_eq!(profile.features.len(), 1);
        assert!(
            profile
                .features
                .iter()
                .flatten()
                .all(|value| value.is_finite())
        );
        assert!(boundaries(&profile).is_empty());
    }
    let profile = audio_profile(8000, 10.000125, 1, |t| 0.2 * tone(t, 440.0));
    assert_eq!(profile.features.len(), 21);
    assert!(
        profile
            .features
            .iter()
            .flatten()
            .all(|value| value.is_finite())
    );
}

#[test]
fn descriptor_validation_rejects_invalid_values_and_timing() {
    let mut profile = Profile {
        levels_db: vec![-20.0; 80],
        sonara_boundaries: None,
        features: vec![[0.0; FEATURE_COUNT]; 80],
        duration: 40.0,
        step_seconds: STEP_SECONDS,
    };
    profile.features[42][3] = f32::INFINITY;
    assert!(
        profile
            .derive(Settings::default(), &AtomicBool::new(false))
            .is_err()
    );
    profile.features[42][3] = 0.0;
    profile.step_seconds = 0.0;
    assert!(
        profile
            .derive(Settings::default(), &AtomicBool::new(false))
            .is_err()
    );
}

#[test]
fn minimum_section_length_applies_to_edges_and_adjacent_boundaries() {
    let features: Vec<_> = (0..120)
        .map(|i| {
            let mut feature = [0.0; FEATURE_COUNT];
            feature[0] = if (i / 20) % 2 == 0 { 2.0 } else { -2.0 };
            feature
        })
        .collect();
    let profile = Profile {
        levels_db: vec![-20.0; features.len()],
        sonara_boundaries: None,
        features,
        duration: 60.0,
        step_seconds: STEP_SECONDS,
    };
    let found = profile
        .derive(
            Settings {
                minimum_seconds: 18.0,
                context_seconds: 2.0,
                sensitivity: 100.0,
                ..Settings::default()
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(!found.is_empty());
    assert!(found.iter().all(|time| *time >= 18.0 && *time <= 42.0));
    assert!(found.windows(2).all(|pair| pair[1] - pair[0] >= 18.0));
}

#[test]
fn weighted_feature_score_equals_dense_checkerboard_convolution() {
    let features: Vec<_> = (0..21)
        .map(|i| std::array::from_fn(|j| ((i * 7 + j * 3) as f32 * 0.17).sin()))
        .collect();
    let kernel = gaussian_checkerboard_kernel(4);
    let linear = checkerboard(&features, &kernel, &AtomicBool::new(false)).unwrap();
    for i in 4..features.len() - 4 {
        let mut dense = 0.0;
        for a in 0..kernel.len() {
            for b in 0..kernel.len() {
                let similarity: f64 = features[i + a - 4]
                    .iter()
                    .zip(&features[i + b - 4])
                    .map(|(a, b)| f64::from(*a) * f64::from(*b))
                    .sum();
                dense += kernel[a] * kernel[b] * similarity;
            }
        }
        assert!(
            (linear[i] - dense).abs() < 1e-12,
            "{} != {dense}",
            linear[i]
        );
    }
}

#[test]
fn energy_sections_detect_level_changes_and_ignore_unchanged_tones() {
    let settings = Settings {
        algorithm: Algorithm::Energy,
        context_seconds: 4.0,
        sensitivity: 75.0,
        ..Settings::default()
    };
    let cancel = AtomicBool::new(false);
    let steady = audio_profile(8000, 40.0, 2, |t| 0.2 * tone(t, 440.0));
    assert!(steady.derive(settings, &cancel).unwrap().is_empty());
    let changing = audio_profile(8000, 40.0, 2, |t| {
        (if t < 20.0 { 0.1 } else { 0.8 }) * tone(t, 440.0)
    });
    let found = changing.derive(settings, &cancel).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((found[0] - 20.0).abs() <= 0.5, "{found:?}");
    assert_eq!(changing.levels_db.len(), changing.features.len());
}
