use crate::{
    layers::{LayerId, LayerKind},
    processing::{
        hpss::{Component, Settings, Width, separate},
        inputs::audio::AudioInput,
    },
    tests::support::setup,
};
use gpui_kit::{TestAppContext, px, test::TestWindowExt};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

#[gpui_kit::test]
fn hpss_ui_worker_reports_captured_frames_to_shared_progress(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    let (id, progress) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source);
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            v.separate_audio(w, cx);
            let progress = v.job(id).unwrap().progress().unwrap().clone();
            assert_eq!(progress.percent(), Some(0.0));
            v.separate_audio(w, cx);
            assert!(progress.same_job(v.job(id).unwrap().progress().unwrap()));
            (id, progress)
        })
    });
    cx.run_until_parked();
    assert_eq!(progress.percent(), Some(100.0));
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&id).unwrap().token().is_none());
        let output = v
            .layers
            .hpss_result(&id)
            .unwrap()
            .completed
            .output
            .as_ref()
            .unwrap();
        assert_eq!((output.source.frames, output.source.channels), (8193, 2));
    });
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate again"));
        assert!(w.try_find("hpss-cancel").is_none());
        assert!(w.try_find(format!("processing-row-{}", id.key())).is_none());
    });
}

#[gpui_kit::test]
fn hpss_ui_replacement_progress_keeps_its_delay_and_measured_labels(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, old_token, old_progress) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let token = v.begin_job(id).unwrap();
            let progress = v.begin_progress(id, true, cx);
            progress.report(25, 100);
            (id, token, progress)
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate"));
        assert!(w.try_find("hpss-cancel").is_none());
    });
    let progress = view.update(cx, |v, cx| {
        v.jobs.get_mut(&id).unwrap().cancel();
        v.publish_result(id, &old_token, Err("cancelled".into()), |v, id| {
            v.hpss_result_mut(&id).map(|s| &mut s.completed)
        });
        v.begin_job(id).unwrap();
        let progress = v.begin_progress(id, true, cx);
        progress.report(75, 100);
        progress
    });
    old_progress.report(100, 100);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate"));
        assert!(w.try_find("hpss-cancel").is_none());
        assert!(progress.same_job(view.read(cx).job(id).unwrap().progress().unwrap()));
    });
    cx.executor().advance_clock(Duration::from_millis(90));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate: 75.0%"));
        assert!(w.try_find(format!("processing-row-{}", id.key())).is_some());
    });
    progress.report(125, 100);
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate: 100.0%"));
        w.click("hpss-cancel", cx);
        view.update(cx, |v, _| {
            let token = v.jobs.get(&id).unwrap().token().cloned().unwrap();
            assert!(token.load(std::sync::atomic::Ordering::Relaxed));
            v.publish_result(id, &token, Err("cancelled".into()), |v, id| {
                v.hpss_result_mut(&id).map(|s| &mut s.completed)
            });
        });
        w.render_frame(cx);
        assert!(w.try_find("hpss-cancel").is_none());
        assert!(view.read(cx).job(id).is_none_or(|j| j.progress().is_none()));
    });
}

#[gpui_kit::test]
fn hpss_ui_removing_provider_releases_detail_and_history_retains_it_for_undo(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let source = Arc::new(source);
    let (id, weak, path) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            v.viewport =
                autolight_audio::viewport::Viewport::new(source.duration_seconds(), v.width());
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let token = v.begin_job(id).unwrap();
            let root = v.analysis_source(id).unwrap();
            let output = separate(
                &source,
                Component::Harmonic,
                Settings::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            let weak = Arc::downgrade(&output);
            let path = output.audio_path().to_path_buf();
            v.finish_hpss(id, &root, &token, Settings::default(), Ok(output), cx);
            v.show_added_layer(id);
            (id, weak, path)
        })
    });
    cx.run_until_parked();
    assert!(weak.upgrade().is_some());
    assert!(path.exists());
    assert!(view.read_with(cx, |v, _| v.detail.borrow().retained_bytes() > 0));
    cx.update(|w, cx| view.update(cx, |v, cx| v.remove_layer(id, w, cx)));
    cx.run_until_parked();
    assert!(weak.upgrade().is_some(), "Undo retains the removed audio");
    view.update(cx, |v, _| v.history.clear());
    assert!(weak.upgrade().is_none(), "removed source is still owned");

    assert!(
        !path.exists(),
        "removed source still retains its temporary WAV"
    );
}

#[gpui_kit::test]
fn hpss_ui_independent_controls_and_aligned_waveforms(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    view.update(cx, |v, cx| {
        v.sources.set_original(1, source.clone());
        cx.notify();
    });
    let id = cx
        .update(|w, cx| view.update(cx, |v, cx| v.add_layer(LayerKind::Harmonic, w, cx).unwrap()));
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|w, cx| w.click("hpss-time-button", cx));
    cx.update(|w, cx| w.click("hpss-time-2", cx));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            let crate::document::settings::Settings::Separation(settings) =
                &mut v.layers.test_record_mut(copy).unwrap().settings
            else {
                panic!("expected separation settings");
            };
            settings.time = Width::Short;
            assert_eq!(v.layers.separation(id).unwrap().time, Width::Long);
            assert_ne!(copy, id);
        })
    });
    cx.update(|w, _| {
        let inspector = w.find("layer-inspector").bounds();
        for name in ["hpss-time-button", "hpss-frequency-button", "hpss-separate"] {
            let b = w.find(name).bounds();
            assert!(b.left() >= inspector.left() && b.right() <= inspector.right());
            assert!(b.bottom() <= inspector.bottom());
        }
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(id, w, cx);
            let token = v.begin_job(id).unwrap();
            let original = v.analysis_source(id).unwrap();
            let output = separate(
                &source,
                Component::Harmonic,
                Settings::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            v.finish_hpss(id, &original, &token, Settings::default(), Ok(output), cx);
            let ready = v.audio_source(id).unwrap();
            assert_eq!((ready.source.frames, ready.source.channels), (8193, 2));
            v.playback = autolight_playback::Playback::offline(source.clone());
            v.playback.seek(0.1);
            v.playback.set_playing(true);
            v.listen_to(AudioInput::Layer(id), cx);
            assert_eq!(v.playback.desired().seconds, 0.1);
            assert!(v.playback.desired().playing);
            v.select_layer(LayerId::Energy, w, cx);
            assert_eq!(v.audition, AudioInput::Layer(id));
            v.remove_layer(id, w, cx);
            assert_eq!(v.audition, AudioInput::Original);
            assert_eq!(v.playback.desired().seconds, 0.1);
            assert!(v.playback.desired().playing);
        })
    });
}
