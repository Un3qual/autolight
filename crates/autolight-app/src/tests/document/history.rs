use crate::document::{
    history::{History, Options},
    layers::{LayerId, Layers},
    provenance::audio::{AudioInput, SourceKey},
};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;

fn options() -> Options {
    Options {
        grid: BeatGrid::default(),
        snap_enabled: true,
        default_theme: "blue",
    }
}
fn source(track: u64) -> Option<SourceKey> {
    Some(SourceKey {
        track,
        provider: AudioInput::Original,
        generation: 1,
    })
}
fn step(history: &mut History, layers: &mut Layers, redo: bool) {
    let step = history.begin_step(redo).unwrap();
    layers.restore_document(&step.target.layers);
    let saved = history.capture(layers, step.target.options);
    history.finish_step(step, saved);
}

#[test]
fn history_groups_edits_until_the_gesture_finishes() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    for label in ["a", "ab", "abc"] {
        layers.set_label(LayerId::Energy, label.into());
        h.changed();
        h.record(&layers, options(), source(1), 1, true);
    }
    assert_eq!(h.step_counts(), (0, 0));
    assert!(h.needs_record(1));
    h.record(&layers, options(), source(1), 1, false);
    assert_eq!(h.step_counts(), (1, 0));
    assert!(!h.needs_record(1));
    step(&mut h, &mut layers, false);
    assert_eq!(layers.record(LayerId::Energy).unwrap().label, "");
    step(&mut h, &mut layers, true);
    assert_eq!(layers.record(LayerId::Energy).unwrap().label, "abc");
}

#[test]
fn history_noop_navigation_preserves_redo_but_authored_options_clear_it() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    layers.set_label(LayerId::Energy, "change".into());
    h.record(&layers, options(), source(1), 1, false);
    step(&mut h, &mut layers, false);
    layers.selected = LayerId::Audio;
    h.record(&layers, options(), source(1), 2, false);
    assert_eq!(h.step_counts(), (0, 1));
    assert_eq!(h.option_captures.get(), 3);
    h.record(
        &layers,
        Options {
            snap_enabled: false,
            default_theme: "rgb",
            ..options()
        },
        source(1),
        2,
        false,
    );
    assert_eq!(h.step_counts(), (1, 0));
    let target = h.begin_step(false).unwrap();
    assert!(target.target.options.snap_enabled);
    assert_eq!(target.target.options.default_theme, "blue");
}

#[test]
fn history_refreshes_completed_handles_without_adding_a_step() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    layers.curve_result_mut(&LayerId::Energy).unwrap().run = 17;
    let completed = layers.record(LayerId::Energy).unwrap().computation.clone();
    h.record(&layers, options(), source(1), 2, false);
    assert_eq!(h.step_counts(), (0, 0));
    assert_eq!(h.option_captures.get(), 1);
    layers.set_label(LayerId::Energy, "review".into());
    h.record(&layers, options(), source(1), 2, false);
    let target = h.begin_step(false).unwrap();
    assert_eq!(
        target
            .target
            .layers
            .curve_result(&LayerId::Energy)
            .unwrap()
            .run,
        17
    );
    assert!(Arc::ptr_eq(
        &target
            .target
            .layers
            .record(LayerId::Energy)
            .unwrap()
            .computation,
        &completed
    ));
}

#[test]
fn history_source_change_resets_stacks_even_during_an_edit() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    layers.set_label(LayerId::Energy, "review".into());
    h.record(&layers, options(), source(1), 1, false);
    assert!(h.can_undo());
    h.record(&layers, options(), source(2), 2, true);
    assert_eq!(h.step_counts(), (0, 0));
    assert!(h.needs_record(2));
    h.record(&layers, options(), source(2), 2, false);
    assert!(!h.needs_record(2));
    assert!(!h.can_undo());
}

#[test]
fn history_discards_only_the_oldest_steps_at_the_limit() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    for n in 1..=105 {
        layers.set_label(LayerId::Energy, n.to_string());
        h.record(&layers, options(), source(1), 1, false);
    }
    for _ in 0..100 {
        step(&mut h, &mut layers, false);
    }
    assert_eq!(layers.record(LayerId::Energy).unwrap().label, "5");
    assert!(!h.can_undo());
    assert_eq!(h.step_counts(), (0, 100));
}

#[test]
fn history_reveal_updates_the_checkpoint_without_a_document_step() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    layers.set_visible(LayerId::Energy, false);
    h.record(&layers, options(), source(1), 1, false);
    layers.reveal(LayerId::Energy);
    h.reveal_layer(LayerId::Energy);
    h.record(&layers, options(), source(1), 1, false);
    assert!(!h.can_undo());
}

#[test]
fn history_cannot_consume_another_target_while_a_step_is_being_applied() {
    let mut h = History::default();
    let mut layers = Layers::with_analysis();
    h.record(&layers, options(), source(1), 1, false);
    for label in ["a", "b"] {
        layers.set_label(LayerId::Energy, label.into());
        h.record(&layers, options(), source(1), 1, false);
    }
    let first = h.begin_step(false).unwrap();
    assert!(h.begin_step(false).is_none());
    assert_eq!(h.step_counts(), (1, 0));
    layers.restore_document(&first.target.layers);
    let restored = h.capture(&layers, options());
    h.finish_step(first, restored);
    step(&mut h, &mut layers, false);
    assert_eq!(layers.record(LayerId::Energy).unwrap().label, "");
}
