use crate::{
    eq::spectrum::{Analyzer, Preset, Resolution, Settings, SpectrumReading},
    window::WindowFunction,
};
use std::time::Duration;
const N: usize = 8192;

#[test]
fn eq_spectrum_weak_flat_top_bin_matches_direct_dft() {
    let n = Resolution::Detailed.samples();
    let window: Vec<_> = (0..n)
        .map(|i| {
            WindowFunction::FlatTop.coefficient(std::f64::consts::TAU * i as f64 / n as f64) as f32
        })
        .collect();
    let frames: Vec<_> = (0..n)
        .map(|i| {
            let t = i as f64 / 48000.0;
            let sine = |hz: f64| (std::f64::consts::TAU * hz * t).sin() as f32;
            let value = (0.3 * sine(73.1) + 0.15 * sine(997.3) + 0.05 * sine(13371.7)) * 32.0;
            [value, -value]
        })
        .collect();
    let samples: Vec<_> = frames
        .iter()
        .zip(&window)
        .map(|(frame, weight)| f64::from(frame[0] * weight))
        .collect();
    let norm = f64::from(2.0 / window.iter().sum::<f32>());
    let mut analyzer = Analyzer::new(48000);
    analyzer.configure(Settings {
        resolution: Resolution::Detailed,
        window: WindowFunction::FlatTop,
        smoothing_millioctaves: 0,
        ..Settings::default()
    });
    analyzer.push_frames(&frames, 7, true);
    let reading = analyzer.reading(Duration::ZERO).unwrap();
    let index = 1007;
    let hz = reading.frequencies_hz[index];
    // Literal DFT of the exact windowed f32 input. Reduce the integer phase
    // modulo N before converting to f64 to avoid large-angle trig error.
    let power = |bin: usize| {
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (i, &value) in samples.iter().enumerate() {
            let phase = std::f64::consts::TAU * ((bin * i) % n) as f64 / n as f64;
            let (sin, cos) = phase.sin_cos();
            real += value * cos;
            imaginary -= value * sin;
        }
        (real * real + imaginary * imaginary) * norm * norm
    };
    let at = hz * n as f32 / 48000.0;
    let lo = at.floor() as usize;
    let interpolated = power(lo) + (power(lo + 1) - power(lo)) * f64::from(at - lo as f32);
    let left = (reading.frequencies_hz[index - 1] * hz).sqrt();
    let right = (hz * reading.frequencies_hz[index + 1]).sqrt();
    let start = (left * n as f32 / 48000.0).ceil() as usize;
    let end = (right * n as f32 / 48000.0).floor() as usize;
    let expected = 10.0
        * (start..=end)
            .map(power)
            .fold(interpolated, f64::max)
            .log10();
    assert!(
        (f64::from(reading.bins_dbfs[index]) - expected).abs() < 0.01,
        "weak bin at {hz} Hz: measured {}, direct DFT {expected}",
        reading.bins_dbfs[index]
    );
}

#[test]
fn audit_extreme_finite_pcm_does_not_poison_spectrum() {
    for amp in [1e18, f32::MAX / 2.0] {
        let mut analyzer = Analyzer::new(48000);
        analyzer.push_frames(&tone(48000, amp), 1, true);
        let reading = analyzer.reading(Duration::from_millis(34)).unwrap();
        assert!(reading.bins_dbfs.iter().all(|v| v.is_finite()));
        analyzer.push_frames(&tone(48000, 0.5), 1, true);
        let reading = analyzer.reading(Duration::from_secs(30)).unwrap();
        let peak = reading.bins_dbfs.iter().copied().fold(-140.0, f32::max);
        assert!((peak - 20.0 * 0.5_f32.log10()).abs() < 0.2, "{amp}: {peak}");
    }
}

#[test]
fn eq_spectrum_full_f32_range_is_finite_at_maximum_resolution() {
    let n = Resolution::Maximum.samples();
    for window in [
        WindowFunction::Hann,
        WindowFunction::Hamming,
        WindowFunction::Blackman,
        WindowFunction::Rectangular,
        WindowFunction::BlackmanHarris,
        WindowFunction::FlatTop,
    ] {
        let settings = Settings {
            resolution: Resolution::Maximum,
            window,
            smoothing_millioctaves: 0,
            ..Settings::default()
        };
        let quiet = vec![[0.5, -0.5]; n];
        let mut reference = Analyzer::new(48000);
        reference.configure(settings);
        reference.push_frames(&quiet, 1, true);
        let expected = reference.reading(Duration::ZERO).unwrap();
        let expected_peak = expected.bins_dbfs.iter().copied().fold(-140.0, f32::max);
        let mut analyzer = Analyzer::new(48000);
        analyzer.configure(settings);
        analyzer.push_frames(&vec![[f32::MAX, -f32::MAX]; n], 1, true);
        let reading = analyzer.reading(Duration::ZERO).unwrap();
        assert!(reading.bins_dbfs.iter().all(|v| v.is_finite()));
        let peak = reading.bins_dbfs.iter().copied().fold(-140.0, f32::max);
        assert!(
            (peak - expected_peak - 20.0 * (f32::MAX.log10() - 0.5_f32.log10())).abs() < 0.02,
            "{window:?}: {peak}"
        );
        analyzer.push_frames(&quiet, 1, true);
        let recovered = analyzer.reading(Duration::from_secs(30)).unwrap();
        assert_eq!(recovered.bins_dbfs, expected.bins_dbfs, "{window:?}");
    }
}

