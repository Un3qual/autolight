use crate::{
    annotations::events::{EventSelection, regions::visible_spans},
    layers::{LayerId, LayerKind},
    processing::event_detection::{DetectedEvents, EventKind},
};
fn ranges(times: Vec<f32>, ends: Vec<f32>) -> DetectedEvents {
    let kinds = vec![EventKind::AboveThresholdRegion; times.len()];
    DetectedEvents::from_columns(times, kinds, Some(ends), None).unwrap()
}
#[test]
fn regions_geometry_offscreen_spanning_region() {
    let output = ranges(vec![0.0], vec![10.0]);
    let spans = visible_spans(&output, None, None, 4.0, 100.0, 200.0, 1.0);
    assert_eq!(spans.len(), 1);
    assert_eq!(
        (spans[0].index, spans[0].left, spans[0].right),
        (0, 0.0, 200.0)
    );
    assert!(visible_spans(&output, None, None, 10.0, 100.0, 200.0, 1.0).is_empty());
}
#[test]
fn regions_geometry_dense_view_is_pixel_bounded() {
    let output = ranges(
        (0..100000).map(|i| i as f32 * 0.01).collect(),
        (0..100000).map(|i| i as f32 * 0.01 + 0.005).collect(),
    );
    let selected = EventSelection::single(LayerId::new(LayerKind::Regions, 1), 1, 88344);
    let spans = visible_spans(&output, Some(&selected), Some(41666), 0.0, 0.12, 120.0, 1.0);
    assert!(spans.len() <= 123);
    assert!(spans.iter().any(|s| s.index == 88344));
    assert!(spans.iter().any(|s| s.index == 41666));
    for s in &spans {
        assert!(
            s.left.is_finite()
                && s.right.is_finite()
                && s.left >= 0.0
                && s.right > s.left
                && s.right <= 120.0
        );
    }
    assert!(visible_spans(&output, None, None, 0.0, 0.0, 120.0, 1.0).is_empty());
}

#[test]
fn regions_geometry_keeps_long_trailing_span_in_start_bucket() {
    let output = ranges(vec![0.0, 0.5], vec![0.1, 10.0]);
    let selected = EventSelection::single(LayerId::new(LayerKind::Regions, 1), 1, 0);
    for selection in [None, Some(&selected)] {
        let spans = visible_spans(&output, selection, None, 0.0, 1.0, 12.0, 1.0);
        assert!(
            spans
                .iter()
                .any(|s| s.index == 1 && s.left == 0.5 && s.right == 10.0)
        );
        if selection.is_some() {
            assert!(
                spans
                    .iter()
                    .any(|s| s.index == 0 && s.right == f64::from(0.1_f32))
            );
        }
    }
    let output = ranges(
        (0..1000)
            .flat_map(|i| [i as f32 + 0.01, i as f32 + 0.5])
            .collect(),
        (0..1000)
            .flat_map(|i| [i as f32 + 0.1, i as f32 + 1.001])
            .collect(),
    );
    let selected = EventSelection {
        ranges: std::sync::Arc::new(std::iter::once(0..2000).collect()),
        ..selected
    };
    let spans = visible_spans(&output, Some(&selected), None, 0.0, 1.0, 1000.0, 1.0);
    assert!(spans.len() <= 2003);
    assert!(spans.iter().any(|s| s.index == 1 && s.right > 1.0));
    assert!(spans.iter().any(|s| s.index == 1999 && s.right == 1000.0));
}
