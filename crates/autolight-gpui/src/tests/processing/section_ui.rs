use crate::{
    layers::{LayerId, LayerKind},
    processing::section_detection::{
        SectionAnalysis,
        dsp::{Profile, Settings},
    },
    tests::support::setup,
};
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, test::TestWindowExt};
use std::sync::Arc;
fn output() -> SectionAnalysis {
    let profile = Arc::new(Profile {
        levels_db: vec![-20.0; 200],
        sonara_boundaries: None,
        features: vec![[0.0; 25]; 200],
        step_seconds: 0.5,
        duration: 100.0,
    });
    let mut output = SectionAnalysis::derive(
        profile,
        Settings::default(),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    output.starts = vec![0.0, 20.0, 40.0, 70.0];
    output
}

#[gpui_kit::test]
fn section_drag_with_compact_neighbors_is_safe(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = crate::tests::support::metadata_source("compact-sections.wav");

            v.sources.set_original(0, source);
            let mut result = output();
            result.starts = vec![0.0, 40.0_f32.next_down(), 40.0, 40.0_f32.next_up()];
            let before = result.starts.clone();
            v.layers
                .sections_result_mut(&LayerId::Sections)
                .unwrap()
                .output = Some(Arc::new(result));
            v.select_layer(LayerId::Sections, w, cx);
            let origin = point(
                v.timeline_bounds.left() + px(100.0),
                v.timeline_bounds.center().y,
            );
            v.begin_section_boundary_drag(LayerId::Sections, 2, origin, w, cx);
            assert!(v.event_drag.is_some());
            v.preview_event_drag(point(origin.x + px(20.0), origin.y), cx);
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                before
            );
            v.cancel_event_drag();
        });
    });
}

#[gpui_kit::test]
fn section_algorithm_choice_updates_local_cache_and_keeps_authored_provenance(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
    });
    view.update(cx, |v, cx| {
        let token = v.begin_job(LayerId::Sections).unwrap();
        let mut result = output();
        result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
        v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|window, cx| window.click("select-layer-sections", cx));
    let original = view.read_with(cx, |v, _| {
        v.layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.accept_event(window, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .processor
                    .as_ref(),
                "Timbre / harmony novelty"
            );
        })
    });
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.duplicate_layer(LayerId::Sections, window, cx).unwrap()
        })
    });
    cx.update(|window, cx| window.click("section-algorithm-button", cx));
    cx.update(|window, cx| window.click("section-algorithm-1", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let result = v
            .layers
            .sections_result(&second)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(result.settings.description().contains("Energy changes"));
        assert!(Arc::ptr_eq(
            result.scores.profile(),
            original.scores.profile()
        ));
        assert!(Arc::ptr_eq(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &original
        ));
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(second, 10.0 * v.viewport.pixels_per_second, window, cx);
            v.accept_event(window, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[1]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .processor
                    .as_ref(),
                "Energy changes"
            );
        })
    });
}

#[gpui_kit::test]
fn section_selector_exposes_all_detectors_and_validates_only_their_active_controls(
    cx: &mut TestAppContext,
) {
    use crate::processing::section_detection::dsp::Algorithm;
    let (view, cx, _) = setup(cx);
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    view.update(cx, |v, cx| {
        v.sources.set_original(0, Arc::new(source));
        let token = v.begin_job(LayerId::Sections).unwrap();
        let mut result = output();
        result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
        v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|window, cx| window.click("select-layer-sections", cx));
    for index in [2, 3, 0, 1] {
        cx.update(|window, cx| window.click("section-algorithm-button", cx));
        cx.update(|window, cx| window.click(format!("section-algorithm-{index}"), cx));
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.layers.sections(LayerId::Sections).unwrap().algorithm,
                Algorithm::ALL[index]
            );
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
                    .algorithm,
                Algorithm::TimbreHarmony
            );
        });
    }
    cx.update(|window, cx| window.click("section-algorithm-button", cx));
    cx.update(|window, cx| window.click("section-algorithm-2", cx));
    cx.update(|_window, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Sections, "groups", 1.0, cx);
            v.queue_live_update(v.layers.selected, true, cx).ok();
            assert_eq!(
                v.numeric_controls_for(LayerId::Sections).unwrap()["groups"].value(cx),
                2.0
            );
            assert!(
                v.numeric_controls_for(LayerId::Sections)
                    .unwrap()
                    .error
                    .is_none()
            );
            v.set_numeric_value(LayerId::Sections, "groups", 3.0, cx);
            // Dormant controls must not prevent spectral analysis.
            v.set_numeric_value(LayerId::Sections, "sensitivity", f32::NAN, cx);
            v.queue_live_update(v.layers.selected, true, cx).ok();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings
                .algorithm,
            Algorithm::Spectral
        );
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings
                .groups,
            3
        );
    });
    cx.update(|window, cx| window.click("section-algorithm-button", cx));
    cx.update(|window, cx| window.click("section-algorithm-3", cx));
    cx.update(|window, cx| window.click("layer-analyze", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings
                .algorithm,
            Algorithm::Sonara,
            "{:?}",
            v.jobs.get(&LayerId::Sections).unwrap().message
        );
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts,
            vec![0.0]
        );
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .scores
                .profile()
                .duration,
            v.sources.original_source().unwrap().duration_seconds()
        );
    });
}

