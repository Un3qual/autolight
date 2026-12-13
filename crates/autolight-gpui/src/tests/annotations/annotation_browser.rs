use crate::{
    annotations::cues::{CueColor, CueEditor, CueProvenance},
    app::workspace::{RedoCue, UndoCue},
    layers::{LayerId, LayerKind},
    tests::support::setup,
};
use gpui_kit::{TestAppContext, test::TestWindowExt};

fn origin() -> CueProvenance {
    CueProvenance {
        audio_input: None,
        curve_event: None,
        event_filter: None,
        processor: "SuperFlux".into(),
        source: "Drums".into(),
        event: "Attack".into(),
        detected_seconds: 5.0,
        detected_end_seconds: None,
        analysis_run: 1,
        settings: None,
        layer: None,
    }
}
fn row(layer: LayerId, cue: u64) -> String {
    format!("annotation-row-{}-{cue}", layer.key())
}

// Colliding IDs and different sample rates must still identify the right document item.
#[gpui_kit::test]
fn annotation_browser_orders_all_layers_and_seeks_without_transport_or_history_edits(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.layers.active_cues_mut().unwrap().add_point(20.0, None);
            let second = v
                .add_child_layer(LayerKind::Annotations, LayerId::Audio, w, cx)
                .unwrap();
            let editor = v.layers.cue_mut(second).unwrap();
            *editor = CueEditor::new(20000, 200);
            editor
                .accept_points(&[(5.0, origin())], "Snare", CueColor::Coral)
                .unwrap();
            editor.add(10.0);
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == second)
                .unwrap()
                .header
                .visible = false;
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == LayerId::Audio)
                .unwrap()
                .header
                .collapsed = true;
            v.history.clear();
            v.record_history(cx);
            cx.notify();
            second
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    cx.update(|w, _| {
        let first = w.find(row(second, 1)).bounds();
        let next = w.find(row(second, 2)).bounds();
        let last = w.find(row(LayerId::Annotations, 1)).bounds();
        assert!(first.top() < next.top() && next.top() < last.top());
    });
    cx.update(|w, cx| w.click(row(second, 1), cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, second);
        assert!(v.layers.expanded(second));
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            1000
        );
        assert_eq!(
            v.layers.cue(LayerId::Annotations).unwrap().items()[0].start_frame,
            2000
        );
        assert_eq!(v.playback.desired().seconds, 5.0);
        assert!(!v.playback.desired().playing);
        assert_eq!(v.preview_seconds, 5.0);
        assert!(!v.follow_playback);
        assert_eq!(v.history.step_counts(), (0, 0));
    });
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().selected().unwrap().id, 2)
    });
    view.update(cx, |v, _| v.playback.set_playing(true));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, LayerId::Annotations);
        assert_eq!(v.playback.desired().seconds, 20.0);
        assert!(v.playback.desired().playing);
        assert_eq!(v.history.step_counts(), (0, 0));
    });
}

#[gpui_kit::test]
fn annotation_browser_search_filters_and_text_keys_do_not_edit_document(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        let cues = v.layers.active_cues_mut().unwrap();
        cues.add_point(1.0, None);
        cues.rename(1, "Chorus").unwrap();
        cues.accept_points(&[(5.0, origin())], "Snare", CueColor::Coral)
            .unwrap();
        v.history.clear();
        v.record_history(cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.update(|w, cx| w.click("annotation-search", cx));
    cx.simulate_input("CHORUS");
    cx.run_until_parked();
    cx.update(|w, _| {
        w.find(row(LayerId::Annotations, 1));
        assert!(w.try_find(row(LayerId::Annotations, 2)).is_none());
    });
    cx.simulate_keystrokes("cmd-a backspace c cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert_eq!(v.history.step_counts(), (0, 0));
        assert!(!v.playback.desired().playing);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("SNARE");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().selected().unwrap().id, 2)
    });
    cx.update(|w, cx| w.click("annotation-search", cx));
    cx.simulate_keystrokes("cmd-a backspace");
    cx.update(|w, cx| w.click("annotation-processor-filter", cx));
    cx.update(|w, cx| w.click("annotation-processor-Manual", cx));
    cx.run_until_parked();
    cx.update(|w, _| {
        w.find(row(LayerId::Annotations, 1));
        assert!(w.try_find(row(LayerId::Annotations, 2)).is_none());
    });
    cx.update(|w, cx| w.click("annotation-next", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().selected().unwrap().id, 1)
    });
}

