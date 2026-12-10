use super::*;
fn p(seconds: f64, value: f64) -> Point {
    Point { seconds, value }
}
#[test]
fn diagnostics_chart_new_samples_and_peaks_are_visible_immediately() {
    let mut motion = Motion::default();
    let at = Instant::now();
    motion.update(vec![p(0.0, 2.0), p(1.0, 4.0)], false, at);
    motion.update(vec![p(0.0, 2.0), p(1.0, 4.0), p(2.0, 8.0)], false, at);
    let start = motion.positions(at);
    assert_eq!(start[2].0, 1.0);
    assert!(
        (0.0..=1.0).contains(&start[2].1),
        "New peaks must not wait for the value range to grow"
    );
    assert_eq!(motion.nearest(1.0, at), Some(2));
    assert!(!motion.animating(at + TRANSITION));
    motion.update(
        vec![p(1.0, 4.0), p(2.0, 8.0), p(3.0, 1.0)],
        false,
        at + TRANSITION,
    );
    assert_eq!(motion.positions(at + TRANSITION)[0].0, 0.0);
}
#[test]
fn diagnostics_chart_rapid_targets_continue_from_the_visible_curve_and_pause_freezes_it() {
    let mut m = Motion::default();
    let at = Instant::now();
    m.update(vec![p(0.0, 1.0), p(1.0, 50.0)], false, at);
    m.update(vec![p(2.0, 1.0), p(3.0, 8.0)], false, at);
    let now = at + TRANSITION / 3;
    let before = m.displayed_range(now);
    m.update(vec![p(4.0, 1.0), p(5.0, 5.0)], false, now);
    assert_eq!(before[2..], m.displayed_range(now)[2..]);
    m.pause(true, now);
    let frozen = m.positions(now);
    assert_eq!(frozen, m.positions(now + Duration::from_secs(2)));
    m.pause(false, now + Duration::from_secs(2));
    assert_eq!(frozen, m.positions(now + Duration::from_secs(2)));
}
#[test]
fn diagnostics_chart_dense_batches_preserve_values_without_hiding_new_data() {
    let mut m = Motion::default();
    let at = Instant::now();
    let mut data = vec![p(0.0, 2.0), p(1.0, 4.0)];
    m.update(data.clone(), false, at);
    let previous = m.displayed_range(at);
    data.extend((1..=15).map(|i| {
        p(
            1.0 + f64::from(i) / 60.0,
            if i % 2 == 0 { 2.0 } else { 4.0 },
        )
    }));
    m.update(data.clone(), false, at);
    for (point, pose) in data.iter().zip(m.positions(at)).skip(2) {
        assert!((0.0..=1.0).contains(&pose.0));
        assert_eq!(
            pose.1,
            1.0 - (point.value - previous[2]) / (previous[3] - previous[2])
        );
    }
    let current = m.displayed_range(at);
    assert_eq!(
        current[1], 1.25,
        "Time includes the newest measurement immediately"
    );
    assert!(
        m.nearest(1.0, at) == Some(16),
        "The newest measurement is available on hover immediately"
    );
    assert!(m.positions(at + TRANSITION).iter().all(|p| p.0 <= 1.0));
}
#[test]
fn diagnostics_chart_ranges_and_geometry_are_finite_and_use_real_time_spacing() {
    let mut m = Motion::default();
    let at = Instant::now();
    m.update(vec![p(0.0, 0.0), p(1.0, 0.0), p(10.0, 0.0)], false, at);
    assert_eq!(m.positions(at)[1].0, 0.1);
    assert!(
        m.positions(at)
            .iter()
            .all(|(x, y)| x.is_finite() && y.is_finite())
    );
    assert_eq!(m.nearest(0.12, at), Some(1));
    m.update(vec![p(1.0, 0.02), p(2.0, 0.039)], false, at + TRANSITION);
    let sub_ms_range = m.displayed_range(at + TRANSITION * 2);
    assert!(sub_ms_range[3] >= 0.039 && sub_ms_range[3] < 0.1);
    m.update(vec![p(2.0, 152.0)], true, at + TRANSITION);
    assert!(m.displayed_range(at + TRANSITION * 2)[3] > m.displayed_range(at + TRANSITION * 2)[2]);
}
