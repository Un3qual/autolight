thread_local! { pub(super) static REFLECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
use crate::hpss::{Component, Settings, Width, dsp::process};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn hpss_rejects_more_than_stereo_before_reading_audio() {
    let result = process(
        3,
        4,
        Component::Harmonic,
        Settings::default(),
        &AtomicBool::new(false),
        |_| panic!("unsupported audio must not be read"),
        |_| panic!("unsupported audio must not be emitted"),
    );
    assert!(result.is_err());
}

fn run(
    input: &[f32],
    channels: usize,
    component: Component,
    settings: Settings,
) -> (Vec<f32>, usize) {
    let mut position = 0;
    let mut output = Vec::new();
    let stats = process(
        channels,
        (input.len() / channels) as u64,
        component,
        settings,
        &AtomicBool::new(false),
        |buffer| {
            buffer.copy_from_slice(&input[position..position + buffer.len()]);
            position += buffer.len();
            Ok(())
        },
        |buffer| {
            output.extend_from_slice(buffer);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(position, input.len());
    (output, stats.working_bytes)
}
fn relative_rms(actual: &[f32], expected: &[f32]) -> f64 {
    let error: f64 = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
        .sum();
    let energy: f64 = expected.iter().map(|v| f64::from(*v).powi(2)).sum();
    (error / energy.max(1e-24)).sqrt()
}
fn tone(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| (std::f64::consts::TAU * 440.0 * i as f64 / 44100.0).sin() as f32 * 0.25)
        .collect()
}
#[test]
fn reconstructs_exact_frames_including_padding_and_partial_hops() {
    for length in [1, 17, 503, 512, 2048, 8193] {
        let mut input = tone(length);
        input[0] += 0.6;
        let (h, _) = run(&input, 1, Component::Harmonic, Settings::default());
        let (p, _) = run(&input, 1, Component::Percussive, Settings::default());
        assert_eq!(h.len(), input.len());
        assert_eq!(p.len(), input.len());
        let sum: Vec<_> = h.iter().zip(&p).map(|(a, b)| a + b).collect();
        assert!(relative_rms(&sum, &input) < 1e-5, "length={length}");
    }
}
#[derive(serde::Deserialize)]
struct Reference {
    cases: Vec<Case>,
}
#[derive(serde::Deserialize)]
struct Case {
    input: Vec<f32>,
    harmonic: Vec<f32>,
    percussive: Vec<f32>,
}
#[test]
fn matches_librosa_mono() {
    let reference: Reference =
        serde_json::from_str(include_str!("../fixtures/hpss/reference.json")).unwrap();
    for case in reference.cases {
        for (component, expected) in [
            (Component::Harmonic, case.harmonic),
            (Component::Percussive, case.percussive),
        ] {
            let (actual, _) = run(&case.input, 1, component, Settings::default());
            assert!(
                relative_rms(&actual, &expected) < 1e-4,
                "{component:?}: {}",
                relative_rms(&actual, &expected)
            );
        }
    }
}
#[test]
fn silence_stays_finite_and_zero() {
    for length in [1, 503, 8193] {
        for component in [Component::Harmonic, Component::Percussive] {
            let (output, _) = run(&vec![0.0; length], 1, component, Settings::default());
            assert_eq!(output, vec![0.0; length]);
        }
    }
}
#[test]
fn tone_and_clicks_land_in_the_expected_components() {
    let mut clicks = vec![0.0; 32769];
    clicks[8192] = 0.8;
    clicks[24576] = -0.8;
    let energy = |values: &[f32]| values.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    for (input, primary) in [
        (tone(32769), Component::Harmonic),
        (clicks, Component::Percussive),
    ] {
        let (h, _) = run(&input, 1, Component::Harmonic, Settings::default());
        let (p, _) = run(&input, 1, Component::Percussive, Settings::default());
        let (wanted, other) = if primary == Component::Harmonic {
            (energy(&h), energy(&p))
        } else {
            (energy(&p), energy(&h))
        };
        assert!(wanted > other * 4.0, "{primary:?}: {wanted} vs {other}");
    }
}
#[test]
fn opposing_stereo_channels_preserve_phase_and_reconstruct() {
    let input: Vec<_> = tone(8193).into_iter().flat_map(|v| [v, -v]).collect();
    let (h, _) = run(&input, 2, Component::Harmonic, Settings::default());
    let (p, _) = run(&input, 2, Component::Percussive, Settings::default());
    assert!(h.iter().any(|v| v.abs() > 0.1));
    for frame in h.chunks_exact(2) {
        assert!((frame[0] + frame[1]).abs() < 1e-6);
    }
    let sum: Vec<_> = h.iter().zip(p).map(|(a, b)| a + b).collect();
    assert!(relative_rms(&sum, &input) < 1e-5);
}
#[test]
fn working_buffers_do_not_grow_with_track_duration() {
    let settings = Settings {
        time: Width::Long,
        frequency: Width::Long,
    };
    let (_, short) = run(&tone(32769), 1, Component::Harmonic, settings);
    let (_, long) = run(&tone(131073), 1, Component::Harmonic, settings);
    assert_eq!(short, long);
    assert!(long < 16 * 1024 * 1024);
}
#[test]
fn cancellation_interrupts_a_partial_stream() {
    let token = AtomicBool::new(false);
    let mut calls = 0;
    let result = process(
        1,
        44100,
        Component::Harmonic,
        Settings::default(),
        &token,
        |buffer| {
            buffer.fill(0.1);
            calls += 1;
            if calls == 4 {
                token.store(true, Ordering::Relaxed);
            }
            Ok(())
        },
        |_| Ok(()),
    );
    assert!(result.is_err());
    assert_eq!(calls, 4);
}
#[test]
fn malformed_read_or_output_failure_is_propagated() {
    let token = AtomicBool::new(false);
    assert_eq!(
        process(
            1,
            8193,
            Component::Harmonic,
            Settings::default(),
            &token,
            |_| Err("truncated".into()),
            |_| Ok(())
        )
        .err()
        .unwrap(),
        "truncated"
    );
    assert_eq!(
        process(
            1,
            8193,
            Component::Harmonic,
            Settings::default(),
            &token,
            |b| {
                b.fill(0.1);
                Ok(())
            },
            |_| Err("disk full".into())
        )
        .err()
        .unwrap(),
        "disk full"
    );
    assert!(
        process(
            1,
            8193,
            Component::Harmonic,
            Settings::default(),
            &token,
            |b| {
                b.fill(f32::NAN);
                Ok(())
            },
            |_| Ok(())
        )
        .err()
        .unwrap()
        .contains("nonfinite")
    );
}

#[test]
fn interior_frequency_neighborhoods_do_not_repeat_reflection() {
    REFLECTIONS.with(|n| n.set(0));
    let (output, _) = run(
        &[1.0],
        1,
        Component::Harmonic,
        Settings {
            time: Width::Short,
            frequency: Width::Standard,
        },
    );
    assert!((output[0] - 0.5).abs() < 0.000001);
    let visits = REFLECTIONS.with(|n| n.get());
    assert!(
        visits < 20000,
        "{visits} reflection evaluations for one spectrum"
    );
}
