use crate::{
    event_detection as events,
    event_detection::{ChangeSettings, DetectorKind, DetectorSettings, EventKind},
    job_progress::JobProgress,
    signal_curve::SignalCurve,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
fn settings(window: f32, spacing: f32) -> DetectorSettings {
    DetectorSettings::Changes(ChangeSettings {
        window_seconds: window,
        spacing_seconds: spacing,
        ..Default::default()
    })
}
fn run(values: &[f32], step: f64, window: f32, spacing: f32) -> events::DetectedEvents {
    events::dsp::detect(
        &SignalCurve::new(values.to_vec(), step, values.len() as f64 * step).unwrap(),
        settings(window, spacing),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap()
}
#[test]
fn energy_changes_dsp_steps_and_plateaus() {
    let output = run(&[0.4, 0.4, 0.8, 0.8, 0.4, 0.4], 1.0, 1.0, 0.25);
    assert_eq!(output.times(), vec![2.0, 4.0]);
    assert_eq!(
        output.kinds(),
        vec![EventKind::EnergyRise, EventKind::EnergyFall]
    );
    let plateau = run(&[0.375, 0.375, 0.625, 0.875, 0.875], 1.0, 1.0, 0.25);
    assert_eq!(plateau.times(), vec![2.0]);
    let ramp: Vec<_> = (0..100).map(|i| 0.4 + i as f32 * 0.001).collect();
    assert!(run(&ramp, 0.1, 1.0, 0.25).times().is_empty());
}
#[test]
fn energy_changes_dsp_plateau_followed_by_stronger_contrast_is_not_a_peak() {
    for (values, kind) in [
        ([0.375, 0.5, 0.625, 0.875, 0.875], EventKind::EnergyRise),
        ([0.875, 0.75, 0.625, 0.375, 0.375], EventKind::EnergyFall),
    ] {
        let output = run(&values, 1.0, 1.0, 0.25);
        assert_eq!(output.times(), vec![3.0]);
        assert_eq!(output.kinds(), vec![kind]);
    }
}
#[test]
fn energy_changes_dsp_labels_settings_and_colors() {
    let config = ChangeSettings::default();
    assert_eq!(
        (
            config.sensitivity,
            config.window_seconds,
            config.spacing_seconds
        ),
        (50.0, 1.0, 2.0)
    );
    let settings = DetectorSettings::Changes(config);
    assert_eq!(settings.kind(), DetectorKind::Changes);
    assert_eq!(
        serde_json::from_str::<DetectorSettings>(&serde_json::to_string(&settings).unwrap())
            .unwrap(),
        settings
    );
    for (kind, label, color) in [
        (EventKind::EnergyRise, "Energy rise", 0xe6bf70),
        (EventKind::EnergyFall, "Energy fall", 0xd88aa0),
        (EventKind::LowEnergyStart, "Low energy start", 0x9b9ba8),
        (EventKind::LowEnergyEnd, "Low energy end", 0x8ed7bf),
    ] {
        assert_eq!(kind.name(), label);
        assert_eq!(kind.color(0), color);
    }
    assert_eq!(EventKind::Peak.color(0x123456), 0x123456);
}
#[test]
fn energy_changes_dsp_low_energy_hysteresis_and_dwell() {
    let values = [vec![0.8; 20], vec![0.1; 20], vec![0.8; 20]].concat();
    let output = run(&values, 0.1, 0.5, 0.25);
    assert_eq!(output.times(), vec![2.0, 4.0]);
    assert_eq!(
        output.kinds(),
        vec![EventKind::LowEnergyStart, EventKind::LowEnergyEnd]
    );
    let chatter = [vec![0.8; 20], vec![0.1; 8], vec![0.22; 8], vec![0.8; 20]].concat();
    let output = run(&chatter, 0.1, 0.5, 0.25);
    assert_eq!(output.times(), vec![2.0, 3.6]);
    assert_eq!(
        output.kinds(),
        vec![EventKind::LowEnergyStart, EventKind::LowEnergyEnd]
    );
    let short = [vec![0.8; 20], vec![0.1; 2], vec![0.8; 20]].concat();
    assert!(
        !run(&short, 0.1, 0.5, 0.25)
            .kinds()
            .contains(&EventKind::LowEnergyStart)
    );
}

#[test]
fn energy_changes_dsp_low_threshold_matches_the_sorted_positive_percentile() {
    for len in 1..=25 {
        for probe in [0.0, 5e-7, 0.1, 0.125, 0.15, 0.175, 0.2, 0.225] {
            let mut values = vec![probe];
            values.extend((1..len).map(|i| 0.4 + (i * 7 % 6) as f32 * 0.1));
            values.extend([0.0, 5e-7]);
            let mut positive: Vec<_> = values.iter().copied().filter(|v| *v > 1e-6).collect();
            positive.sort_unstable_by(f32::total_cmp);
            let expected = !positive.is_empty() && probe < positive[positive.len() * 9 / 10] * 0.25;
            let output = run(&values, 1.0, 0.5, 0.25);
            let starts_low = output
                .times()
                .iter()
                .zip(output.kinds())
                .any(|(&time, &kind)| time == 0.0 && kind == EventKind::LowEnergyStart);
            assert_eq!(starts_low, expected, "values={values:?}");
        }
    }
}

#[test]
fn energy_changes_dsp_quiet_tails_and_unfinished_intervals() {
    let values = [vec![0.0; 200], vec![0.8; 20], vec![0.0; 500]].concat();
    let output = run(&values, 0.1, 0.5, 0.25);
    assert_eq!(output.times(), vec![0.0, 20.0, 22.0]);
    assert_eq!(
        output.kinds(),
        vec![
            EventKind::LowEnergyStart,
            EventKind::LowEnergyEnd,
            EventKind::LowEnergyStart
        ]
    );
    let exit_too_short = [vec![0.8; 20], vec![0.1; 20], vec![0.8; 2]].concat();
    let output = run(&exit_too_short, 0.1, 0.5, 0.25);
    assert_eq!(output.times(), vec![2.0]);
}
#[test]
fn energy_changes_dsp_strongest_spacing() {
    let values = [
        vec![0.4; 20],
        vec![0.8; 20],
        vec![0.4; 20],
        vec![0.95; 20],
        vec![0.4; 20],
    ]
    .concat();
    let output = run(&values, 0.1, 0.5, 3.0);
    assert_eq!(output.times(), vec![2.0, 6.0]);
    let output = run(&[0.4, 0.4, 0.8, 0.8, 0.4, 0.4], 1.0, 1.0, 3.0);
    assert_eq!(output.times(), vec![2.0]);
}
#[test]
fn energy_changes_dsp_empty_constant_and_invalid() {
    for values in [vec![], vec![0.0; 100], vec![0.5; 100], vec![0.8]] {
        assert!(run(&values, 0.1, 1.0, 0.25).times().is_empty());
    }
    for config in [
        ChangeSettings {
            sensitivity: f32::NAN,
            ..Default::default()
        },
        ChangeSettings {
            sensitivity: 101.0,
            ..Default::default()
        },
        ChangeSettings {
            window_seconds: 0.01,
            ..Default::default()
        },
        ChangeSettings {
            spacing_seconds: 31.0,
            ..Default::default()
        },
    ] {
        assert!(DetectorSettings::Changes(config).validate().is_err());
    }
    for values in [vec![f32::NAN], vec![1.01], vec![-0.1]] {
        assert!(SignalCurve::new(values, 0.1, 1.0).is_err());
    }
    assert!(SignalCurve::new(vec![0.8; 10], 0.0, 1.0).is_err());
}
#[test]
fn energy_changes_dsp_fractional_window_and_partial_bin() {
    let curve = SignalCurve::new(vec![0.6, 0.6, 0.6, 0.2, 0.9], 0.25, 1.125).unwrap();
    let derive = |c: &SignalCurve| {
        events::dsp::detect(
            c,
            settings(0.375, 0.25),
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap()
    };
    // At .75: preceding mean .6; following duration-weighted mean (.2*.25+.9*.125)/.375.
    assert_eq!(derive(&curve).times(), vec![0.75]);
    let mut extended = curve.values().to_vec();
    extended.extend(vec![1.0; 100]);
    let curve = SignalCurve::new(extended, 0.25, 1.125).unwrap();
    assert_eq!(derive(&curve).times(), vec![0.75]);
    let curve = SignalCurve::new(curve.values().to_vec(), 0.25, 0.5).unwrap();
    assert!(derive(&curve).times().is_empty());
}
#[test]
fn energy_changes_dsp_many_low_intervals_cancel_and_progress() {
    let values: Vec<_> = (0..100_000)
        .map(|i| if i / 20 % 2 == 0 { 0.8 } else { 0.1 })
        .collect();
    let curve = Arc::new(SignalCurve::new(values, 0.05, 5000.0).unwrap());
    let progress = JobProgress::default();
    let output = events::dsp::detect(
        &curve,
        settings(0.5, 0.25),
        &AtomicBool::new(false),
        &progress,
    )
    .unwrap();
    assert_eq!(output.times().len(), 4999);
    assert_eq!(progress.percent(), Some(100.0));
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = JobProgress::default();
    let watch = progress.clone();
    let token = cancel.clone();
    let worker = std::thread::spawn(move || {
        events::dsp::detect(&curve, settings(0.5, 0.25), &token, &progress)
    });
    while watch.percent().is_none_or(|p| p == 0.0) {
        std::thread::yield_now();
    }
    assert!(watch.percent().unwrap().is_finite());
    cancel.store(true, Ordering::Relaxed);
    assert!(worker.join().unwrap().unwrap_err().contains("cancelled"));
}
