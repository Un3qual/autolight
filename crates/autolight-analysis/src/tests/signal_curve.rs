use super::*;

#[test]
fn audit_invalid_view_geometry_returns_no_points() {
    let curve = SignalCurve::new(vec![0.0, 1.0, 0.0], 0.1, 0.3).unwrap();
    for (start, pps, width) in [
        (0.2, 10.0, -1.0),
        (0.0, 0.0, 10.0),
        (f64::NAN, 10.0, 10.0),
        (0.0, 10.0, f64::INFINITY),
    ] {
        assert!(curve.visible(start, pps, width).next().is_none());
    }
}

#[test]
fn curve_rejects_invalid_timing_and_values() {
    for (values, step, duration) in [
        (vec![0.0], 0.0, 1.0),
        (vec![0.0], f64::NAN, 1.0),
        (vec![0.0], 0.1, -1.0),
        (vec![0.0], 0.1, f64::INFINITY),
        (vec![f32::NAN], 0.1, 1.0),
        (vec![1.1], 0.1, 1.0),
        (vec![-0.1], 0.1, 1.0),
    ] {
        assert!(SignalCurve::new(values, step, duration).is_err());
    }
    let tiny = SignalCurve::new(vec![1.0], f64::MIN_POSITIVE, 1.0).unwrap();
    assert_eq!(tiny.value_at(0.5), 0.0);
}

#[test]
fn curve_sample_and_pyramid_views_agree() {
    let curve = SignalCurve::new(vec![0.0, 0.0, 1.0, 0.0], 0.1, 0.4).unwrap();
    assert_eq!(curve.values()[2], curve.value_at(0.2));
    assert!(curve.visible(0.0, 1.0, 1.0).any(|(_, v)| v == 1.0));
}
