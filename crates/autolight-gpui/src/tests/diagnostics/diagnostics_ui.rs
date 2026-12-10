use super::*;
use crate::{
    diagnostics::{capture::Outcome, chart::ChartId},
    layers::{LayerId, LayerKind},
    tests::support::{import_tone, setup},
};
use gpui_kit::{Entity, TestAppContext, test::TestWindowExt};
fn open(
    view: &Entity<Workspace>,
    cx: &mut gpui_kit::VisualTestContext,
) -> (AnyWindowHandle, Entity<DiagnosticsWindow>) {
    let handle = cx.update(|w, cx| view.update(cx, |v, cx| v.open_diagnostics(w, cx).unwrap()));
    let entity = handle
        .downcast::<gpui_kit::base::Root>()
        .unwrap()
        .update(cx, |root, _, _| {
            root.view().clone().downcast::<DiagnosticsWindow>().unwrap()
        })
        .unwrap();
    handle.update(cx, |_, w, cx| w.render_frame(cx)).unwrap();
    (handle, entity)
}
#[gpui_kit::test]
fn diagnostics_window_singleton_keeps_transport_view_and_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let before = view.read_with(cx, |v, _| {
        (
            v.playback.desired().revision,
            v.viewport,
            v.history.step_counts(),
        )
    });
    let (handle, entity) = open(&view, cx);
    let again = cx.update(|w, cx| view.update(cx, |v, cx| v.open_diagnostics(w, cx).unwrap()));
    assert_eq!(handle.window_id(), again.window_id());
    view.read_with(cx, |v, _| {
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.history.step_counts(), before.2);
        assert!(v.perf.borrow().capture.enabled);
    });
    handle.update(cx, |_, w, _| w.remove_window()).unwrap();
    drop(entity);
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.perf.borrow().capture.enabled));
    let (_, entity) = open(&view, cx);
    entity.read_with(cx, |v, _| assert!(!v.metrics.borrow().capture.paused));
}
#[gpui_kit::test]
fn diagnostics_window_records_real_full_and_cached_jobs_with_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    let long_name = "LongUnbrokenEnergyName".repeat(5);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.rename(LayerId::Energy, &long_name).unwrap();
            import_tone(v);
            v.add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    // The first run scans PCM; explicitly re-running the same audio reuses measurements.
    cx.update(|w, cx| view.update(cx, |v, cx| v.analyze_energy(w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let metrics = v.perf.borrow();
        assert!(
            metrics
                .capture
                .runs
                .iter()
                .any(|r| r.kind == "Energy" && r.mode == "Full" && r.outcome == Outcome::Published)
        );
        assert!(metrics.capture.runs.iter().any(|r| r.kind == "Energy"
            && r.mode == "Cached features"
            && r.outcome == Outcome::Published));
        assert!(metrics.capture.runs.iter().any(|r| r.kind == "Regions"
            && r.mode == "Cached inputs"
            && r.outcome == Outcome::Published));
        for r in &metrics.capture.runs {
            assert!(!r.settings.is_empty());
            assert!(r.total_ms >= r.work_ms.unwrap_or(0.0));
        }
    });
    entity.update(cx, |v, cx| v.tick(cx));
    entity.read_with(cx, |v, _| {
        let json = serde_json::to_value(v.report()).unwrap();
        assert!(!json["capture"]["runs"].as_array().unwrap().is_empty());
        assert!(
            json["resources"]["process"]["resident_bytes"]
                .as_u64()
                .unwrap()
                > 0
        );
        assert!(v.readings.layers.iter().any(|l| l.kind == "Regions"));
    });
    entity.update(cx, |v, _| {
        v.selected_processing = Some(("Energy".into(), "Full".into(), LayerId::Energy.key()));
    });
    let secondary = gpui_kit::VisualTestContext::from_window(handle, cx);
    secondary.simulate_resize(gpui_kit::size(px(620.0), px(420.0)));
    handle
        .update(cx, |_, w, cx| {
            w.click("performance-tab-1", cx);
            w.render_frame(cx);
            let page = w.find("performance-content").bounds();
            let plot = w.find("trend-plot-Work duration (ms)").bounds();
            assert!(
                plot.size.width > px(100.0) && plot.size.height > px(20.0),
                "Readable processing chart: {plot:?}"
            );
            let title = w.find("trend-title").bounds();
            let latest = w.find("trend-latest").bounds();
            assert!(title.right() <= latest.left() && latest.right() <= page.right());
            for name in [
                "Queue",
                "Work",
                "Publish",
                "Total",
                "First draw",
                "Work p95",
            ] {
                let b = w.find(format!("processing-metric-{name}")).bounds();
                assert!(
                    b.size.height > px(20.0)
                        && b.bottom() <= page.bottom()
                        && b.right() <= page.right(),
                    "Contained {name}"
                );
            }
            for id in ["processing-run-scroll", "processing-active-scroll"] {
                let b = w.find(id).bounds();
                assert!(b.size.height > px(20.0) && b.bottom() <= page.bottom());
            }
        })
        .unwrap();
}
#[gpui_kit::test]
fn diagnostics_window_pause_reset_and_close_reopen_start_fresh(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    view.update(cx, |v, _| {
        v.perf.borrow_mut().capture.sample("Main draw ms", 5.0)
    });
    entity.update(cx, |v, cx| v.tick(cx));
    handle
        .update(cx, |_, w, cx| {
            w.click("performance-pause", cx);
            w.click("performance-reset", cx);
        })
        .unwrap();
    entity.read_with(cx, |v, _| {
        assert!(
            v.metrics.borrow().capture.series.is_empty(),
            "Reset while paused clears visible capture"
        )
    });
    handle.update(cx, |_, w, _| w.remove_window()).unwrap();
    drop(entity);
    cx.run_until_parked();
    let (_, entity) = open(&view, cx);
    entity.read_with(cx, |v, _| {
        assert!(
            !v.metrics.borrow().capture.paused,
            "reopening starts capture"
        )
    });
}
#[gpui_kit::test]
fn diagnostics_window_controls_and_tabs_fit_minimum_width(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, _entity) = open(&view, cx);
    let secondary = gpui_kit::VisualTestContext::from_window(handle, cx);
    secondary.simulate_resize(gpui_kit::size(px(620.0), px(420.0)));
    handle
        .update(cx, |_, w, cx| {
            w.render_frame(cx);
            let bounds = w.find("performance-window").bounds();
            for key in [
                "performance-pause",
                "performance-reset",
                "performance-export",
                "performance-tab-3",
            ] {
                let b = w.find(key).bounds();
                assert!(b.right() <= bounds.right() && b.left() >= bounds.left());
            }
            for tab in 0..4 {
                w.click(format!("performance-tab-{tab}"), cx);
                w.render_frame(cx);
                assert!(w.find("performance-content").bounds().size.height > px(100.0));
            }
        })
        .unwrap();
}

