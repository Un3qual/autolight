use super::*;
use crate::event_detection::AdaptivePeakSettings as Settings;

#[test]
fn onset_strength_rejects_more_than_stereo() {
    assert!(Stream::new(44100, 3).is_err());
}

#[test]
fn nonfinite_samples_are_rejected_in_each_channel() {
    for channels in [1, 2] {
        for channel in 0..usize::from(channels) {
            for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut stream = Stream::new(44100, channels).unwrap();
                let mut frame = vec![0.0; usize::from(channels)];
                frame[channel] = invalid;
                assert!(stream.push(&frame).is_err());
            }
        }
    }
}

#[test]
fn rejected_push_preserves_previous_audio_and_a_pending_partial_frame() {
    let audio = attacks(44100, 2);
    let mut stream = Stream::new(44100, 2).unwrap();
    let mut control = Stream::new(44100, 2).unwrap();
    stream.push(&audio[..1001]).unwrap();
    control.push(&audio[..1001]).unwrap();
    let mut invalid = vec![0.5; 10001];
    *invalid.last_mut().unwrap() = f32::NAN;
    assert!(stream.push(&invalid).is_err());
    stream.push(&audio[1001..]).unwrap();
    control.push(&audio[1001..]).unwrap();
    let (actual, expected) = (stream.finish().unwrap(), control.finish().unwrap());
    assert_eq!(actual.duration(), expected.duration());
    assert_eq!(actual.step_seconds(), expected.step_seconds());
    assert_eq!(actual.values(), expected.values());
}

#[test]
fn incomplete_final_frame_is_rejected() {
    let mut stream = Stream::new(44100, 2).unwrap();
    stream.push(&[0.1, -0.1, 0.3]).unwrap();
    assert!(stream.finish().is_err());
}

#[test]
fn successive_chunks_can_complete_interleaved_frames() {
    let mut split = Stream::new(44100, 2).unwrap();
    for chunk in [&[0.1][..], &[-0.1, 0.3][..], &[-0.3][..]] {
        split.push(chunk).unwrap();
    }
    let mut whole = Stream::new(44100, 2).unwrap();
    whole.push(&[0.1, -0.1, 0.3, -0.3]).unwrap();
    let (actual, expected) = (split.finish().unwrap(), whole.finish().unwrap());
    assert_eq!(actual.duration(), 2.0 / 44100.0);
    assert_eq!(actual.values(), expected.values());
}

#[test]
fn finite_over_range_audio_keeps_the_existing_clipping_behavior() {
    let curve = |level: f32| {
        let mut stream = Stream::new(44100, 2).unwrap();
        let audio: Vec<_> = (0..10000).flat_map(|_| [level, -level]).collect();
        stream.push(&audio).unwrap();
        stream.finish().unwrap()
    };
    let (actual, expected) = (curve(f32::MAX), curve(1.0));
    assert_eq!(actual.values(), expected.values());
}

fn attacks(rate: u32, channels: u16) -> Vec<f32> {
    let frames = rate as usize * 2;
    (0..frames)
        .flat_map(|i| {
            let t = i as f64 / f64::from(rate);
            let sample = [0.3, 0.8, 1.3, 1.8]
                .iter()
                .map(|start| {
                    let dt = t - start;
                    if (0.0..0.08).contains(&dt) {
                        ((std::f64::consts::TAU * 900.0 * dt).sin() * (-dt * 50.0).exp()) as f32
                    } else {
                        0.0
                    }
                })
                .sum::<f32>();
            (0..channels).map(move |c| if c == 0 { sample } else { -sample })
        })
        .collect()
}
#[test]
fn attacks_survive_opposing_stereo_at_different_rates_and_chunk_boundaries() {
    for rate in [22050, 44100, 48000, 96000] {
        let mut stream = Stream::new(rate, 2).unwrap();
        for block in attacks(rate, 2).chunks(733) {
            stream.push(block).unwrap();
        }
        let curve = stream.finish().unwrap();
        let events = pick(&curve, Settings::default());
        assert_eq!(events.len(), 4, "rate={rate}, events={events:?}");
        for (event, expected) in events.iter().zip([0.3, 0.8, 1.3, 1.8]) {
            assert!((*event - expected).abs() < 0.025, "{event} vs {expected}");
        }
        assert!((curve.duration() - 2.0).abs() < 1e-9);
        assert!(
            curve
                .values()
                .iter()
                .all(|s| s.is_finite() && (0.0..=1.0).contains(s))
        );
    }
}
#[test]
fn silence_has_a_finite_curve_and_no_suggestions() {
    let mut stream = Stream::new(44100, 1).unwrap();
    stream.push(&vec![0.0; 44100]).unwrap();
    let curve = stream.finish().unwrap();
    assert!(!curve.values().is_empty());
    assert!(pick(&curve, Settings::default()).is_empty());
}
#[test]
fn threshold_and_spacing_control_suggestions_without_changing_strength() {
    let curve = Strength::new(vec![0.0, 1.0, 0.0, 0.4, 0.0, 0.8, 0.0], 0.04, 0.28).unwrap();
    let fine = pick(
        &curve,
        Settings {
            sensitivity: 100.0,
            spacing_ms: 20.0,
        },
    );
    let coarse = pick(
        &curve,
        Settings {
            sensitivity: 100.0,
            spacing_ms: 200.0,
        },
    );
    assert_eq!(fine.len(), 3);
    assert_eq!(coarse.len(), 1);
    assert_eq!(coarse[0], 0.04);
    assert!(
        pick(
            &curve,
            Settings {
                sensitivity: 0.0,
                spacing_ms: 20.0
            }
        )
        .len()
            < fine.len()
    );
}

