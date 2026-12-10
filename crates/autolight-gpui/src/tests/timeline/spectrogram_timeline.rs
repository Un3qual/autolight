use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    tests::support::setup,
    timeline::{audio_appearance::AudioDisplay, spectrogram::WindowFunction},
};
use autolight_audio::test_support::AudioFixture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt};

#[gpui_kit::test]
fn spectrogram_settled_frame_reuses_demand(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.perf.borrow_mut().spectrogram_plans = 0;
            cx.notify();
        });
        w.render_frame(cx);
    });
    assert_eq!(
        view.read_with(cx, |v, _| v.perf.borrow().spectrogram_plans),
        0
    );
}

#[gpui_kit::test]
fn batch6_history_cue_edits_retain_spectrogram_images_and_jobs(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |n, _| (n as f32 * 0.3).sin());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut appearance = *v.layers.appearance(LayerId::Audio).unwrap();
            appearance.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, appearance, w, cx);
        })
    });
    settle(&view, cx);
    let before = view.read_with(cx, |v, _| {
        (
            v.perf.borrow().spectral_jobs,
            v.perf.borrow().raster_jobs,
            v.spectrogram.borrow().images(LayerId::Audio)[0].image.id,
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let cue = v.layers.active_cues_mut().unwrap().add(0.5).unwrap();
            v.record_history(cx);
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(cue, "Accent")
                .unwrap();
            v.record_history(cx);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
        })
    });
    settle(&view, cx);
    for redo in [false, true] {
        if redo {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.redo_cue(&crate::app::workspace::RedoCue, w, cx)
                })
            });
            settle(&view, cx);
        }
        view.read_with(cx, |v, _| {
            assert_eq!(
                (
                    v.perf.borrow().spectral_jobs,
                    v.perf.borrow().raster_jobs,
                    v.spectrogram.borrow().images(LayerId::Audio)[0].image.id
                ),
                before
            )
        });
    }
}
fn load(v: &mut Workspace, f: &AudioFixture, cx: &mut gpui_kit::Context<Workspace>) {
    v.sources.set_original(1, f.source.clone());
    v.viewport = autolight_audio::viewport::Viewport::new(f.source.duration_seconds(), v.width());
    cx.notify();
}
fn settle(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    for _ in 0..24 {
        cx.run_until_parked();
        cx.update(|w, cx| w.render_frame(cx));
    }
    assert!(!view.read_with(cx, |v, _| v.spectrogram.borrow().pending(LayerId::Audio)));
}
#[gpui_kit::test]
fn spectrogram_timeline_auto_shared_display_and_resize_reuse(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 2, 12000, |n, _| (n as f32 * 0.3).sin() * 0.5);
    let copy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            v.duplicate_layer(LayerId::Audio, w, cx).unwrap()
        })
    });
    settle(&view, cx);
    let (jobs, image) = view.read_with(cx, |v, _| {
        let c = v.spectrogram.borrow();
        let a = c.images(LayerId::Audio);
        let b = c.images(copy);
        assert!(!a.is_empty());
        assert_eq!(a[0].image.id, b[0].image.id);
        assert_eq!(
            (a[0].start_seconds, a[0].end_seconds),
            (b[0].start_seconds, b[0].end_seconds)
        );
        (v.perf.borrow().spectral_jobs, a[0].image.id)
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(copy).unwrap();
            a.spectrogram.display.gain_db = 10;
            v.set_audio_appearance(copy, a, w, cx);
            v.layers.resize(copy, 180.0);
            cx.notify();
        })
    });
    settle(&view, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(v.perf.borrow().spectral_jobs, jobs);
        let c = v.spectrogram.borrow();
        // Resizing redistributes automatic row heights, so both rows may need rasters.
        assert_ne!(
            c.images(LayerId::Audio)[0].image.id,
            c.images(copy)[0].image.id
        );
        assert_ne!(c.images(copy)[0].image.id, image);
    });
}
#[gpui_kit::test]
fn spectrogram_timeline_compute_change_and_atlas_retirement(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |n, _| (n as f32 * 0.3).sin());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        })
    });
    settle(&view, cx);
    let old = view.read_with(cx, |v, _| {
        v.spectrogram.borrow().images(LayerId::Audio)[0]
            .image
            .clone()
    });
    cx.update(|w, _| assert!(w.has_image_atlas_entry(&old)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.spectrogram.compute.window = WindowFunction::Blackman;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            v.prepare_spectrogram(v.width(), 1.0, cx);
            assert!(
                v.spectrogram
                    .borrow()
                    .images(LayerId::Audio)
                    .iter()
                    .any(|tile| tile.image.id == old.id)
            );
        })
    });
    settle(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.remove_layer(LayerId::Audio, w, cx);
            v.retire_spectrogram_images(w);
            assert!(!w.has_image_atlas_entry(&old));
            assert_eq!(v.spectrogram.borrow().retained_bytes(), (0, 0));
        })
    });
}
#[gpui_kit::test]
fn spectrogram_timeline_image_failure_retry_reuses_fft(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        })
    });
    settle(&view, cx);
    let jobs = view.read_with(cx, |v, _| v.perf.borrow().spectral_jobs);
    view.update(cx, |v, cx| {
        let image = v.spectrogram.borrow().images(LayerId::Audio)[0]
            .image
            .clone();
        v.spectrogram
            .borrow_mut()
            .image_failed(&image, "Image unavailable".into());
        cx.notify();
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram-retry-audio", cx);
    });
    settle(&view, cx);
    view.read_with(cx, |v, _| {
        assert!(v.spectrogram.borrow().error(LayerId::Audio).is_none());
        assert_eq!(v.perf.borrow().spectral_jobs, jobs);
        assert!(!v.spectrogram.borrow().images(LayerId::Audio).is_empty());
    });
}
#[gpui_kit::test]
fn spectrogram_timeline_failed_source_stops_until_retry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |_, _| 0.0);
    std::fs::remove_file(f.source.audio_path()).unwrap();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        })
    });
    settle(&view, cx);
    let jobs = view.read_with(cx, |v, _| {
        assert!(v.spectrogram.borrow().error(LayerId::Audio).is_some());
        v.perf.borrow().spectral_jobs
    });
    settle(&view, cx);
    assert_eq!(
        view.read_with(cx, |v, _| v.perf.borrow().spectral_jobs),
        jobs
    );
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram-retry-audio", cx);
    });
    settle(&view, cx);
    assert!(view.read_with(cx, |v, _| v.perf.borrow().spectral_jobs) > jobs);
}
#[gpui_kit::test]
fn spectrogram_timeline_separated_nested_source_and_short_labels(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |_, _| 0.0);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let id = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();
            let metadata = crate::processing::inputs::audio::SeparationMetadata {
                component: crate::processing::hpss::Component::Harmonic,
                settings: Default::default(),
                version: crate::processing::hpss::VERSION.into(),
            };
            v.publish_audio(id, &input, f.source.clone(), metadata)
                .unwrap();
            let mut a = *v.layers.appearance(id).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(id, a, w, cx);
            v.layers.resize(id, 42.0);
            id
        })
    });
    settle(&view, cx);
    view.read_with(cx, |v, _| {
        assert!(!v.spectrogram.borrow().images(id).is_empty());
        assert!(v.spectrogram.borrow().images(LayerId::Audio).is_empty());
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        let b = w.find(format!("spectrogram-labels-{}", id.key())).bounds();
        assert!(b.size.height <= gpui_kit::px(42.0));
    });
}