fn transient_response_ms(rate: u32, settings: Settings) -> u32 {
    let n = settings.resolution.samples();
    let signal = |start, count| {
        (start..start + count)
            .map(|i| {
                let v = 0.5 * (std::f32::consts::TAU * 1000.0 * i as f32 / rate as f32).sin();
                [v, -v]
            })
            .collect::<Vec<_>>()
    };
    let mut steady = Analyzer::new(rate);
    steady.configure(settings);
    steady.push_frames(&signal(0, n), 1, true);
    let reference = steady
        .reading(Duration::from_millis(20))
        .unwrap()
        .bins_dbfs
        .iter()
        .copied()
        .fold(-90.0, f32::max);
    let mut analyzer = Analyzer::new(rate);
    analyzer.configure(settings);
    analyzer.push_frames(&vec![[0.0; 2]; n], 1, true);
    analyzer.reading(Duration::from_millis(20));
    let step = rate as usize / 100;
    for tick in 1..=100 {
        analyzer.push_frames(&signal((tick - 1) * step, step), 1, true);
        let reading = analyzer.reading(Duration::from_millis(10)).unwrap();
        if reading.bins_dbfs.iter().copied().fold(-90.0, f32::max) >= reference - 3.0 {
            return tick as u32 * 10;
        }
    }
    panic!("Transient never reached half power");
}

#[test]
fn eq_spectrum_default_tracks_transients_within_ninety_ms() {
    for rate in [44100, 48000, 96000] {
        let response = transient_response_ms(rate, Settings::default());
        println!(
            "SPECTRUM_TRANSIENT rate={rate} samples={} half_power_ms={response}",
            Settings::default().resolution.samples()
        );
        assert!(response <= 90, "{rate} Hz response took {response} ms");
    }
}

#[test]
fn eq_spectrum_presets_offer_measured_response_tradeoffs() {
    for rate in [44100, 48000, 96000] {
        let responses = [Preset::Responsive, Preset::Balanced, Preset::Detailed].map(|preset| {
            let mut settings = Settings::default();
            preset.apply(&mut settings);
            let response = transient_response_ms(rate, settings);
            println!("SPECTRUM_PRESET rate={rate} preset={preset:?} half_power_ms={response}");
            response
        });
        assert!(
            responses[0] <= 60 && responses[0] < responses[1] && responses[1] < responses[2],
            "{rate}: {responses:?}"
        );
    }
}
fn tone(_rate: u32, amp: f32) -> Vec<[f32; 2]> {
    (0..N)
        .map(|i| {
            let value = amp * (std::f32::consts::TAU * 128.0 * i as f32 / N as f32).sin();
            [value, -value]
        })
        .collect()
}
#[test]
fn eq_spectrum_calibration_and_antiphase() {
    for rate in [44100, 48000, 96000] {
        for amp in [1.0, 0.5] {
            let mut analyzer = Analyzer::new(rate);
            analyzer.push_frames(&tone(rate, amp), 7, true);
            let reading = analyzer.reading(Duration::from_millis(34)).unwrap();
            assert_eq!(reading.generation, 7);
            assert_eq!(reading.sample_rate, rate);
            assert!(reading.bins_dbfs.len() > 256 && reading.bins_dbfs.len() <= 1024);
            assert_eq!(reading.bins_dbfs.len(), reading.frequencies_hz.len());
            let (index, peak) = reading
                .bins_dbfs
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            assert!(
                (*peak - 20.0 * amp.log10()).abs() < 0.2,
                "{rate}, {amp}: {peak}"
            );
            let hz = rate as f32 * 128.0 / N as f32;
            assert!((reading.frequencies_hz[index] / hz - 1.0).abs() < 0.06);
        }
    }
}