#[gpui_kit::test]
fn diagnostics_disabled_capture_does_not_evaluate_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.read_with(cx, |v, _| {
        assert!(
            v.diagnostic_span(
                LayerId::Energy,
                "Energy",
                "Cached inputs",
                || panic!("disabled capture formats no settings"),
                None
            )
            .is_none()
        )
    });
}

#[gpui_kit::test]
fn diagnostics_reset_paused_clears_audio_session_measurements(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    entity.update(cx, |v, cx| {
        v.set_paused(true, cx);
        v.readings.audio.eq_controls = 12;
        v.readings.audio.eq_last_us = Some(1000);
        v.readings.audio.eq_max_us = Some(2000);
        v.readings.audio.capture_drops = 8;
        v.readings.audio.stream_errors = 3;
        v.readings.audio.last_error = Some("Previous session".into());
        v.reset(cx);
    });
    entity.read_with(cx, |v, _| {
        let a = &v.readings.audio;
        assert_eq!((a.eq_controls, a.capture_drops, a.stream_errors), (0, 0, 0));
        assert!(a.eq_last_us.is_none() && a.eq_max_us.is_none() && a.last_error.is_none());
        assert!(v.report().unix_ms > 0);
    });
}

#[gpui_kit::test]
fn diagnostics_reports_unavailable_audio_and_each_processor_failure(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    let harmonic = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let harmonic = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            v.jobs.get_mut(&LayerId::Beats).unwrap().message =
                Some("Beat model unavailable".into());
            v.jobs.get_mut(&LayerId::OnsetStrength).unwrap().message =
                Some("Onset analysis failed".into());
            v.jobs.get_mut(&LayerId::Sections).unwrap().message =
                Some("Sections analysis failed".into());
            v.select_layer(LayerId::Energy, w, cx);
            v.numeric_controls_mut(LayerId::Energy).unwrap().error =
                Some("Invalid energy setting".into());
            harmonic
        })
    });
    entity.update(cx, |v, cx| {
        // Sample the worker error before the next main-window presentation refresh.
        view.update(cx, |v, _| {
            let source = v
                .resolve_source(crate::processing::inputs::audio::AudioInput::Original)
                .unwrap();
            let mut cache = v.spectrogram.borrow_mut();
            cache.request(
                vec![crate::timeline::spectrogram::cache::ViewRequest {
                    layer: LayerId::Audio,
                    source,
                    settings: Default::default(),
                    height: 64,
                    scale_bits: 1.0_f32.to_bits(),
                }],
                &v.viewport,
                v.width(),
            );
            let work = cache.next_spectral().unwrap();
            cache.finish_spectral(&work, Err("Spectrogram read failed".into()));
        });
        v.tick(cx);
    });
    entity.read_with(cx, |v, _| {
        let report = &v.readings;
        assert_ne!(
            report
                .layers
                .iter()
                .find(|l| l.name == view.read_with(cx, |v, _| v.layers.name(harmonic)))
                .unwrap()
                .state,
            "Ready"
        );
        for message in [
            "Beat model unavailable",
            "Onset analysis failed",
            "Sections analysis failed",
            "Invalid energy setting",
            "Spectrogram read failed",
        ] {
            assert!(
                report
                    .layers
                    .iter()
                    .any(|l| l.error.as_deref() == Some(message)),
                "Missing {message}"
            );
        }
    });
}

