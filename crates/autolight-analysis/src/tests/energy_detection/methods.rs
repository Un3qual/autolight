use super::extract::Stream;
use super::*;
use crate::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use ebur128::{EbuR128, Mode};

#[test]
#[ignore = "paired release Energy preparation probe"]
fn energy_preparation_timing() {
    use crate::signal_descriptors::BalanceConfig;
    use std::hash::{DefaultHasher, Hash, Hasher};

    for bins in [4_000, 72_000] {
        let powers = (0..bins)
            .map(|i| 0.01 + (i % 237) as f64 / 200.0)
            .collect::<Vec<_>>();
        let p = Profile::from_data(Arc::new(Measurements {
            band_powers: powers.iter().map(|p| [*p, p * 0.4, p * 0.2]).collect(),
            momentary_lufs: vec![-30.0; bins],
            features: vec![[0.0; FEATURE_COUNT]; bins],
            positive_flux: powers.iter().map(|p| *p as f32).collect(),
            rhythmic_floor: OnceLock::new(),
            powers,
            duration: bins as f64 * STEP_SECONDS - 0.029,
            step_seconds: STEP_SECONDS,
        }));
        let cancel = AtomicBool::new(false);
        let balance = || {
            p.balance(
                BalanceConfig {
                    smoothing_seconds: 0.45,
                    ..Default::default()
                },
                &cancel,
            )
            .unwrap()
        };
        let floor = || p.fork().rhythmic_floor(&cancel).unwrap();
        let result = balance();
        let mut digest = DefaultHasher::new();
        result
            .values()
            .iter()
            .for_each(|v| v.to_bits().hash(&mut digest));
        let floor_bits = floor().to_bits();
        let start = std::time::Instant::now();
        for _ in 0..60 {
            std::hint::black_box(balance());
        }
        eprintln!(
            "ENERGY_PROBE balance-{bins} ns={} hash={:016x}",
            start.elapsed().as_nanos() / 60,
            digest.finish()
        );
        let start = std::time::Instant::now();
        for _ in 0..600 {
            std::hint::black_box(floor());
        }
        eprintln!(
            "ENERGY_PROBE floor-{bins} ns={} hash={floor_bits:016x}",
            start.elapsed().as_nanos() / 600
        );
    }
}

#[test]
fn energy_rejects_more_than_stereo() {
    assert!(Stream::new(48000, 3).is_err());
}

fn samples(seconds: f64, frequency: f64, level: f32, channels: usize) -> Vec<f32> {
    (0..(seconds * 8000.0).round() as usize)
        .flat_map(|i| {
            let value =
                level * (std::f64::consts::TAU * frequency * i as f64 / 8000.0).sin() as f32;
            (0..channels).map(move |c| if c % 2 == 0 { value } else { -value })
        })
        .collect()
}

fn profile(audio: &[f32], channels: u16) -> Profile {
    let cancel = AtomicBool::new(false);
    let mut stream = Stream::new(8000, channels).unwrap();
    for chunk in audio.chunks(333) {
        stream.push(chunk, &cancel).unwrap();
    }
    stream.finish(&cancel).unwrap()
}

fn config(method: Method) -> Config {
    Config {
        method,
        smoothing_seconds: 0.05,
        ..Config::default()
    }
}

fn curve(p: &Profile, settings: Config) -> SignalCurve {
    p.derive(settings, None, &AtomicBool::new(false)).unwrap()
}

#[test]
fn rms_uses_channel_power_and_preserves_physical_level() {
    let p = profile(&samples(1.002125, 1000.0, 0.5, 2), 2);
    assert_eq!(p.data.powers.len(), 21);
    assert!((p.data.powers[10] - 0.125).abs() < 1e-6);
    assert!((p.data.duration - 1.002125).abs() < 1e-9);
    assert!((curve(&p, config(Method::Rms)).values()[10] - 0.849485).abs() < 1e-5);
}