#[test]
fn eq_spectrum_single_channel_keeps_stereo_power_calibration_at_every_resolution() {
    for resolution in [
        Resolution::Short,
        Resolution::Fast,
        Resolution::Balanced,
        Resolution::Detailed,
        Resolution::Maximum,
    ] {
        for window in [
            WindowFunction::Hann,
            WindowFunction::Hamming,
            WindowFunction::Blackman,
            WindowFunction::Rectangular,
            WindowFunction::BlackmanHarris,
            WindowFunction::FlatTop,
        ] {
            let mut analyzer = Analyzer::new(48000);
            analyzer.configure(Settings {
                resolution,
                window,
                smoothing_millioctaves: 0,
                ..Settings::default()
            });
            let samples: Vec<_> = (0..resolution.samples())
                .map(|i| {
                    [
                        0.5 * (std::f64::consts::TAU * i as f64 / 8.0).sin() as f32,
                        0.0,
                    ]
                })
                .collect();
            analyzer.push_frames(&samples, 7, true);
            let reading = analyzer.reading(Duration::ZERO).unwrap();
            let peak = reading.bins_dbfs.iter().copied().fold(-140.0, f32::max);
            // Half of the two-channel power: 20 log10(0.5 / sqrt(2)).
            assert!(
                (peak + 9.0309).abs() < 0.02,
                "{resolution:?}/{window:?}: {peak}"
            );
        }
    }
}

#[test]
fn eq_spectrum_nyquist_is_not_doubled_when_resolution_changes() {
    let mut analyzer = Analyzer::new(8000);
    for resolution in [
        Resolution::Maximum,
        Resolution::Short,
        Resolution::Detailed,
        Resolution::Fast,
        Resolution::Balanced,
    ] {
        analyzer.configure(Settings {
            resolution,
            window: WindowFunction::Rectangular,
            smoothing_millioctaves: 0,
            ..Settings::default()
        });
        let samples: Vec<_> = (0..resolution.samples())
            .map(|i| [if i % 2 == 0 { 0.5 } else { -0.5 }; 2])
            .collect();
        analyzer.push_frames(&samples, 1, true);
        let reading = analyzer.reading(Duration::from_millis(20)).unwrap();
        assert_eq!(reading.frequencies_hz.last(), Some(&4000.0));
        assert!((reading.bins_dbfs.last().unwrap() + 6.0206).abs() < 0.001);
    }
}

#[test]
fn eq_spectrum_windows_preserve_tone_calibration() {
    for window in [
        WindowFunction::Hann,
        WindowFunction::Hamming,
        WindowFunction::Blackman,
        WindowFunction::Rectangular,
        WindowFunction::BlackmanHarris,
        WindowFunction::FlatTop,
    ] {
        for rate in [44100, 48000, 96000] {
            for amp in [1.0, 0.5] {
                let mut analyzer = Analyzer::new(rate);
                analyzer.configure(Settings {
                    window,
                    ..Settings::default()
                });
                analyzer.push_frames(&tone(rate, amp), 1, true);
                let reading = analyzer.reading(Duration::from_millis(34)).unwrap();
                let peak = reading.bins_dbfs.iter().copied().fold(-90.0, f32::max);
                assert!(
                    (peak - 20.0 * amp.log10()).abs() < 0.2,
                    "{window:?}, {rate}, {amp}: {peak}"
                );
            }
        }
    }
}

#[test]
fn eq_spectrum_window_changes_remeasure_existing_audio_without_old_ballistics() {
    let mut analyzer = Analyzer::new(48000);
    let samples: Vec<_> = (0..N)
        .map(|i| {
            let value = 0.5 * (std::f32::consts::TAU * 128.5 * i as f32 / N as f32).sin();
            [value, -value]
        })
        .collect();
    analyzer.configure(Settings {
        resolution: Resolution::Balanced,
        window: WindowFunction::Rectangular,
        smoothing_millioctaves: 0,
        release_ms: 2000,
        ..Settings::default()
    });
    analyzer.push_frames(&samples, 1, true);
    let original = analyzer.reading(Duration::from_millis(34)).unwrap();
    let probe = original
        .frequencies_hz
        .iter()
        .position(|hz| *hz >= 1000.0)
        .unwrap();
    assert!(original.bins_dbfs[probe] > -60.0);
    for (window, reduction) in [
        (WindowFunction::Hamming, 10.0),
        (WindowFunction::Hann, 25.0),
        (WindowFunction::Blackman, 25.0),
    ] {
        analyzer.configure(Settings {
            resolution: Resolution::Balanced,
            window,
            smoothing_millioctaves: 0,
            release_ms: 2000,
            ..Settings::default()
        });
        let changed = analyzer.reading(Duration::ZERO).unwrap();
        assert_eq!(changed.generation, original.generation);
        assert_eq!(changed.frequencies_hz, original.frequencies_hz);
        assert!(
            original.bins_dbfs[probe] - changed.bins_dbfs[probe] > reduction,
            "{window:?}: original {}, changed {}",
            original.bins_dbfs[probe],
            changed.bins_dbfs[probe]
        );
    }
}

