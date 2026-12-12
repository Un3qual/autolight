use crate::event_detection::{DetectedEvents, EventKind, RegionFilterMode, region_filter};
use autolight_audio::job_progress::JobProgress;
use std::sync::atomic::AtomicBool;

fn points(times: Vec<f32>) -> DetectedEvents {
    let n = times.len();
    DetectedEvents::from_columns(
        times,
        vec![EventKind::RisingCrossing; n],
        None,
        Some((0..n).map(|i| i as f32 / n as f32).collect()),
    )
    .unwrap()
}
fn regions(starts: Vec<f32>, ends: Vec<f32>) -> DetectedEvents {
    let n = starts.len();
    DetectedEvents::from_columns(
        starts,
        vec![EventKind::AboveThresholdRegion; n],
        Some(ends),
        None,
    )
    .unwrap()
}
#[test]
fn region_filter_membership_preserves_original_columns_and_duplicate_times() {
    let events = points(vec![0.0, 0.5, 1.0, 1.0, 1.5, 2.0, 2.5, 3.0]);
    let regions = regions(vec![0.5, 1.5], vec![1.0, 2.5]);
    for (mode, indices) in [
        (RegionFilterMode::Inside, vec![1, 4, 5]),
        (RegionFilterMode::Outside, vec![0, 2, 3, 6, 7]),
    ] {
        let output = region_filter::filter(
            &events,
            &regions,
            mode,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        assert_eq!(output.parent_indices, indices);
        assert_eq!(
            output.events.has_equal_times(),
            mode == RegionFilterMode::Outside
        );
        assert_eq!(
            output.events.times(),
            indices
                .iter()
                .map(|&i| events.times()[i])
                .collect::<Vec<_>>()
        );
        assert_eq!(
            output.events.kinds(),
            indices
                .iter()
                .map(|&i| events.kinds()[i])
                .collect::<Vec<_>>()
        );
        assert_eq!(
            output.events.strengths().unwrap(),
            indices
                .iter()
                .map(|&i| events.strengths().unwrap()[i])
                .collect::<Vec<_>>()
        );
        assert!(output.events.ends().is_none());
    }
}
#[test]
fn region_filter_uses_union_of_overlapping_nested_and_touching_regions() {
    let events = points(vec![0.0, 1.0, 1.25, 2.5, 3.0]);
    let regions = regions(vec![0.0, 1.0, 1.25], vec![1.0, 3.0, 1.5]);
    let output = region_filter::filter(
        &events,
        &regions,
        RegionFilterMode::Inside,
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(output.parent_indices, vec![0, 1, 2, 3]);
}
#[test]
fn region_filter_empty_ready_regions_keep_all_or_no_points() {
    let events = points(vec![0.0, 1.0]);
    for mode in [RegionFilterMode::Inside, RegionFilterMode::Outside] {
        let output = region_filter::filter(
            &events,
            &DetectedEvents::regions(),
            mode,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        if mode == RegionFilterMode::Inside {
            assert!(output.events.times().is_empty());
        } else {
            assert_eq!(output.events, events);
        }
        assert!(output.events.strengths().is_some());
    }
}
#[test]
fn region_filter_rejects_missing_point_or_region_capabilities_and_cancellation() {
    let events = points(vec![0.5]);
    let regions = regions(vec![0.0], vec![1.0]);
    for (events, regions, cancelled) in [
        (DetectedEvents::default(), regions.clone(), false),
        (events.clone(), DetectedEvents::default(), false),
        (events, regions, true),
    ] {
        assert!(
            region_filter::filter(
                &events,
                &regions,
                RegionFilterMode::Inside,
                &AtomicBool::new(cancelled),
                &JobProgress::default()
            )
            .is_err()
        );
    }
}

#[test]
fn region_lookup_finds_the_latest_containing_span_including_nested_regions() {
    let mut appended = DetectedEvents::regions();
    let columns = regions(vec![0.0, 0.25, 0.25, 2.0], vec![1.5, 1.0, 0.5, 3.0]);
    for (&start, &end) in columns.times().iter().zip(columns.ends().unwrap()) {
        assert!(appended.push_region(start, end, EventKind::AboveThresholdRegion));
    }
    for spans in [columns, appended] {
        let points = points(vec![0.0, 0.25, 0.5, 1.0, 1.5, 1.75, 2.0, 3.0]);
        let inside = region_filter::filter(
            &points,
            &spans,
            RegionFilterMode::Inside,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        let expected = [
            Some(0),
            Some(2),
            Some(1),
            Some(0),
            None,
            None,
            Some(3),
            None,
        ];
        for (i, &time) in points.times().iter().enumerate() {
            let found = spans.region_at(f64::from(time));
            assert_eq!(found, expected[i]);
            assert_eq!(found.is_some(), inside.parent_indices.contains(&i));
        }
    }
}