#[gpui_kit::test]
fn diagnostics_reopening_from_its_own_window_keeps_the_session(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    view.update(cx, |v, _| {
        v.perf.borrow_mut().capture.event("Retain this session")
    });
    handle
        .update(cx, |_, w, cx| {
            let action = super::super::workspace::OpenDiagnostics;
            assert!(w.is_action_available(&action, cx));
            w.dispatch_action(Box::new(action), cx);
        })
        .unwrap();
    cx.run_until_parked();
    entity.read_with(cx, |v, _| {
        assert!(
            v.metrics
                .borrow()
                .capture
                .events
                .iter()
                .any(|e| e.message == "Retain this session")
        )
    });
}

#[gpui_kit::test]
fn diagnostics_eq_request_keeps_its_pre_schedule_timestamp(cx: &mut TestAppContext) {
    use crate::layers::Placement;
    use crate::processing::eq::settings::EqSettings;
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    let (id, requested) = cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::import_tone(v);
            let id = v
                .layers
                .insert(
                    LayerKind::FrequencyFilter,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None,
                    },
                )
                .unwrap();
            v.install_layer(id, None);
            v.request_frequency_filter(id, EqSettings::default(), false, cx)
                .unwrap();
            (id, v.jobs.eq_requested_at(id).unwrap())
        })
    });
    assert!(view.read_with(cx, |v, _| { v.jobs.get(&id).unwrap().token().is_none() }));
    view.update(cx, |v, cx| {
        v.request_frequency_filter(id, EqSettings::default(), true, cx)
            .unwrap()
    });
    cx.run_until_parked();
    entity.read_with(cx, |v, _| {
        let metrics = v.metrics.borrow();
        let run = metrics
            .capture
            .runs
            .iter()
            .find(|r| r.layer == id.key() && r.kind == "EQ render")
            .unwrap();
        assert_eq!(run.outcome, Outcome::Published);
        assert!(run.queue_ms.is_some());
        assert!(run.total_ms <= requested.elapsed().as_secs_f64() * 1000.0);
    });
}

