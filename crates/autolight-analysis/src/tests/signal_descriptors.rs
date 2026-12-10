use super::*;
use std::sync::atomic::AtomicBool;

#[test]
fn density_measures_event_rate_in_seconds_and_marks_fills_and_dropouts() {
    let events: Vec<_> = (0..16)
        .map(|i| i as f32 * 0.5)
        .chain((0..32).map(|i| 8.0 + i as f32 * 0.25))
        .collect();
    let curve = density(
        &events,
        20.0,
        DensityConfig {
            window_seconds: 2.0,
            ceiling: 8.0,
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!((curve.value_at(4.0) - 0.25).abs() < 1e-6);
    assert!((curve.value_at(12.0) - 0.5).abs() < 1e-6);
    assert_eq!(curve.value_at(18.0), 0.0);
    assert_eq!(curve.duration(), 20.0);
}

#[test]
fn density_handles_empty_partial_windows_saturation_and_invalid_inputs() {
    let cancel = AtomicBool::new(false);
    let config = DensityConfig {
        window_seconds: 2.0,
        ceiling: 4.0,
    };
    assert!(
        density(&[], 1.001, config, &cancel)
            .unwrap()
            .values()
            .iter()
            .all(|v| *v == 0.0)
    );
    let curve = density(&[0.0], 0.025, config, &cancel).unwrap();
    assert_eq!(curve.values(), &[1.0]);
    assert_eq!(curve.duration(), 0.025);
    assert!(density(&[f32::NAN], 1.0, config, &cancel).is_err());
    assert!(density(&[0.5, 0.25], 1.0, config, &cancel).is_err());
    assert!(density(&[1.0], 1.0, config, &cancel).is_err());
    assert!(density(&[], f64::INFINITY, config, &cancel).is_err());
    assert!(
        density(
            &[],
            1.0,
            DensityConfig {
                ceiling: 0.0,
                ..config
            },
            &cancel
        )
        .is_err()
    );
    assert!(density(&[], 1.0, config, &AtomicBool::new(true)).is_err());
}

#[test]
fn density_matches_a_direct_window_count_at_edges_and_irregular_times() {
    let events = [0.0, 0.13, 0.5, 0.75, 1.01, 1.09];
    let config = DensityConfig {
        window_seconds: 0.4,
        ceiling: 64.0,
    };
    let duration = 1.101;
    let curve = density(&events, duration, config, &AtomicBool::new(false)).unwrap();
    for (i, value) in curve.values().iter().enumerate() {
        let t = i as f64 * curve.step_seconds();
        let half = f64::from(config.window_seconds) / 2.0;
        let (start, end) = ((t - half).max(0.0), (t + half).min(duration));
        let count = events
            .iter()
            .filter(|e| f64::from(**e) >= start && f64::from(**e) < end)
            .count();
        assert!(
            (f64::from(*value) - count as f64 / (end - start) / f64::from(config.ceiling)).abs()
                < 1e-6
        );
    }
}