#[gpui_kit::test]
fn section_acceptance_distinguishes_applied_algorithms_with_the_same_boundaries(
    cx: &mut TestAppContext,
) {
    use crate::annotations::events::EventSelection;
    use crate::processing::section_detection::dsp::Algorithm;
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Sections).unwrap();
            let mut result = output();
            result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
            v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
                v.sections_result_mut(&id)
            });
            v.select_layer(LayerId::Sections, window, cx);
            let mut selection = EventSelection::single(
                LayerId::Sections,
                v.layers.sections_result(&LayerId::Sections).unwrap().run,
                0,
            );
            selection.ranges = Arc::new(std::iter::once(0..2).collect());
            v.layers.event = Some(selection);
            v.record_history(cx);
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
            v.select_layer(LayerId::Sections, window, cx);
            let mut next = output();
            next.settings.algorithm = Algorithm::Energy;
            let token = v.begin_job(LayerId::Sections).unwrap();
            v.publish_result(LayerId::Sections, &token, Ok(next), |v, id| {
                v.sections_result_mut(&id)
            });
            let mut selection = EventSelection::single(
                LayerId::Sections,
                v.layers.sections_result(&LayerId::Sections).unwrap().run,
                0,
            );
            selection.ranges = Arc::new(std::iter::once(0..2).collect());
            v.layers.event = Some(selection);
            assert_eq!(v.accepted_selected_count(), 0);
            assert!(!v.event_accepted(LayerId::Sections, 20.0));
            v.record_history(cx);
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 4);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[2]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .processor
                    .as_ref(),
                "Energy changes"
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .processor
                    .as_ref(),
                "Timbre / harmony novelty"
            );
            v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        })
    });
}
#[gpui_kit::test]
fn section_button_analyzes_imported_audio_and_cached_settings_are_independent(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    view.update(cx, |v, cx| {
        v.sources.set_original(0, Arc::new(source));
        v.history_changed(cx);
    });
    cx.update(|window, cx| window.click("select-layer-sections", cx));
    cx.update(|window, cx| window.click("layer-analyze", cx));
    cx.run_until_parked();
    let original = view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&LayerId::Sections).unwrap().token().is_none());
        assert_eq!(v.layers.sections_result(&LayerId::Sections).unwrap().run, 1);
        v.layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .expect("Sections button must publish output")
    });
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.duplicate_layer(LayerId::Sections, window, cx).unwrap()
        })
    });
    cx.update(|_window, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(second, "minimum", 16.0, cx);
            v.queue_live_update(v.layers.selected, true, cx).ok();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let own = v
            .layers
            .sections_result(&second)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(own.settings.minimum_seconds, 16.0);
        assert!(Arc::ptr_eq(own.scores.profile(), original.scores.profile()));
        assert!(Arc::ptr_eq(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &original
        ));
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(second).unwrap();
            v.remove_layer(second, window, cx);
            assert!(token.load(std::sync::atomic::Ordering::Relaxed));
            assert!(v.layers.sections_result(&second).is_none());
            let id = v.add_layer(LayerKind::Sections, window, cx).unwrap();
            assert_ne!(id, second);
            assert!(v.layers.sections_result(&id).unwrap().output.is_none());
        })
    });
}
#[gpui_kit::test]
fn regions_select_by_interior_accept_full_ranges_and_keep_normal_cue_history(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        let t = v.begin_job(LayerId::Sections).unwrap();
        v.publish_result(LayerId::Sections, &t, Ok(output()), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            assert_eq!(
                v.event_selection().unwrap().indices().collect::<Vec<_>>(),
                vec![1]
            );
            v.layers.test_record_mut(v.layers.selected).unwrap().label = "Verse".into();
            v.record_history(cx);
            v.accept_event(window, cx);
            let cue = &v.layers.active_cues().unwrap().items()[0];
            assert_eq!((cue.start_frame, cue.end_frame), (2000, 4000));
            assert_eq!(cue.name, "Verse");
            let provenance = cue.provenance.as_ref().unwrap();
            assert_eq!(provenance.layer.as_deref(), Some("sections"));
            assert_eq!(provenance.processor.as_ref(), "Timbre / harmony novelty");
            assert!(provenance.settings.is_some());
            v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            v.select_layer(LayerId::Sections, window, cx);
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.record_history(cx);
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            v.select_event_at(
                LayerId::Sections,
                80.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.record_history(cx);
            v.accept_event(window, cx);
            assert_eq!(
                (
                    v.layers.active_cues().unwrap().items()[1].start_frame,
                    v.layers.active_cues().unwrap().items()[1].end_frame
                ),
                (7000, 10000)
            );
        })
    });
}
#[gpui_kit::test]
fn dragging_section_boundary_commits_or_cancels_without_gaps_or_crossing_neighbors(
    cx: &mut TestAppContext,
) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, cx| {
        let t = v.begin_job(LayerId::Sections).unwrap();
        v.publish_result(LayerId::Sections, &t, Ok(output()), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|window, cx| window.click("select-layer-sections", cx));
    cx.run_until_parked();
    let at = |seconds: f64, cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| {
            let row = window.find("lane-sections").bounds();
            point(
                bounds.left() + px((seconds * view.read(cx).viewport.pixels_per_second) as f32),
                row.top() + px(18.0),
            )
        })
    };
    let from = at(20.0, cx);
    let to = at(25.0, cx);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!(
            (v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts[1]
                - 25.0)
                .abs()
                < 0.05
        );
    });
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts[1],
            20.0
        );
        assert!(v.event_drag.is_none());
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.sections_result(&LayerId::Sections).unwrap().run, 2);
        let o = v
            .layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!((o.starts[1] - 25.0).abs() < 0.05);
        assert_eq!(o.range(0).unwrap().1, o.range(1).unwrap().0);
    });
    cx.update(|window, cx| view.update(cx, |v, cx| v.merge_section_previous(window, cx)));
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts,
            vec![0.0, 40.0, 70.0]
        );
        assert_eq!(v.event_selection().unwrap().anchor, 0);
    });
}