#[test]
fn eq_spectrum_attack_is_faster_than_release() {
    let mut rising = Analyzer::new(48000);
    rising.push_frames(&tone(48000, 0.5), 1, true);
    rising.reading(Duration::from_millis(34)).unwrap();
    rising.push_frames(&tone(48000, 1.0), 1, true);
    let rise = rising.reading(Duration::from_millis(20)).unwrap();
    let rise = rise.bins_dbfs.iter().copied().fold(-90.0, f32::max);
    assert!(rise > -2.0 && rise < 0.0, "attack peak: {rise}");
    let mut falling = Analyzer::new(48000);
    falling.push_frames(&tone(48000, 1.0), 1, true);
    falling.reading(Duration::from_millis(34)).unwrap();
    falling.push_frames(&tone(48000, 0.5), 1, true);
    let fall = falling.reading(Duration::from_millis(20)).unwrap();
    let fall = fall.bins_dbfs.iter().copied().fold(-90.0, f32::max);
    assert!(fall > -1.0 && fall < 0.0, "release peak: {fall}");
}

#[test]
fn eq_spectrum_resolution_change_retains_display_until_longer_window_is_ready() {
    let mut analyzer = Analyzer::new(48000);
    let samples = tone(48000, 0.5);
    analyzer.push_frames(&samples, 1, true);
    let original = analyzer.reading(Duration::from_millis(34)).unwrap();
    analyzer.configure(Settings {
        resolution: Resolution::Detailed,
        ..Settings::default()
    });
    let warming = analyzer.reading(Duration::from_millis(20)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&original, &warming));
    analyzer.push_frames(&samples, 1, true);
    let detailed = analyzer.reading(Duration::from_millis(20)).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&original, &detailed));
    assert!((detailed.bins_dbfs.iter().copied().fold(-90.0, f32::max) + 6.0206).abs() < 0.2);
    analyzer.push_frames(&[[0.0; 2]; 256], 2, false);
    assert!(analyzer.reading(Duration::from_millis(20)).is_none());
}

#[test]
fn eq_spectrum_frequency_smoothing_preserves_peak_and_fills_adjacent_detail() {
    let make = |smoothing_millioctaves| {
        let mut analyzer = Analyzer::new(48000);
        analyzer.configure(Settings {
            smoothing_millioctaves,
            ..Settings::default()
        });
        analyzer.push_frames(&tone(48000, 0.5), 1, true);
        analyzer.reading(Duration::from_millis(34)).unwrap()
    };
    let sharp = make(0);
    let smooth = make(150);
    let peak = |s: &crate::eq::spectrum::SpectrumReading| {
        s.bins_dbfs.iter().copied().fold(-90.0, f32::max)
    };
    assert!((peak(&sharp) - peak(&smooth)).abs() < 0.01);
    let area = |s: &crate::eq::spectrum::SpectrumReading| {
        s.bins_dbfs.iter().filter(|db| **db > -30.0).count()
    };
    assert!(area(&smooth) > area(&sharp));
}
#[test]
fn eq_spectrum_cadence_reset_and_smoothing() {
    let mut analyzer = Analyzer::new(48000);
    analyzer.push_frames(&tone(48000, 1.0), 1, true);
    let first = analyzer.reading(Duration::from_millis(34)).unwrap();
    let early = analyzer.reading(Duration::from_millis(10)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &early));
    analyzer.push_frames(&tone(48000, 0.5), 1, true);
    let smooth = analyzer.reading(Duration::from_millis(24)).unwrap();
    let peak = smooth.bins_dbfs.iter().copied().fold(-90.0, f32::max);
    assert!(peak < 0.0 && peak > -6.0);
    analyzer.push_frames(&[[0.0; 2]; 256], 2, true);
    assert!(analyzer.reading(Duration::from_millis(34)).is_none());
    analyzer.push_frames(&tone(48000, 1.0), 2, true);
    assert_eq!(
        analyzer
            .reading(Duration::from_millis(34))
            .unwrap()
            .generation,
        2
    );
    analyzer.push_frames(&[[0.0; 2]; 256], 2, false);
    assert!(analyzer.reading(Duration::from_millis(34)).is_none());
}