#[gpui_kit::test]
fn diagnostics_pending_eq_across_pause_excludes_the_previous_epoch(cx: &mut TestAppContext) {
    use crate::layers::Placement;
    use crate::processing::eq::settings::EqSettings;
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    let (id, boundary) = cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::import_tone(v);
            let id = v
                .layers
                .insert(
                    LayerKind::FrequencyFilter,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None,
                    },
                )
                .unwrap();
            v.install_layer(id, None);
            v.request_frequency_filter(id, EqSettings::default(), false, cx)
                .unwrap();
            let mut metrics = v.perf.borrow_mut();
            metrics.capture.event("Before pause");
            (id, metrics.capture.events.back().unwrap().at_s)
        })
    });
    entity.update(cx, |v, cx| {
        v.set_paused(true, cx);
        v.set_paused(false, cx);
    });
    view.update(cx, |v, cx| {
        v.request_frequency_filter(id, EqSettings::default(), true, cx)
            .unwrap()
    });
    cx.run_until_parked();
    entity.read_with(cx, |v, _| {
        let metrics = v.metrics.borrow();
        let run = metrics
            .capture
            .runs
            .iter()
            .find(|r| r.layer == id.key() && r.kind == "EQ render")
            .unwrap();
        assert_eq!(run.outcome, Outcome::Published);
        assert!(run.at_s >= boundary, "Request begins in the resumed epoch");
    });
}