#[gpui_kit::test]
fn history_ui_section_boundary_and_merge_edits_undo_in_order(cx: &mut TestAppContext) {
    use crate::app::workspace::RedoCue;
    use crate::app::workspace::UndoCue;
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
        v.record_history(cx);
        v.layers.rename(LayerId::Sections, "Structure").unwrap();
        v.history_changed(cx);
    });
    view.update(cx, |v, cx| {
        let token = v.begin_job(LayerId::Sections).unwrap();
        let mut result = output();
        result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
        v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                w,
                cx,
            );
            v.section_editor(LayerId::Sections)
                .unwrap()
                .boundary
                .update(cx, |s, cx| s.set_value("25", w, cx));
            v.move_section_boundary(w, cx);
            let before = v
                .layers
                .record(LayerId::Sections)
                .unwrap()
                .computation
                .clone();
            // This input rounds back to the stored f32. Keep the same run and history node.
            v.section_editor(LayerId::Sections)
                .unwrap()
                .boundary
                .update(cx, |s, cx| s.set_value("25.0000001", w, cx));
            v.move_section_boundary(w, cx);
            assert!(Arc::ptr_eq(
                &before,
                &v.layers.record(LayerId::Sections).unwrap().computation
            ));
        })
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.merge_section_previous(w, cx)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                vec![0.0, 25.0, 40.0, 70.0]
            );
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                vec![0.0, 20.0, 40.0, 70.0]
            );
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(LayerId::Sections), "Sections");
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                vec![0.0, 20.0, 40.0, 70.0]
            );
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                vec![0.0, 40.0, 70.0]
            );
        })
    });
}
#[gpui_kit::test]
fn section_controls_fit_small_window_and_text_focus_blocks_app_shortcuts(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|_, cx| cx.bind_keys(crate::app::workspace::editing_bindings()));
    view.update(cx, |v, cx| {
        let t = v.begin_job(LayerId::Sections).unwrap();
        v.publish_result(LayerId::Sections, &t, Ok(output()), |v, id| {
            v.sections_result_mut(&id)
        });
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.sync_section_boundary(window, cx);
        })
    });
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|window, _| {
        let bounds = window.find("layer-inspector").bounds();
        for id in [
            "section-algorithm-button",
            "section-sensitivity",
            "section-minimum",
            "section-context",
            "section-boundary-time",
            "move-section-boundary",
            "merge-section-previous",
            "accept-event",
            "event-name",
        ] {
            let control = window.find(id).bounds();
            assert!(
                control.left() >= bounds.left()
                    && control.right() <= bounds.right()
                    && control.bottom() <= bounds.bottom(),
                "{id}: {control:?}"
            );
        }
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.numeric_controls_for(LayerId::Sections).unwrap()["context"]
                .focus
                .focus(window, cx)
        })
    });
    cx.simulate_keystrokes("space c alt-up cmd-z");
    view.read_with(cx, |v, _| {
        assert!(!v.playback.desired().playing);
        assert!(v.layers.active_cues().unwrap().items().is_empty());
        assert_eq!(v.layers.records()[7].id, LayerId::Sections);
    });
}