#[test]
fn eq_spectrum_default_cadence_keeps_sixty_hz_under_sixteen_ms_polling() {
    let mut analyzer = Analyzer::new(48000);
    let samples = tone(48000, 1.0);
    analyzer.push_frames(&samples, 1, true);
    let mut previous = analyzer.reading(Duration::from_millis(34)).unwrap();
    let mut updates = 0;
    for _ in 0..60 {
        analyzer.push_frames(&samples[..256], 1, true);
        let reading = analyzer.reading(Duration::from_millis(16)).unwrap();
        updates += usize::from(!std::sync::Arc::ptr_eq(&previous, &reading));
        previous = reading;
    }
    assert!(
        (54..=58).contains(&updates),
        "fresh curves in 960 ms: {updates}"
    );
}

#[test]
fn eq_spectrum_retains_real_signal_below_old_ninety_db_floor() {
    let mut analyzer = Analyzer::new(48000);
    analyzer.configure(Settings {
        resolution: Resolution::Balanced,
        ..Settings::default()
    });
    analyzer.push_frames(&tone(48000, 0.00001), 1, true);
    let s = analyzer.reading(Duration::from_millis(20)).unwrap();
    let peak = s.bins_dbfs.iter().copied().fold(-140.0, f32::max);
    assert!((peak + 100.0).abs() < 0.5, "peak={peak}");
}

#[test]
fn eq_spectrum_bass_measurements_are_continuous_without_extra_time_window() {
    for rate in [44100, 48000, 96000] {
        let mut analyzer = Analyzer::new(rate);
        analyzer.configure(Settings {
            smoothing_millioctaves: 0,
            ..Settings::default()
        });
        let samples: Vec<_> = (0..4096)
            .map(|i| {
                let x = 0.5 * (std::f32::consts::TAU * 73.0 * i as f32 / rate as f32).sin();
                [x, -x]
            })
            .collect();
        analyzer.push_frames(&samples, 1, true);
        let reading = analyzer
            .reading(Duration::ZERO)
            .expect("same 4096-sample window");
        let bass: Vec<_> = reading
            .frequencies_hz
            .iter()
            .zip(&reading.bins_dbfs)
            .filter(|(hz, db)| **hz > 40.0 && **hz < 100.0 && **db > -90.0)
            .map(|(_, db)| *db)
            .collect();
        let repeated = bass
            .windows(2)
            .filter(|w| (w[0] - w[1]).abs() < 1e-5)
            .count();
        assert!(
            repeated < bass.len() / 8,
            "{rate}: {repeated}/{} repeated bass positions",
            bass.len()
        );
        assert!(bass.iter().all(|db| db.is_finite() && *db <= 0.0));
    }
}

#[test]
fn eq_spectrum_flat_top_reduces_off_bin_tone_amplitude_error() {
    let samples: Vec<_> = (0..4096)
        .map(|i| {
            let x = 0.5 * (std::f32::consts::TAU * 64.5 * i as f32 / 4096.0).sin();
            [x, -x]
        })
        .collect();
    let error = |window| {
        let mut analyzer = Analyzer::new(48000);
        analyzer.configure(Settings {
            window,
            smoothing_millioctaves: 0,
            ..Settings::default()
        });
        analyzer.push_frames(&samples, 1, true);
        let reading = analyzer.reading(Duration::ZERO).unwrap();
        (reading.bins_dbfs.iter().copied().fold(-140.0, f32::max) - 20.0 * 0.5f32.log10()).abs()
    };
    assert!(error(WindowFunction::Hann) > 1.0);
    assert!(error(WindowFunction::FlatTop) < 0.05);
}

#[test]
fn fade_moves_replacement_bins_without_copying_discarded_originals() {
    let reading = SpectrumReading {
        generation: 7,
        sample_rate: 48000,
        frequencies_hz: (0..1024).map(|i| 20.0 + i as f32).collect(),
        bins_dbfs: vec![-20.0; 1024],
    };
    let mut faded = None;
    let operations = crate::allocation_counter::measure(|| {
        faded = reading.faded(std::hint::black_box(0.016));
    });
    assert!(
        operations <= 3,
        "{operations} allocation operations; replacement bins, frequency snapshot and Arc only"
    );
    let faded = faded.unwrap();
    assert_eq!((faded.generation, faded.sample_rate), (7, 48000));
    assert_eq!(faded.frequencies_hz, reading.frequencies_hz);
    assert!(
        faded
            .bins_dbfs
            .iter()
            .all(|db| (*db + 21.92).abs() < 0.00001)
    );
    assert_eq!(reading.bins_dbfs, vec![-20.0; 1024]);
    assert!(reading.faded(2.0).is_none());
}
