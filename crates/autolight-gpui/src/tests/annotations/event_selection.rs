use super::*;
use crate::layers::LayerId;
#[test]
fn ranges_toggle_split_merge_and_keep_an_anchor() {
    let mut selection = EventSelection::single(LayerId::Beats, 7, 2);
    selection.replace_range(2..10, false);
    selection.toggle(5);
    assert_eq!(
        selection.indices().collect::<Vec<_>>(),
        vec![2, 3, 4, 6, 7, 8, 9]
    );
    selection.toggle(5);
    assert_eq!(*selection.ranges, vec![2..10]);
    selection.replace_range(12..20, true);
    assert_eq!(selection.count(), 16);
    assert!(!selection.contains(11));
    selection.replace_range(8..15, true);
    assert_eq!(*selection.ranges, vec![2..20]);
}
#[test]
fn whole_song_range_is_compact_and_empty_region_clears_it() {
    let mut selection = EventSelection::single(LayerId::Events, 1, 0);
    selection.replace_range(0..100000, false);
    assert_eq!(selection.ranges.len(), 1);
    assert_eq!(selection.count(), 100000);
    selection.replace_range(0..0, false);
    assert_eq!(selection.count(), 0);
}

#[test]
fn selected_paint_is_viewport_bounded_and_includes_selected_dense_markers() {
    let events: Vec<_> = (0..100000).map(|i| i as f32 / 1000.0).collect();
    let mut selection = EventSelection::single(LayerId::Beats, 1, 1);
    // The base lane decimates dense events. A selected odd index must still be painted.
    let painted: Vec<_> = selection.visible(&events, 0.0, 10.0, 20.0).collect();
    assert_eq!(painted.len(), 1);
    assert_eq!(painted[0].0, 1);
    selection.replace_range(0..events.len(), false);
    let painted: Vec<_> = selection.visible(&events, 50.0, 100.0, 800.0).collect();
    assert!(painted.len() <= 201);
    assert!(painted.iter().all(|(_, x)| *x >= 0.0 && *x <= 800.0));
    selection.replace_range(0..10, false);
    assert_eq!(selection.visible(&events, 50.0, 100.0, 800.0).count(), 0);
}