#[test]
fn controlled_onset_timestamps_remain_exact() {
    let curve = Strength::new(vec![0.0, 1.0, 0.0, 0.4, 0.0, 0.8, 0.0], 0.04, 0.28).unwrap();
    for (sensitivity, spacing_ms, expected) in [
        (100.0, 20.0, vec![0.04, 0.12, 0.2]),
        (100.0, 200.0, vec![0.04]),
        (0.0, 20.0, vec![0.04, 0.2]),
    ] {
        assert_eq!(
            pick(&curve, Settings::new(sensitivity, spacing_ms).unwrap()),
            expected
        );
    }
}

#[test]
fn long_curve_drawing_is_pixel_bounded_and_preserves_peaks() {
    let mut values = vec![0.0; 720_000];
    values[400_001] = 1.0;
    let curve = Strength::new(values, 0.005, 3600.0).unwrap();
    let visible: Vec<_> = curve.visible(0.0, 0.25, 900.0).collect();
    assert!(visible.len() <= 1801);
    assert_eq!(visible.iter().map(|(_, v)| *v).fold(0.0_f32, f32::max), 1.0);
    let detail: Vec<_> = curve.visible(2000.0, 300.0, 300.0).collect();
    assert!(detail.len() <= 201);
    assert!(detail.iter().any(|(_, v)| *v == 1.0));
}
#[test]
fn very_short_eof_attack_and_parameter_errors_are_handled() {
    let mut stream = Stream::new(44100, 1).unwrap();
    stream.push(&[0.0, 0.0, 1.0]).unwrap();
    let curve = stream.finish().unwrap();
    assert_eq!(curve.values().len(), 1);
    assert_eq!(pick(&curve, Settings::default()), vec![0.0]);
    for (s, m) in [(f32::NAN, 80.0), (50.0, 0.0), (101.0, 80.0), (50.0, 2001.0)] {
        assert!(Settings::new(s, m).is_err());
    }
    assert!(Stream::new(0, 1).is_err());
    assert!(Stream::new(44100, 0).is_err());
}
#[test]
fn fractional_settings_remain_exact_in_provenance_description() {
    let settings = Settings::new(50.49, 80.4).unwrap();
    assert_eq!(
        settings.description(),
        "Adaptive Peaks · Sensitivity 50.49 · Minimum spacing 80.4 ms"
    );
}

#[test]
fn playback_value_interpolates_base_curve_and_is_zero_outside_audio() {
    let strength = Strength::new(vec![0.0, 1.0, 0.2, 0.0], 0.1, 0.4).unwrap();
    assert_eq!(strength.value_at(0.0), 0.0);
    assert!((strength.value_at(0.05) - 0.5).abs() < 1e-6);
    assert_eq!(strength.value_at(0.1), 1.0);
    assert!((strength.value_at(0.15) - 0.6).abs() < 1e-6);
    assert_eq!(strength.value_at(0.4), 0.0);
    assert_eq!(strength.value_at(-0.1), 0.0);
    assert_eq!(strength.value_at(f64::NAN), 0.0);
}

fn pick(curve: &Strength, settings: Settings) -> Vec<f32> {
    crate::event_detection::dsp::detect(
        curve,
        crate::event_detection::DetectorSettings::AdaptivePeaks(settings),
        &std::sync::atomic::AtomicBool::new(false),
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap()
    .times()
    .to_vec()
}