#[gpui_kit::test]
fn diagnostics_live_samples_stay_current_through_render_pause_and_export(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    cx.run_until_parked();
    let report_time = entity.read_with(cx, |v, _| serde_json::to_value(&v.readings).unwrap());
    let injected_at = view.update(cx, |v, _| {
        let mut metrics = v.perf.borrow_mut();
        metrics.capture.sample("Main draw ms", 8.0);
        metrics.capture.series["Main draw ms"]
            .back()
            .unwrap()
            .seconds
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    // A parent render must not replace a fresh chart with its older resource snapshot.
    handle.update(cx, |_, w, cx| w.render_frame(cx)).unwrap();
    entity.read_with(cx, |v, cx| {
        assert_eq!(serde_json::to_value(&v.readings).unwrap(), report_time);
        let chart = v.charts[&ChartId::Series("Main draw ms")].read(cx);
        // Real draw measurements may also arrive; the injected sample must survive.
        assert!(
            chart
                .motion
                .data
                .iter()
                .any(|p| p.seconds == injected_at && p.value == 8.0)
        );
        assert_eq!(
            chart.motion.positions(Instant::now()).last().unwrap().0,
            1.0
        );
        assert!(!chart.motion.animating(Instant::now()));
    });
    // Newer draw measurements are legitimate before pausing/exporting.
    let newer_at = view.update(cx, |v, _| {
        let mut metrics = v.perf.borrow_mut();
        metrics.capture.sample("Main draw ms", 3.0);
        metrics.capture.series["Main draw ms"]
            .back()
            .unwrap()
            .seconds
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.json");
    entity.update(cx, |v, cx| {
        v.set_paused(true, cx);
        v.export(cx);
    });
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for (seconds, value) in [(injected_at, 8.0), (newer_at, 3.0)] {
        assert_eq!(
            report["capture"]["series"]["Main draw ms"]
                .as_array()
                .and_then(|points| {
                    points.iter().find(|point| {
                        point["seconds"]
                            .as_f64()
                            .is_some_and(|at| (at - seconds).abs() < 1e-9)
                    })
                })
                .and_then(|point| point["value"].as_f64()),
            Some(value)
        );
    }
}

#[gpui_kit::test]
fn diagnostics_dashboard_charts_and_log_panels_fit_without_page_scrolling(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    let secondary = gpui_kit::VisualTestContext::from_window(handle, cx);
    secondary.simulate_resize(gpui_kit::size(px(620.0), px(420.0)));
    view.update(cx, |v,_| {
        let mut m=v.perf.borrow_mut();
        for _ in 0..140 {m.capture.event("A long diagnostic event that belongs in the event panel rather than expanding the dashboard");}
        m.capture.sample("Main FPS",30.0);
        m.capture.sample("Main FPS",60.0);
    });
    entity.update(cx, |v, cx| v.tick(cx));
    handle
        .update(cx, |_, w, cx| {
            w.render_frame(cx);
            let page = w.find("performance-content").bounds();
            for title in [
                "Frame rate",
                "Draw",
                "Frame interval",
                "Input → paint",
                "CPU · 100% = 1 core",
                "Memory",
            ] {
                let b = w.find(format!("trend-plot-{title}")).bounds();
                assert!(
                    b.size.width > px(100.0) && b.size.height > px(20.0),
                    "Readable {title}"
                );
                assert!(
                    b.bottom() <= page.bottom() && b.right() <= page.right(),
                    "Contained {title}"
                );
            }
            for (tab, ids) in [
                (1, ["processing-run-scroll", "processing-active-scroll"]),
                (3, ["diagnostic-layer-scroll", "diagnostic-event-scroll"]),
            ] {
                w.click(format!("performance-tab-{tab}"), cx);
                w.render_frame(cx);
                for id in ids {
                    let b = w.find(id).bounds();
                    assert!(
                        b.size.height > px(20.0) && b.bottom() <= page.bottom(),
                        "Contained {id}"
                    );
                }
            }
        })
        .unwrap();
}

#[gpui_kit::test]
fn diagnostics_dashboard_hover_emphasizes_the_measured_value_and_keeps_export_raw(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    view.update(cx, |v, _| {
        v.perf.borrow_mut().capture.sample("Main FPS", 30.0);
        v.perf.borrow_mut().capture.sample("Main FPS", 60.0);
    });
    entity.update(cx, |v, cx| v.tick(cx));
    let before = entity.read_with(cx, |v, _| {
        serde_json::to_value(&v.metrics.borrow().capture.series["Main FPS"]).unwrap()
    });
    handle
        .update(cx, |_, w, cx| {
            w.render_frame(cx);
            let b = w.find("trend-plot-Frame rate").bounds();
            w.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
                    position: b.center(),
                    ..Default::default()
                }),
                cx,
            );
            w.render_frame(cx);
            assert!(
                w.find("trend-hover-value").bounds().size.height
                    > w.find("trend-hover-time").bounds().size.height
            );
        })
        .unwrap();
    entity.read_with(cx, |v, _| {
        assert_eq!(
            before,
            serde_json::to_value(&v.metrics.borrow().capture.series["Main FPS"]).unwrap()
        )
    });
}

#[gpui_kit::test]
fn stem_retention_tracks_current_undo_and_redo_without_copying_audio(cx: &mut TestAppContext) {
    use crate::processing::stem_separation::Model;
    use crate::processing::stem_separation::StemAudio;
    use crate::processing::stem_separation::StemSet;
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let (_dir, mut source) = crate::tests::support::pcm_fixture(2, 32);
    let (_original_dir, original) = crate::tests::support::pcm_fixture(2, 32);
    source.path = original.path.clone();
    source.version = original.version.clone();
    let source = Arc::new(source);
    let original = Arc::new(original);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, original.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, w, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                Model::ScnetSmall,
                "test",
                vec![StemAudio {
                    id: "drums",
                    source: source.clone(),
                }],
            ));
            assert!(v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx));
            v.record_history(cx);
            for i in 0..100 {
                v.layers.rename(id, &format!("Stem {i}")).unwrap();
                v.record_history(cx);
            }
            let r = collect(v, Default::default(), cx).resources.stems;
            assert_eq!((r.sets, r.history_only_sets, r.pcm_bytes), (1, 0, 256));
            v.undo_document(false, w, cx);
            v.undo_document(false, w, cx);
            assert_eq!(
                collect(v, Default::default(), cx).resources.stems.pcm_bytes,
                256
            );
            assert!(v.history.stem_sets().count() > 1);
            v.remove_layer(id, w, cx);
            let r = collect(v, Default::default(), cx).resources.stems;
            assert_eq!(
                (r.sets, r.history_only_sets, r.history_only_pcm_bytes),
                (1, 1, 256)
            );
            v.history.clear();
            assert_eq!(
                collect(v, Default::default(), cx).resources.stems.pcm_bytes,
                0
            );
        })
    });
}