#[gpui_kit::test]
fn annotation_browser_tracks_inspector_edits_delete_and_undo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(3.0);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.update(|w, cx| w.click(row(LayerId::Annotations, 1), cx));
    cx.update(|w, cx| w.click("cue-name", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Build");
    cx.update(|w, cx| w.click("apply-cue", cx));
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-search", cx));
    cx.simulate_input("build");
    cx.run_until_parked();
    cx.update(|w, _| {
        w.find(row(LayerId::Annotations, 1));
    });
    cx.update(|w, cx| w.click(row(LayerId::Annotations, 1), cx));
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    cx.update(|w, _| {
        assert!(w.try_find(row(LayerId::Annotations, 1)).is_none());
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.run_until_parked();
    cx.update(|w, _| {
        w.find(row(LayerId::Annotations, 1));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.redo_cue(&RedoCue, w, cx)));
    cx.run_until_parked();
    cx.update(|w, _| {
        assert!(w.try_find(row(LayerId::Annotations, 1)).is_none());
    });
}

#[gpui_kit::test]
fn annotation_browser_virtualizes_caches_and_keeps_last_row_reachable_at_minimum_size(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.viewport.zoom(50.0, 0.0, v.width());
        for i in 0..5000 {
            v.layers
                .active_cues_mut()
                .unwrap()
                .add_point(i as f64 / 50.0, None);
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(820.0), gpui_kit::px(460.0)));
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    let builds = view.read_with(cx, |v, _| {
        assert_eq!(v.annotation_browser.rows.len(), 5000);
        v.annotation_browser.row_builds
    });
    // Playback notifications must neither sort again nor duplicate the cue payload.
    view.update(cx, |v, cx| {
        v.preview_seconds = 7.0;
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(builds, v.annotation_browser.row_builds)
    });
    view.read_with(cx, |v, _| {
        assert!(v.timeline_bounds.size.width > gpui_kit::px(100.0))
    });
    cx.update(|w, _| {
        assert!(w.try_find(row(LayerId::Annotations, 2500)).is_none());
        assert!(w.find("annotation-list").bounds().size.height > gpui_kit::px(60.0));
        let panel = w.find("annotation-browser").bounds();
        assert!(panel.right() <= gpui_kit::px(820.0));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.open_annotation_row(4999, w, cx)));
    cx.run_until_parked();
    let inspector = cx.update(|w, _| w.find("inspector-pane").bounds());
    cx.update(|w, _| {
        let last = w.find(row(LayerId::Annotations, 5000)).bounds();
        let list = w.find("annotation-list").bounds();
        assert!(last.top() >= list.top() && last.bottom() <= list.bottom());
        assert!(last.bottom() <= inspector.top());
    });
    cx.update(|w, cx| w.click("annotation-browser-close", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.annotation_browser.sources.is_empty());
        assert!(v.annotation_browser.rows.is_empty());
    });
}

#[gpui_kit::test]
fn annotation_browser_layer_filter_and_replacement_import_clear_stale_results(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.active_cues_mut().unwrap().add_point(1.0, None);
            let second = v.add_layer(LayerKind::Annotations, w, cx).unwrap();
            v.layers.cue_mut(second).unwrap().add_point(2.0, None);
            v.layers.rename(second, "Vocals").unwrap();
            cx.notify();
            second
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.update(|w, cx| w.click("annotation-layer-filter", cx));
    cx.update(|w, cx| w.click(format!("annotation-layer-{}", second.key()), cx));
    cx.run_until_parked();
    cx.update(|w, _| {
        assert!(w.try_find(row(LayerId::Annotations, 1)).is_none());
        w.find(row(second, 1));
    });
    cx.update(|w, cx| w.click("annotation-search", cx));
    cx.simulate_input("old search");
    view.update(cx, |v, cx| {
        let revision = v.import.begin();
        v.finish_import(
            revision,
            Ok(crate::tests::support::metadata_source("replacement.wav")),
            std::time::Duration::ZERO,
            cx,
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.annotation_browser.query.read(cx).value().as_ref(), "");
        assert!(v.annotation_browser.layer.is_none());
        assert!(v.annotation_browser.processor.is_none());
        assert!(v.annotation_browser.rows.is_empty());
        assert_eq!(v.annotation_browser.total, 0);
    });
}

#[gpui_kit::test]
fn annotation_browser_refreshes_after_gesture_without_copying_cues_on_each_drag(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add_point(1.0, None);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    let builds = view.read_with(cx, |v, _| v.annotation_browser.row_builds);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().begin_with_snap(
            Some((1, crate::annotations::cues::CuePart::Move)),
            1.0,
            None,
        );
        v.layers
            .active_cues_mut()
            .unwrap()
            .drag_to_with_snap(2.0, None);
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            builds, v.annotation_browser.row_builds,
            "Sidebar snapshots must not force copy-on-write during a timeline drag"
        )
    });
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().commit();
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.annotation_browser.rows[0].seconds, 2.0)
    });
}

#[gpui_kit::test]
fn annotation_browser_reveal_preserves_redo_and_keeps_rename_in_existing_history(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let c = v.layers.active_cues_mut().unwrap();
            c.add_point(1.0, None);
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == LayerId::Annotations)
                .unwrap()
                .header
                .visible = false;
            v.history.clear();
            v.record_history(cx);
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(1, "Renamed")
                .unwrap();
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.history.step_counts(), (0, 1));
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.update(|w, cx| w.click(row(LayerId::Annotations, 1), cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.expanded(LayerId::Annotations));
        assert_eq!(v.history.step_counts(), (0, 1));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.redo_cue(&RedoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items()[0].name, "Renamed")
    });
}

#[gpui_kit::test]
fn annotation_browser_close_remove_last_layer_reopen_has_no_stale_counts_or_filters(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers
            .active_cues_mut()
            .unwrap()
            .accept_points(&[(5.0, origin())], "Snare", CueColor::Coral)
            .unwrap();
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.update(|w, cx| w.click("annotation-layer-filter", cx));
    cx.update(|w, cx| w.click("annotation-layer-annotations", cx));
    cx.update(|w, cx| w.click("annotation-processor-filter", cx));
    cx.update(|w, cx| w.click("annotation-processor-SuperFlux", cx));
    cx.update(|w, cx| w.click("annotation-browser-close", cx));
    cx.update(|w, cx| view.update(cx, |v, cx| v.remove_layer(LayerId::Annotations, w, cx)));
    cx.run_until_parked();
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.annotation_browser.total, 0);
        assert!(v.annotation_browser.processors.is_empty());
        assert!(v.annotation_browser.layer.is_none());
        assert!(v.annotation_browser.processor.is_none());
        assert!(v.annotation_browser.rows.is_empty());
    });
}
