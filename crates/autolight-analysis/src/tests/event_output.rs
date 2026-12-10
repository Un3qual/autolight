use crate::event_detection::{DetectedEvents, EventKind};

#[test]
fn checked_columns_preserve_equal_times_and_empty_capabilities() {
    let output = DetectedEvents::from_columns(
        vec![0.5, 0.5],
        vec![EventKind::Peak; 2],
        None,
        Some(vec![0.25, 0.75]),
    )
    .unwrap();
    assert_eq!(output.times(), &[0.5, 0.5]);
    assert_eq!(output.strengths(), Some(&[0.25, 0.75][..]));
    assert_eq!(DetectedEvents::default().strengths(), None);
    assert_eq!(DetectedEvents::scored_points().strengths(), Some(&[][..]));
    assert_eq!(DetectedEvents::regions().ends(), Some(&[][..]));
}

#[test]
fn checked_columns_reject_misaligned_and_invalid_rows() {
    let cases = [
        (vec![0.5], vec![], None, None),
        (vec![0.5], vec![EventKind::Peak], None, Some(vec![])),
        (vec![0.5], vec![EventKind::Peak], Some(vec![]), None),
        (
            vec![0.5],
            vec![EventKind::Peak],
            Some(vec![1.0]),
            Some(vec![0.5]),
        ),
        (vec![f32::NAN], vec![EventKind::Peak], None, None),
        (vec![-0.5], vec![EventKind::Peak], None, None),
        (vec![0.5, 0.25], vec![EventKind::Peak; 2], None, None),
        (vec![0.5], vec![EventKind::Peak], None, Some(vec![1.01])),
        (
            vec![0.5],
            vec![EventKind::Peak],
            None,
            Some(vec![f32::INFINITY]),
        ),
        (
            vec![0.5],
            vec![EventKind::AboveThresholdRegion],
            Some(vec![0.5]),
            None,
        ),
        (
            vec![0.5],
            vec![EventKind::AboveThresholdRegion],
            Some(vec![f32::NAN]),
            None,
        ),
    ];
    for (times, kinds, ends, strengths) in cases {
        assert!(DetectedEvents::from_columns(times, kinds, ends, strengths).is_err());
    }
}

#[test]
fn rejected_rows_leave_all_columns_unchanged() {
    let duration = 1.0_f64 - 1e-10;
    let mut scored = DetectedEvents::scored_points();
    assert!(scored.push_scored_point(0.5, duration, EventKind::Peak, 0.75));
    let before = scored.clone();
    // f64 is in-domain, but its stored f32 rounds to the excluded right edge.
    assert!(!scored.push_scored_point(duration - 1e-10, duration, EventKind::Peak, 0.25));
    assert!(!scored.push_scored_point(0.25, duration, EventKind::Peak, 0.25));
    assert!(!scored.push_scored_point(0.75, duration, EventKind::Peak, f32::NAN));
    assert!(!scored.push_point(0.75, duration, EventKind::Peak));
    assert_eq!(scored, before);

    let mut points = DetectedEvents::default();
    assert!(points.push_point(0.5, duration, EventKind::EnergyRise));
    let before = points.clone();
    assert!(!points.push_point(duration - 1e-10, duration, EventKind::EnergyRise));
    assert_eq!(points, before);

    let mut regions = DetectedEvents::regions();
    assert!(regions.push_region(0.5, 0.75, EventKind::AboveThresholdRegion));
    let before = regions.clone();
    assert!(!regions.push_region(0.75, 0.75, EventKind::AboveThresholdRegion));
    assert!(!regions.push_region(0.25, 0.5, EventKind::AboveThresholdRegion));
    assert_eq!(regions, before);
}