#[gpui_kit::test]
fn stale_section_jobs_and_invalid_controls_preserve_cues_and_current_results(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let original = view.update(cx, |v, cx| {
        let token = v.begin_job(LayerId::Sections).unwrap();
        let mut result = output();
        result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
        v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
            v.sections_result_mut(&id)
        });
        v.layers.active_cues_mut().unwrap().add_point(3.0, None);
        v.history_changed(cx);
        v.layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Sections, window, cx);
            v.set_numeric_value(LayerId::Sections, "context", f32::NAN, cx);
            assert_eq!(
                v.numeric_controls_for(LayerId::Sections).unwrap()["context"].value(cx),
                8.0
            );
            assert!(
                v.numeric_controls_for(LayerId::Sections)
                    .unwrap()
                    .error
                    .is_none()
            );
            assert!(v.jobs.get(&LayerId::Sections).unwrap().token().is_none());
            assert!(Arc::ptr_eq(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &original
            ));
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            let input = v.analysis_source(LayerId::Sections).unwrap();
            let token = v.begin_job(LayerId::Sections).unwrap();
            let revision = v.import.begin();
            v.finish_import(
                revision,
                Ok(crate::tests::support::metadata_source("new.wav")),
                std::time::Duration::ZERO,
                cx,
            );
            let mut result = output();
            result.audio_input = Some(input.provenance());
            let completion = v
                .check_completion(LayerId::Sections, &input, &token)
                .unwrap();
            assert!(!completion.inputs_current());
            assert_eq!(
                v.complete_analysis(
                    completion,
                    Ok(crate::processing::jobs::Output::Sections(result))
                ),
                crate::processing::jobs::Outcome::Cancelled
            );
            assert!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn selecting_sections_reveals_its_lane_after_the_inspector_changes_height(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Sections, window, cx)));
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
    }
    cx.update(|window, cx| {
        let timeline = view.read(cx).timeline_bounds;
        let section = window.find("lane-sections").bounds();
        assert!(section.size.height >= px(24.0));
        assert!(section.top() >= timeline.top() + px(38.0));
        assert!(
            section.bottom() <= timeline.bottom(),
            "section={section:?} timeline={timeline:?}"
        );
    });
}

#[gpui_kit::test]
fn shift_selected_sections_accept_as_one_range_batch(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Sections).unwrap();
            let mut result = output();
            result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
            v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
                v.sections_result_mut(&id)
            });
            v.select_layer(LayerId::Sections, window, cx);
        })
    });
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
    }
    let at = |time: f64, cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| {
            let lane = window.find("lane-sections").bounds();
            let viewport = view.read(cx).viewport;
            point(
                lane.left() + px((time * viewport.pixels_per_second) as f32),
                lane.top() + px(8.0),
            )
        })
    };
    let first = at(10.0, cx);
    cx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(first, MouseButton::Left, Modifiers::default());
    let last = at(80.0, cx);
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_mouse_down(last, MouseButton::Left, shift);
    cx.simulate_mouse_up(last, MouseButton::Left, shift);
    assert_eq!(
        view.read_with(cx, |v, _| v.event_selection().unwrap().count()),
        4
    );
    cx.update(|window, cx| window.click("accept-event", cx));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(
                v.layers
                    .active_cues()
                    .unwrap()
                    .items()
                    .iter()
                    .map(|c| (c.start_frame, c.end_frame))
                    .collect::<Vec<_>>(),
                vec![(0, 2000), (2000, 4000), (4000, 7000), (7000, 10000)]
            );
            v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 4);
        });
    });
}