#[test]
fn lufs_matches_a_native_meter_and_does_not_cancel_opposing_stereo() {
    let audio = samples(2.0, 1000.0, 0.1, 2);
    let p = profile(&audio, 2);
    let mut reference = EbuR128::new(2, 8000, Mode::M).unwrap();
    reference.add_frames_f32(&audio).unwrap();
    assert!(
        (f64::from(*p.data.momentary_lufs.last().unwrap())
            - reference.loudness_momentary().unwrap())
        .abs()
            < 1e-4
    );
    let mono = profile(&samples(2.0, 1000.0, 0.1, 1), 1);
    assert!((p.data.momentary_lufs[30] - mono.data.momentary_lufs[30] - 3.0103).abs() < 0.01);
}

#[test]
fn multiband_separates_low_mid_high_and_weights() {
    for (frequency, band, index) in [
        (100.0, Band::Low, 0),
        (1000.0, Band::Mid, 1),
        (3000.0, Band::High, 2),
    ] {
        let p = profile(&samples(1.0, frequency, 0.5, 1), 1);
        assert!(
            p.data.band_powers[10][index] > 0.12,
            "{frequency}: {:?}",
            p.data.band_powers[10]
        );
        assert!(
            p.data.band_powers[10]
                .iter()
                .enumerate()
                .all(|(i, p)| i == index || *p < 0.001)
        );
        let selected = curve(
            &p,
            Config {
                band,
                ..config(Method::Multiband)
            },
        );
        let weighted = curve(
            &p,
            Config {
                band: Band::Weighted,
                band_weights: std::array::from_fn(|i| if i == index { 1.0 } else { 0.0 }),
                ..config(Method::Multiband)
            },
        );
        assert_eq!(selected.values(), weighted.values());
    }
}

#[test]
fn envelope_has_independent_attack_and_release() {
    let mut audio = samples(1.0, 1000.0, 0.01, 1);
    audio.extend(samples(1.0, 1000.0, 0.5, 1));
    audio.extend(samples(1.0, 1000.0, 0.01, 1));
    let p = profile(&audio, 1);
    let fast = curve(
        &p,
        Config {
            attack_seconds: 0.01,
            release_seconds: 0.05,
            ..config(Method::Envelope)
        },
    );
    let slow = curve(
        &p,
        Config {
            attack_seconds: 0.5,
            release_seconds: 1.0,
            ..config(Method::Envelope)
        },
    );
    assert!(fast.values()[20] > slow.values()[20] + 0.1);
    assert!(slow.values()[42] > fast.values()[42] + 0.1);
}

#[test]
fn rhythmic_activity_marks_attacks_but_not_a_steady_tone() {
    let steady = profile(&samples(8.0, 1000.0, 0.2, 1), 1);
    let mut audio = Vec::new();
    for _ in 0..16 {
        audio.extend(samples(0.05, 1000.0, 0.5, 1));
        audio.extend(vec![0.0; 3600]);
    }
    let attacks = curve(&profile(&audio, 1), config(Method::RhythmicActivity));
    assert!(attacks.values().iter().filter(|v| **v > 0.2).count() >= 14);
    assert!(
        curve(&steady, config(Method::RhythmicActivity))
            .values()
            .iter()
            .all(|v| *v < 0.05)
    );
}

#[test]
fn rhythmic_activity_floor_matches_the_sorted_upper_median() {
    for flux in [
        vec![],
        vec![0.2],
        vec![0.0, 0.4],
        vec![0.7, 0.1, 0.1],
        vec![0.9, 0.0, 0.4, 0.1],
        vec![0.1, 0.8, 0.1, 0.0, 0.1, 0.8],
        vec![-0.0, 0.0, 0.4, 0.0],
    ] {
        let mut sorted = flux.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let floor = f64::from(sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)) * 2.0 + 0.005;
        let expected: Vec<_> = flux
            .iter()
            .map(|v| {
                let value = (f64::from(*v) - floor).max(0.0);
                (value / (value + 0.1)) as f32
            })
            .collect();
        let p = Profile::from_data(Arc::new(Measurements {
            powers: vec![0.0; flux.len()],
            band_powers: vec![[0.0; 3]; flux.len()],
            momentary_lufs: vec![-120.0; flux.len()],
            features: vec![[0.0; FEATURE_COUNT]; flux.len()],
            duration: flux.len() as f64,
            step_seconds: 1.0,
            positive_flux: flux,
            rhythmic_floor: OnceLock::new(),
        }));
        let actual = curve(
            &p,
            Config {
                smoothing_seconds: 1.0,
                aggregation_seconds: 1.0,
                ..config(Method::RhythmicActivity)
            },
        );
        assert_eq!(actual.values().len(), expected.len());
        assert!(
            actual
                .values()
                .iter()
                .zip(&expected)
                .all(|(a, b)| (a - b).abs() < 1e-6),
            "flux={:?}, actual={:?}, expected={expected:?}",
            p.data.positive_flux,
            actual.values(),
        );
    }
}