#[gpui_kit::test]
fn stem_stage_dashboard_shows_runtime_chunks_and_bounded_stage_summary(cx: &mut TestAppContext) {
    use crate::processing::stem_separation::Trace;
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    view.update(cx, |v, _| {
        let mut metrics = v.perf.borrow_mut();
        let mut span = metrics
            .capture
            .begin(
                "Stem separation",
                "Model",
                "stem",
                "Drums",
                "drums",
                Some(60.0),
            )
            .unwrap();
        let trace = metrics.capture.observe_stem(&mut span);
        crate::diagnostics::capture::Span::measure(Some(&span), || {
            trace.runtime("Core ML");
            for phase in [
                "Model queue",
                "Resources",
                "Model setup",
                "Preparation",
                "Chunks",
                "Finalization",
                "Mix",
            ] {
                Trace::measure(Some(&trace), phase, || {});
            }
            trace.chunks(3, 3);
            trace.finish();
        });
        metrics
            .capture
            .finish(span, crate::diagnostics::capture::Outcome::Published);
    });
    entity.update(cx, |v, cx| v.tick(cx));
    let secondary = gpui_kit::VisualTestContext::from_window(handle, cx);
    secondary.simulate_resize(gpui_kit::size(px(620.0), px(420.0)));
    handle
        .update(cx, |_, w, cx| {
            w.click("performance-tab-1", cx);
            w.render_frame(cx);
            let summary = w.find("stem-stage-summary").bounds();
            let page = w.find("performance-content").bounds();
            let box_bounds = w.find("processing-active-scroll").bounds();
            assert!(summary.size.height > px(0.0) && box_bounds.bottom() <= page.bottom());
            assert!(w.find("trend-plot-Work duration (ms)").bounds().size.height >= px(20.0));
        })
        .unwrap();
}

#[gpui_kit::test]
#[ignore = "frozen release diagnostic renderer comparison"]
fn diagnostics_chart_render_comparison(cx: &mut TestAppContext) {
    use crate::diagnostics::{
        capture::Point,
        chart::{TrendChart, Unit},
    };
    use crate::tests::support::measure::measure;
    use std::time::Instant;
    cx.update(gpui_kit::init);
    let mut chart = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|_| TrendChart::new("Probe", Unit::Ms));
        chart = Some(entity.clone());
        gpui_kit::base::Root::new(entity, window, cx)
    });
    let chart = chart.unwrap();
    cx.simulate_resize(gpui_kit::size(px(320.0), px(160.0)));
    for count in [0, 1, 128, 512, 4096] {
        let data: Vec<_> = (0..count)
            .map(|i| Point {
                seconds: i as f64 * 0.017 + (i % 7) as f64 * 0.001,
                value: 50.0 + (i as f64 * 0.1).sin() * 40.0,
            })
            .collect();
        chart.update(cx, |v, cx| {
            let now = Instant::now();
            v.set_values(data.clone(), now);
            v.motion.pause(true, now);
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..8 {
                w.render_frame(cx);
            }
            for id in ["trend-title", "trend-latest", "trend-plot-Probe"] {
                let item = w.find(id);
                eprintln!(
                    "CHART_GEOMETRY {count} {id} {:?} {:?}",
                    item.bounds(),
                    item.label()
                );
            }
            measure(&format!("chart-{count}-paused"), 64, || w.render_frame(cx));
            if count > 0 {
                let bounds = w.find("trend-plot-Probe").bounds();
                w.dispatch_event(
                    gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
                        position: bounds.center(),
                        ..Default::default()
                    }),
                    cx,
                );
                w.render_frame(cx);
                for id in ["trend-hover-value", "trend-hover-time"] {
                    let item = w.find(id);
                    eprintln!(
                        "CHART_GEOMETRY {count} {id} {:?} {:?}",
                        item.bounds(),
                        item.label()
                    );
                }
                measure(&format!("chart-{count}-hover"), 64, || w.render_frame(cx));
            }
        });
        if count >= 128 {
            let mut data = data;
            chart.update(cx, |v, _| v.motion.pause(false, Instant::now()));
            cx.update(|w, cx| {
                let mut next = count as f64 * 0.02;
                measure(&format!("chart-{count}-live"), 64, || {
                    data.rotate_left(1);
                    next += 0.02;
                    *data.last_mut().unwrap() = Point {
                        seconds: next,
                        value: 50.0 + next.sin() * 40.0,
                    };
                    chart.update(cx, |v, cx| {
                        v.set_values(data.clone(), Instant::now());
                        cx.notify();
                    });
                    w.render_frame(cx);
                });
            });
        }
    }
}