#[gpui_kit::test]
fn range_acceptance_counts_both_detected_edges_without_changing_authored_cues(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Sections).unwrap();
            let mut result = output();
            result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
            v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
                v.sections_result_mut(&id)
            });
            v.select_event_at(
                LayerId::Sections,
                10.0 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.layers.event = Some(crate::annotations::events::EventSelection {
                layer: LayerId::Sections,
                run: v.layers.sections_result(&LayerId::Sections).unwrap().run,
                anchor: 0,
                ranges: Arc::new(std::iter::once(0..2).collect()),
            });
            v.accept_event(window, cx);
            let authored = v.layers.active_cues().unwrap().items().to_vec();
            v.select_layer(LayerId::Sections, window, cx);
            Arc::make_mut(
                v.layers
                    .sections_result_mut(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            )
            .move_boundary(1, 25.0, 48000)
            .unwrap();
            v.layers
                .sections_result_mut(&LayerId::Sections)
                .unwrap()
                .run += 1;
            v.layers.event = Some(crate::annotations::events::EventSelection {
                layer: LayerId::Sections,
                run: v.layers.sections_result(&LayerId::Sections).unwrap().run,
                anchor: 0,
                ranges: Arc::new(std::iter::once(0..2).collect()),
            });
            assert_eq!(v.accepted_selected_count(), 0);
            assert_eq!(v.layers.active_cues().unwrap().items(), &authored);
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 4);
        })
    });
}

#[gpui_kit::test]
fn section_boundary_input_events_stay_with_their_mounted_owner(cx: &mut TestAppContext) {
    use gpui_kit::component::input::InputEvent;
    let (view, cx, _) = setup(cx);
    let (retired, copy, current) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Sections).unwrap();
            v.publish_result(LayerId::Sections, &token, Ok(output()), |v, id| {
                v.sections_result_mut(&id)
            });
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                w,
                cx,
            );
            let retired = v
                .section_editor(LayerId::Sections)
                .unwrap()
                .boundary
                .clone();
            let copy = v.duplicate_layer(LayerId::Sections, w, cx).unwrap();
            v.select_event_at(copy, 30.0 * v.viewport.pixels_per_second, w, cx);
            let current = v.section_editor(copy).unwrap().boundary.clone();
            current.update(cx, |input, cx| input.set_value("25", w, cx));
            (retired, copy, current)
        })
    });
    let submit = |input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
                  cx: &mut gpui_kit::VisualTestContext| {
        input.update(cx, |_, cx| {
            cx.emit(InputEvent::PressEnter {
                secondary: false,
                shift: false,
            })
        });
        cx.run_until_parked();
    };
    let before = view.read_with(cx, |v, _| {
        let state = v.layers.sections_result(&copy).unwrap();
        (state.output.clone().unwrap(), state.run)
    });
    submit(&retired, cx);
    view.read_with(cx, |v, _| {
        let state = v.layers.sections_result(&copy).unwrap();
        assert!(
            Arc::ptr_eq(state.output.as_ref().unwrap(), &before.0),
            "Retired input must not edit a different layer"
        );
        assert_eq!(state.run, before.1);
    });
    submit(&current, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&copy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts[1],
            25.0
        );
    });
    let remounted = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            v.select_event_at(copy, 30.0 * v.viewport.pixels_per_second, w, cx);
            let input = v.section_editor(copy).unwrap().boundary.clone();
            input.update(cx, |input, cx| input.set_value("30", w, cx));
            input
        })
    });
    submit(&current, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&copy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts[1],
            25.0,
            "Retired input must not edit a replacement editor for the same layer"
        );
    });
    submit(&remounted, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .sections_result(&copy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .starts[1],
            30.0
        );
    });
}

#[cfg(test)]
#[path = "section_edit_performance.rs"]
mod performance;