#[test]
fn structural_contrast_marks_timbre_change_without_marking_a_constant_tone() {
    let mut audio = samples(5.0, 100.0, 0.2, 1);
    audio.extend(samples(5.0, 3000.0, 0.2, 1));
    let settings = Config {
        novelty_seconds: 1.0,
        ..config(Method::StructuralNovelty)
    };
    let changed = curve(&profile(&audio, 1), settings);
    assert!(changed.values()[100] > 0.2, "{}", changed.values()[100]);
    assert!(changed.values()[..60].iter().all(|v| *v < 0.05));
    assert!(
        curve(&profile(&samples(10.0, 100.0, 0.2, 1), 1), settings)
            .values()
            .iter()
            .all(|v| *v < 0.05)
    );
    assert!(settings.description().contains("Local spectral contrast"));
}

#[test]
fn all_methods_keep_silence_and_tiny_noise_near_zero_and_finite() {
    let mut state = 42_u32;
    let noise: Vec<_> = (0..80000)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state as f64 / u32::MAX as f64) * 2.0 - 1.0) as f32 * 1e-7
        })
        .collect();
    for p in [profile(&vec![0.0; 80000], 1), profile(&noise, 1)] {
        for method in Method::ALL {
            let c = curve(&p, config(method));
            assert_eq!(c.values().len(), 200);
            assert!(
                c.values()
                    .iter()
                    .all(|v| v.is_finite() && (0.0..0.01).contains(v)),
                "{}",
                method.name()
            );
        }
    }
}

