use crate::{layers::LayerKind, tests::support::setup};
use gpui_kit::{
    ExternalPaths, FileDropEvent, Pixels, Point, TestAppContext, VisualTestContext,
    test::TestWindowExt,
};
use std::{path::PathBuf, sync::Arc};

use autolight_audio::test_support::fixture;

fn enter(cx: &mut VisualTestContext, position: Point<Pixels>, paths: &[PathBuf]) {
    cx.simulate_event(FileDropEvent::Entered {
        position,
        paths: ExternalPaths(paths.iter().cloned().collect()),
    });
    cx.run_until_parked();
}

fn submit(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_event(FileDropEvent::Submit { position });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn external_audio_drop_imports_mp3_and_cancelled_drags_leave_the_song_untouched(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.sources = Default::default();
        cx.notify();
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(820.0), gpui_kit::px(460.0)));
    let (position, button_bounds) = cx.update(|window, _| {
        let bounds = window.find("import").bounds();
        (bounds.center(), bounds)
    });
    let path = fixture("tone.mp3");
    for cancel in [FileDropEvent::Exited, FileDropEvent::Ended] {
        enter(cx, position, std::slice::from_ref(&path));
        cx.update(|window, _| {
            assert!(window.try_find("audio-drop-target").is_some());
            assert_eq!(window.find("import").bounds(), button_bounds);
        });
        cx.simulate_event(cancel);
        cx.run_until_parked();
        cx.update(|window, _| assert!(window.try_find("audio-drop-target").is_none()));
        view.read_with(cx, |v, _| {
            assert_eq!(v.import.revision, 0);
            assert!(v.sources.original_source().is_none());
        });
    }
    enter(cx, position, std::slice::from_ref(&path));
    submit(cx, position);
    view.read_with(cx, |v, _| {
        assert_eq!(v.import.revision, 1);
        assert_eq!(v.sources.original_source().unwrap().path, path);
        assert!(!v.import.loading);
        assert!(v.import.error.is_none());
        assert!(v.playback.desired().source.is_some());
    });
    cx.update(|window, _| assert!(window.try_find("audio-drop-target").is_none()));
}

#[gpui_kit::test]
fn external_audio_drop_asks_before_replacing_cues_in_any_annotation_layer(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.add_layer(LayerKind::Annotations, window, cx).unwrap();
            v.layers.active_cues_mut().unwrap().add(10.0);
            cx.notify();
        });
    });
    let original = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    let position = bounds.center();
    let path = fixture("tone-aac.m4a");
    enter(cx, position, std::slice::from_ref(&path));
    submit(cx, position);
    view.read_with(cx, |v, _| assert_eq!(v.import.revision, 0));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(v.sources.original_source().unwrap(), &original));
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
    });
    enter(cx, position, std::slice::from_ref(&path));
    submit(cx, position);
    cx.simulate_prompt_answer("Replace Audio");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.sources.original_source().unwrap().path, path);
        assert!(
            v.layers
                .cue_layers()
                .all(|(_, cues)| cues.items().is_empty())
        );
        assert_eq!(v.import.revision, 1);
    });
}

#[gpui_kit::test]
fn external_audio_drop_rejects_multiple_files_and_leaves_an_inflight_import_alone(
    cx: &mut TestAppContext,
) {
    let (view, cx, bounds) = setup(cx);
    let original = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    let position = bounds.center();
    let paths = [fixture("tone.mp3"), fixture("tone-aac.m4a")];
    enter(cx, position, &paths);
    submit(cx, position);
    view.read_with(cx, |v, _| {
        assert!(v.import.error.is_some());
        assert_eq!(v.import.revision, 0);
        assert!(Arc::ptr_eq(v.sources.original_source().unwrap(), &original));
    });
    view.update(cx, |v, cx| {
        v.import.begin();
        cx.notify();
    });
    enter(cx, position, &paths[..1]);
    submit(cx, position);
    view.read_with(cx, |v, _| {
        assert_eq!(v.import.revision, 1);
        assert!(v.import.loading);
        assert!(v.import.error.is_none());
        assert!(Arc::ptr_eq(v.sources.original_source().unwrap(), &original));
    });
}