#[gpui_kit::test]
fn diagnostics_chart_exposes_painted_axes_to_accessibility(cx: &mut TestAppContext) {
    use crate::diagnostics::{
        capture::Point,
        chart::{TrendChart, Unit},
    };
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let chart = cx.new(|_| {
            let mut chart = TrendChart::new("Duration", Unit::Ms);
            chart.set_values(
                vec![
                    Point {
                        seconds: 10.0,
                        value: 2.0,
                    },
                    Point {
                        seconds: 20.0,
                        value: 4.0,
                    },
                ],
                std::time::Instant::now(),
            );
            chart
        });
        gpui_kit::base::Root::new(chart, window, cx)
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        let chart = w.find("trend-chart");
        assert_eq!(
            chart.role(),
            Some(gpui_kit::accesskit::Role::GraphicsDocument)
        );
        let description = chart
            .label()
            .expect("painted axis labels remain accessible");
        assert!(description.contains("Duration; latest 4.00 ms"));
        assert!(description.contains("Capture time: 10.0s to 20.0s"));
        assert!(description.contains("value: 0.0 to 5.0"));
    });
}

#[gpui_kit::test]
#[ignore = "serial frozen dashboard polling comparison"]
fn diagnostics_poll_comparison(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    cx.run_until_parked();
    for count in [0, 512] {
        view.update(cx, |v, _| {
            let mut m = v.perf.borrow_mut();
            m.capture.reset();
            for i in 0..count {
                let span = m
                    .capture
                    .begin(
                        "Energy",
                        "Cached inputs",
                        "energy",
                        "Long layer name",
                        "RMS · Time 0.05 s",
                        Some(180.0),
                    )
                    .unwrap();
                crate::diagnostics::capture::Span::measure(Some(&span), || ());
                m.capture.finish(span, Outcome::Published);
                for series in 0..24 {
                    m.capture
                        .sample(&format!("Polling series {series}"), i as f64);
                }
            }
        });
        entity.update(cx, |v, cx| {
            measure(&format!("diagnostics-poll-{count}"), 32, || v.tick(cx));
        });
    }
}

#[gpui_kit::test]
fn diagnostics_poll_borrows_history_without_building_an_export_snapshot(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, entity) = open(&view, cx);
    cx.run_until_parked();
    view.update(cx, |v, _| {
        let mut metrics = v.perf.borrow_mut();
        for i in 0..512 {
            metrics.capture.sample("Main draw ms", i as f64);
        }
    });
    entity.update(cx, |v, cx| {
        let before = v.metrics.borrow().capture.snapshots.get();
        v.tick(cx);
        assert_eq!(
            v.metrics.borrow().capture.snapshots.get(),
            before,
            "ordinary dashboard polling must not clone the capture into an export report"
        );
    });
}

#[gpui_kit::test]
fn diagnostics_pause_freezes_active_jobs_and_their_summary(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (handle, entity) = open(&view, cx);
    cx.run_until_parked();
    view.update(cx, |v, _| {
        v.perf
            .borrow_mut()
            .capture
            .begin("Energy", "Full", "energy", "Pending", "RMS", Some(180.0))
            .unwrap();
    });
    entity.update(cx, |v, cx| {
        v.tick(cx);
        assert_eq!(v.active.len(), 1);
        v.tab = 1;
        v.set_paused(true, cx);
    });
    handle
        .update(cx, |_, w, cx| {
            w.render_frame(cx);
            assert_eq!(
                w.find("diagnostic-metric-Active").label(),
                Some("Active: 1")
            );
        })
        .unwrap();
}