#[test]
fn beat_and_bar_aggregation_require_a_grid_and_follow_its_phase() {
    let mut audio = samples(0.25, 1000.0, 0.5, 1);
    audio.extend(samples(1.75, 1000.0, 0.1, 1));
    let p = profile(&audio, 1);
    let settings = Config {
        aggregation: Aggregation::Beat,
        ..config(Method::Rms)
    };
    assert!(
        p.derive(settings, None, &AtomicBool::new(false))
            .unwrap_err()
            .contains("beat grid")
    );
    let grid = BeatGrid {
        bpm: 120.0,
        first_beat: 0.25,
    };
    let beat = p
        .derive(settings, Some(grid), &AtomicBool::new(false))
        .unwrap();
    assert!((beat.values()[0] - beat.values()[4]).abs() < 1e-6);
    assert!(beat.values()[4] > beat.values()[5] + 0.1);
    let bar = p
        .derive(
            Config {
                aggregation: Aggregation::Bar,
                ..settings
            },
            Some(grid),
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(bar.values()[5..].windows(2).all(|w| w[0] == w[1]));
    assert!(
        p.derive(
            settings,
            Some(BeatGrid {
                bpm: f64::NAN,
                first_beat: 0.0
            }),
            &AtomicBool::new(false)
        )
        .is_err()
    );
}

#[test]
fn smoothing_and_time_aggregation_weight_a_partial_final_window() {
    let mut audio = samples(1.0, 1000.0, 0.01, 1);
    audio.push(1.0);
    let p = profile(&audio, 1);
    let c = curve(
        &p,
        Config {
            smoothing_seconds: 1.0,
            aggregation_seconds: 1.1,
            ..config(Method::Rms)
        },
    );
    assert_eq!(c.values().len(), 21);
    assert!(c.values().iter().all(|v| *v < 0.45), "{:?}", c.values());
}

#[test]
fn configuration_and_cancellation_fail_cleanly() {
    let p = profile(&samples(1.0, 1000.0, 0.2, 1), 1);
    for bad in [
        Config {
            smoothing_seconds: f32::NAN,
            ..Config::default()
        },
        Config {
            band_weights: [0.0; 3],
            ..Config::default()
        },
        Config {
            attack_seconds: 0.0,
            ..Config::default()
        },
        Config {
            aggregation_seconds: -1.0,
            ..Config::default()
        },
    ] {
        assert!(bad.validate().is_err());
        assert!(p.derive(bad, None, &AtomicBool::new(false)).is_err());
    }
    assert!(
        p.derive(Config::default(), None, &AtomicBool::new(true))
            .unwrap_err()
            .contains("cancelled")
    );
    assert!(
        curve(&profile(&vec![f32::MAX; 8000], 1), config(Method::Rms))
            .values()
            .iter()
            .all(|v| *v == 1.0)
    );
}

#[test]
fn analysis_uses_snapshot_and_rejects_pcm_changes_and_cancellation() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let write = || {
        let mut writer = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels: 2,
                sample_rate: 8000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for sample in samples(1.0, 1000.0, 0.1, 2) {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
    };
    write();
    let source = autolight_audio::audio_import::load_audio(
        file.path(),
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert!(
        analyze(
            &source,
            &AtomicBool::new(true),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
    assert!(
        analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .is_ok()
    );
    std::fs::write(source.audio_path(), b"changed PCM").unwrap();
    assert!(
        analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("changed")
    );
}

#[test]
fn lufs_calibrates_a_one_kilohertz_stereo_sine_at_48_khz() {
    let mut stream = Stream::new(48000, 2).unwrap();
    let audio: Vec<_> = (0..96000)
        .flat_map(|i| {
            let v = (std::f64::consts::TAU * 1000.0 * i as f64 / 48000.0).sin() as f32 * 0.1;
            [v, -v]
        })
        .collect();
    stream.push(&audio, &AtomicBool::new(false)).unwrap();
    let p = stream.finish(&AtomicBool::new(false)).unwrap();
    assert!(
        (p.data.momentary_lufs[30] + 20.0).abs() < 0.1,
        "{}",
        p.data.momentary_lufs[30]
    );
}

#[test]
fn arbitrary_chunks_preserve_every_cached_feature_and_opposing_stereo_bands() {
    let audio = samples(1.002125, 100.0, 0.2, 2);
    let p = profile(&audio, 2);
    let mut stream = Stream::new(8000, 2).unwrap();
    stream.push(&audio, &AtomicBool::new(false)).unwrap();
    let whole = stream.finish(&AtomicBool::new(false)).unwrap();
    assert_eq!(p.data.powers, whole.data.powers);
    assert_eq!(p.data.band_powers, whole.data.band_powers);
    assert_eq!(p.data.momentary_lufs, whole.data.momentary_lufs);
    assert_eq!(p.data.positive_flux, whole.data.positive_flux);
    let mono = profile(&samples(1.002125, 100.0, 0.2, 1), 1);
    assert!(
        p.data
            .band_powers
            .iter()
            .zip(&mono.data.band_powers)
            .all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-10))
    );
}

#[test]
fn stationary_broadband_noise_is_not_turned_into_strong_activity_or_contrast() {
    let mut state = 7_u32;
    let audio: Vec<_> = (0..160000)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state as f64 / u32::MAX as f64) * 2.0 - 1.0) as f32 * 0.5
        })
        .collect();
    let p = profile(&audio, 1);
    for method in [Method::RhythmicActivity, Method::StructuralNovelty] {
        let c = curve(
            &p,
            Config {
                method,
                ..Config::default()
            },
        );
        let mean = c.values().iter().sum::<f32>() / c.values().len() as f32;
        assert!(mean < 0.05, "{}: {mean}", method.name());
        assert!(c.values().iter().all(|v| *v < 0.3), "{}", method.name());
    }
}