#[gpui_kit::test]
fn spectrogram_timeline_mode_import_hidden_and_drag_geometry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 12000, |_, _| 0.0);
    let next = AudioFixture::new(16000, 1, 24000, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            load(v, &f, cx);
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        })
    });
    settle(&view, cx);
    let (times, jobs) = view.read_with(cx, |v, _| {
        let c = v.spectrogram.borrow();
        (
            c.images(LayerId::Audio)
                .iter()
                .map(|t| (t.start_seconds, t.end_seconds, t.image.id))
                .collect::<Vec<_>>(),
            v.perf.borrow().spectral_jobs,
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let p =
                v.timeline_bounds.origin + gpui_kit::point(gpui_kit::px(20.0), gpui_kit::px(50.0));
            v.begin_layer_edit(LayerId::Audio, false, p, w, cx);
            v.preview_layer_edit(
                p + gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(50.0)),
                cx,
            );
        });
        w.render_frame(cx);
        let ghost = w.find("ghost-spectrogram-labels-audio").bounds();
        assert!(ghost.size.width > gpui_kit::px(100.0));
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.spectrogram
                .borrow()
                .images(LayerId::Audio)
                .iter()
                .map(|t| (t.start_seconds, t.end_seconds, t.image.id))
                .collect::<Vec<_>>(),
            times
        );
        assert_eq!(v.perf.borrow().spectral_jobs, jobs);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.cancel_layer_edit();
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == LayerId::Audio)
                .unwrap()
                .header
                .collapsed = true;
            v.prepare_spectrogram(v.width(), 1.0, cx);
            assert!(v.spectrogram.borrow().images(LayerId::Audio).is_empty());
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == LayerId::Audio)
                .unwrap()
                .header
                .collapsed = false;
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Waveform;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            v.prepare_spectrogram(v.width(), 1.0, cx);
            assert!(v.spectrogram.borrow().images(LayerId::Audio).is_empty());
            let token = v.import.begin();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            v.prepare_spectrogram(v.width(), 1.0, cx);
            assert!(v.spectrogram.borrow().images(LayerId::Audio).is_empty());
            v.finish_import(
                token,
                Ok(next.source.clone()),
                std::time::Duration::ZERO,
                cx,
            );
        })
    });
    settle(&view, cx);
    view.read_with(cx, |v, _| {
        let c = v.spectrogram.borrow();
        assert!(!c.images(LayerId::Audio).is_empty());
        assert_ne!(c.images(LayerId::Audio)[0].image.id, times[0].2);
    });
}