#[test]
fn every_method_handles_short_audio_and_extreme_finite_samples() {
    for audio in [vec![0.5], vec![f32::MAX; 8000]] {
        let p = profile(&audio, 1);
        for method in Method::ALL {
            let c = curve(&p, config(method));
            assert_eq!(c.values().len(), audio.len().div_ceil(400));
            assert!(
                c.values()
                    .iter()
                    .all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                "{}",
                method.name()
            );
        }
    }
}

#[test]
fn a_single_frame_tail_keeps_its_spectral_power() {
    let p = profile(&[0.5], 1);
    assert!((p.data.band_powers[0].iter().sum::<f64>() - 0.25).abs() < 1e-9);
}

#[test]
fn a_single_frame_tail_does_not_receive_a_full_contrast_windows_weight() {
    let mut audio = samples(10.0, 1000.0, 0.001, 1);
    audio.push(0.5);
    let p = profile(&audio, 1);
    let c = curve(
        &p,
        Config {
            novelty_seconds: 0.25,
            ..config(Method::StructuralNovelty)
        },
    );
    assert!(
        c.values().iter().all(|v| *v < 0.05),
        "{}",
        c.values().iter().copied().fold(0.0_f32, f32::max)
    );
}

#[test]
fn analysis_rejects_the_sixty_minute_limit_before_opening_audio() {
    let mut source = autolight_audio::test_support::source_stub("missing.wav");
    source.sample_rate = 8000;
    source.frames = 8000 * 3601;
    assert!(
        analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("60 minutes")
    );
    source.frames = 0;
    assert!(
        analyze(
            &source,
            &AtomicBool::new(true),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
}

#[test]
fn novelty_reuses_its_raw_buffer_until_the_quantized_window_changes() {
    let mut audio = samples(2.0, 100.0, 0.2, 1);
    audio.extend(samples(2.003125, 2500.0, 0.2, 1));
    let p = profile(&audio, 1);
    let cancel = AtomicBool::new(false);
    let first = p.novelty(0.5, &cancel).unwrap();
    let repeated = p.novelty(0.501, &cancel).unwrap();
    assert_eq!(first, repeated);
    assert_eq!(
        first.as_ptr(),
        repeated.as_ptr(),
        "unchanged FFT-feature preparation was rebuilt"
    );
    let changed = p.novelty(1.0, &cancel).unwrap();
    assert_ne!(first.as_ptr(), changed.as_ptr());
    assert!(p.novelty(0.5, &AtomicBool::new(true)).is_err());
    let newest = p.novelty(1.0, &cancel).unwrap();
    assert_eq!(
        changed.as_ptr(),
        newest.as_ptr(),
        "cancelled requests replaced complete preparation"
    );
}

#[test]
fn rhythmic_floor_is_lazy_shared_with_forks_and_cancel_aware() {
    let p = profile(&samples(1.003125, 500.0, 0.2, 1), 1);
    let fork = p.fork();
    curve(&p, config(Method::Rms));
    assert!(p.data.rhythmic_floor.get().is_none());
    assert!(p.rhythmic_floor(&AtomicBool::new(true)).is_err());
    assert!(fork.data.rhythmic_floor.get().is_none());
    let mut sorted = p.data.positive_flux.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    let expected = f64::from(sorted[sorted.len() / 2]) * 2.0 + 0.005;
    for smoothing in [0.05, 0.2, 0.7] {
        curve(
            &p,
            Config {
                smoothing_seconds: smoothing,
                ..config(Method::RhythmicActivity)
            },
        );
        assert_eq!(fork.data.rhythmic_floor.get(), Some(&expected));
    }
    let replacement = profile(&samples(1.003125, 500.0, 0.1, 1), 1);
    assert!(replacement.data.rhythmic_floor.get().is_none());
    curve(&replacement, config(Method::RhythmicActivity));
    assert!(replacement.data.rhythmic_floor.get().is_some());
}

#[test]
fn frequency_balance_is_relative_power_not_level_and_is_stereo_safe() {
    use crate::signal_descriptors::BalanceBand;
    use crate::signal_descriptors::BalanceConfig;
    let cancel = AtomicBool::new(false);
    let config = BalanceConfig {
        band: BalanceBand::Bass,
        smoothing_seconds: 0.2,
    };
    for channels in [1, 2] {
        let bass = samples(2.0, 100.0, 0.4, channels);
        let mid = samples(2.0, 1000.0, 0.2, channels);
        let mixture: Vec<_> = bass.iter().zip(&mid).map(|(a, b)| a + b).collect();
        let p = profile(&mixture, channels as u16);
        let bass = p.balance(config, &cancel).unwrap();
        let mid = p
            .balance(
                BalanceConfig {
                    band: BalanceBand::Mid,
                    ..config
                },
                &cancel,
            )
            .unwrap();
        let high = p
            .balance(
                BalanceConfig {
                    band: BalanceBand::Treble,
                    ..config
                },
                &cancel,
            )
            .unwrap();
        assert!((bass.value_at(1.0) - 0.8).abs() < 0.005);
        assert!((mid.value_at(1.0) - 0.2).abs() < 0.005);
        assert!((bass.value_at(1.0) + mid.value_at(1.0) + high.value_at(1.0) - 1.0).abs() < 1e-6);
        let quieter: Vec<_> = mixture.iter().map(|v| v * 0.1).collect();
        assert!(
            (profile(&quieter, channels as u16)
                .balance(config, &cancel)
                .unwrap()
                .value_at(1.0)
                - bass.value_at(1.0))
            .abs()
                < 1e-5
        );
    }
    for (frequency, band) in [
        (100.0, BalanceBand::Bass),
        (1000.0, BalanceBand::Mid),
        (3000.0, BalanceBand::Treble),
    ] {
        assert!(
            profile(&samples(1.0, frequency, 0.2, 1), 1)
                .balance(BalanceConfig { band, ..config }, &cancel)
                .unwrap()
                .value_at(0.5)
                > 0.99
        );
    }
    let silent = profile(&vec![0.0; 8025], 1);
    assert!(
        silent
            .balance(config, &cancel)
            .unwrap()
            .values()
            .iter()
            .all(|v| *v == 0.0)
    );
    assert!(silent.balance(config, &AtomicBool::new(true)).is_err());
    assert!(
        silent
            .balance(
                BalanceConfig {
                    smoothing_seconds: f32::NAN,
                    ..config
                },
                &cancel
            )
            .is_err()
    );
}

#[test]
fn frequency_balance_averages_powers_and_weights_the_partial_final_bin() {
    use crate::signal_descriptors::BalanceBand;
    use crate::signal_descriptors::BalanceConfig;
    let mut p = profile(&samples(0.075, 100.0, 0.2, 1), 1);
    Arc::get_mut(&mut p.data).unwrap().band_powers = vec![[1.0, 0.0, 0.0], [0.0, 0.1, 0.0]];
    let curve = p
        .balance(
            BalanceConfig {
                band: BalanceBand::Bass,
                smoothing_seconds: 1.0,
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    let expected = 0.05 / (0.05 + 0.025 * 0.1);
    assert!(
        curve
            .values()
            .iter()
            .all(|v| (f64::from(*v) - expected).abs() < 1e-6)
    );
}

#[test]
fn fork_shares_measurements_without_evicting_another_consumers_preparation() {
    let p = profile(&samples(8.0, 1000.0, 0.2, 1), 1);
    let cancel = AtomicBool::new(false);
    let prepared = p.novelty(1.0, &cancel).unwrap();
    let other = p.fork();
    assert!(std::ptr::eq(p.powers(), other.powers()));
    other.novelty(2.0, &cancel).unwrap();
    assert!(Arc::ptr_eq(&prepared, &p.novelty(1.0, &cancel).unwrap()));
    let settings = config(Method::StructuralNovelty);
    assert_eq!(
        curve(&p, settings).values(),
        curve(&other, settings).values()
    );
    assert!(
        other
            .derive(settings, None, &AtomicBool::new(true))
            .is_err()
    );
}
