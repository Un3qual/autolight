use crate::{
    annotations::cues::{CueColor, CuePart, CueProvenance},
    app::workspace::{RedoCue, UndoCue},
    layers::{LayerId, LayerKind},
    tests::support::setup,
};
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn history_transient_notifications_skip_document_reconciliation(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.record_history(cx);
        v.history.option_captures.set(0);
        v.history.reconciliations.set(0);
    });
    for _ in 0..40 {
        view.update(cx, |v, cx| {
            v.preview_seconds += 0.1;
            cx.notify();
        });
        cx.run_until_parked();
    }
    view.read_with(cx, |v, _| {
        assert_eq!(v.history.option_captures.get(), 0);
        assert_eq!(v.history.reconciliations.get(), 0);
        assert!(!v.history.can_undo());
    });
    view.update(cx, |v, cx| {
        v.snap_enabled = !v.snap_enabled;
        v.record_history(cx);
        assert_eq!(v.history.option_captures.get(), 1);
        assert!(v.history.can_undo());
    });
}

#[gpui_kit::test]
fn grid_visibility_does_not_create_document_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            assert!(!v.history.can_undo());
            v.toggle_grid(w, cx);
            v.record_history(cx);
            assert!(!v.history.can_undo());
        })
    });
}

#[gpui_kit::test]
fn history_ui_cue_metadata_duplicate_delete_and_branch_preserve_document_fields(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            let original = v.layers.active_cues_mut().unwrap().add(1.25).unwrap();
            v.record_history(cx);
            let before = v.layers.active_cues().unwrap().items()[0].clone();
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(original, "Chorus")
                .unwrap();
            v.record_history(cx);
            v.layers
                .active_cues_mut()
                .unwrap()
                .set_color(CueColor::Amber);
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[0].name, "Chorus");
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].color,
                CueColor::Slate
            );
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), [before]);
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            let duplicate = v.layers.active_cues_mut().unwrap().duplicate(None).unwrap();
            v.record_history(cx);
            let copy = v.layers.active_cues().unwrap().items()[1].clone();
            assert_eq!((copy.start_frame, copy.end_frame), (325, 525));
            assert_eq!(copy.name, "Chorus");
            assert_eq!(copy.color, CueColor::Amber);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[1], copy);
            assert!(v.layers.active_cues().unwrap().selected().is_none());
            v.layers.active_cues_mut().unwrap().select(duplicate);
            v.layers.active_cues_mut().unwrap().delete_selected();
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[1], copy);
            v.layers.active_cues_mut().unwrap().select(duplicate);
            v.layers
                .active_cues_mut()
                .unwrap()
                .edit_selected("Bridge", 4.0, 5.0)
                .unwrap();
            v.record_history(cx);
            assert!(!v.history.can_redo());
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[1], copy);
            let next = v
                .layers
                .active_cues_mut()
                .unwrap()
                .add_point(7.0, None)
                .unwrap();
            assert!(next > duplicate && duplicate > original);
        })
    });
}

#[gpui_kit::test]
fn history_ui_cue_drag_is_one_action_and_cancel_or_noop_preserves_redo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().begin(None, 4.0);
            for time in [3.9, 3.1, 2.555] {
                v.layers.active_cues_mut().unwrap().drag_to(time);
                v.record_history(cx);
            }
            v.layers.active_cues_mut().unwrap().commit();
            v.record_history(cx);
            let created = v.layers.active_cues().unwrap().items()[0].clone();
            assert_eq!((created.start_frame, created.end_frame), (256, 400));
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            assert!(!v.history.can_undo());
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                std::slice::from_ref(&created)
            );
            v.layers.active_cues_mut().unwrap().select(created.id);
            v.layers
                .active_cues_mut()
                .unwrap()
                .begin(Some((created.id, CuePart::End)), 3.96);
            v.layers.active_cues_mut().unwrap().drag_to(5.96);
            v.layers.active_cues_mut().unwrap().commit();
            v.record_history(cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[0].end_frame, 600);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                std::slice::from_ref(&created)
            );
            v.layers
                .active_cues_mut()
                .unwrap()
                .begin(Some((created.id, CuePart::Move)), 3.0);
            v.layers.active_cues_mut().unwrap().drag_to(8.0);
            v.layers.active_cues_mut().unwrap().cancel();
            v.record_history(cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                std::slice::from_ref(&created)
            );
            assert!(v.history.can_redo());
            v.layers
                .active_cues_mut()
                .unwrap()
                .begin(Some((created.id, CuePart::Start)), 2.6);
            v.layers.active_cues_mut().unwrap().drag_to(2.6);
            v.layers.active_cues_mut().unwrap().commit();
            v.record_history(cx);
            assert!(v.history.can_redo());
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[0].end_frame, 600);
        })
    });
}

#[gpui_kit::test]
fn history_ui_bulk_cues_group_origins_and_duplicate_or_invalid_noops_keep_redo(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let points = [1.125, 2.25, 3.375].map(|time| {
        (
            time,
            CueProvenance {
                audio_input: None,
                curve_event: None,
                event_filter: None,
                processor: "SuperFlux".into(),
                source: "song.mp3".into(),
                event: "Onset".into(),
                detected_seconds: time,
                detected_end_seconds: None,
                analysis_run: 3,
                settings: Some("Sensitivity 60".into()),
                layer: None,
            },
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().add_point(4.0, None);
            v.record_history(cx);
            let manual = v.layers.active_cues().unwrap().items()[0].clone();
            assert_eq!(
                v.layers.active_cues_mut().unwrap().accept_points(
                    &points,
                    "Accents",
                    CueColor::Coral
                ),
                Ok(3)
            );
            v.record_history(cx);
            let accepted = v.layers.active_cues().unwrap().items().to_vec();
            for (cue, (time, origin)) in accepted[1..].iter().zip(&points) {
                assert!(cue.is_point());
                assert_eq!(cue.start_frame, (time * 100.0).round() as u64);
                assert_eq!(cue.name, "Accents");
                assert_eq!(cue.color, CueColor::Coral);
                assert_eq!(cue.provenance.as_ref(), Some(origin));
            }
            let last = accepted.last().unwrap().id;
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(last, "Last accent")
                .unwrap();
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), accepted);
            let mut rerun = points[0].clone();
            rerun.1.analysis_run += 1;
            rerun.1.settings = Some("Other settings".into());
            assert_eq!(
                v.layers.active_cues_mut().unwrap().accept_points(
                    &[rerun],
                    "Ignored",
                    CueColor::Violet
                ),
                Ok(0)
            );
            assert!(
                v.layers
                    .active_cues_mut()
                    .unwrap()
                    .accept_points(&[(101.0, points[0].1.clone())], "Invalid", CueColor::Mint)
                    .is_err()
            );
            v.record_history(cx);
            assert!(v.history.can_redo());
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items().last().unwrap().name,
                "Last accent"
            );
            v.undo_cue(&UndoCue, w, cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), [manual]);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), accepted);
        })
    });
}

#[gpui_kit::test]
fn history_ui_duplicate_keeps_inactive_values_and_restores_derived_control_limits(
    cx: &mut TestAppContext,
) {
    use crate::document::settings::Settings;
    use gpui_kit::component::slider::SliderScale::Logarithmic;
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            if let Settings::Energy(c) =
                &mut v.layers.test_record_mut(LayerId::Energy).unwrap().settings
            {
                c.attack_seconds = 1.25;
            }
            v.layers
                .detector_mut(LayerId::Events)
                .unwrap()
                .minimum_height = 23.0;
            if let Settings::Sections(c) = &mut v
                .layers
                .test_record_mut(LayerId::Sections)
                .unwrap()
                .settings
            {
                c.groups = 5;
            }
            let energy = v.duplicate_layer(LayerId::Energy, window, cx).unwrap();
            let events = v.duplicate_layer(LayerId::Events, window, cx).unwrap();
            let sections = v.duplicate_layer(LayerId::Sections, window, cx).unwrap();
            assert_eq!(v.layers.energy(energy), v.layers.energy(LayerId::Energy));
            assert_eq!(
                v.layers.detector(events),
                v.layers.detector(LayerId::Events)
            );
            assert_eq!(
                v.layers.sections(sections),
                v.layers.sections(LayerId::Sections)
            );
            v.select_layer(energy, window, cx);
            let range = crate::processing::energy_detection::methods::Config::ATTACK_SECONDS;
            assert_eq!(
                v.numeric_controls_for(energy).unwrap()["attack"].snapshot(cx),
                (1.25, *range.start(), *range.end(), Logarithmic)
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_review_keeps_analysis_completed_after_an_unrelated_edit(cx: &mut TestAppContext) {
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        crate::tests::support::install_energy_steps(v);
        v.layers.energy_result_mut(&LayerId::Energy).unwrap().output = None;
        v.record_history(cx);
        v.layers.rename(LayerId::Energy, "Level").unwrap();
        v.history_changed(cx);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    let output = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    let child = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&LayerId::Changes)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(LayerId::Energy), "Energy");
            assert!(Arc::ptr_eq(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &output
            ));
            assert!(!v.input_stale(LayerId::Energy));
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &child
            ));
            assert!(!v.input_stale(LayerId::Changes));
            v.redo_cue(&RedoCue, w, cx);
            assert!(Arc::ptr_eq(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &output
            ));
        })
    });
}

#[gpui_kit::test]
fn history_ui_review_keeps_completed_nested_audio_and_derived_curves(cx: &mut TestAppContext) {
    use crate::processing::inputs::audio::AudioInput;
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let energy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Energy, h, w, cx).unwrap()
        })
    });
    view.update(cx, |v, cx| {
        v.layers.hpss_result_mut(&h).unwrap().completed.output = None;
        v.remove_source(h);
        v.record_history(cx);
        v.layers.rename(p, "Drums").unwrap();
        v.history_changed(cx);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(h, w, cx);
            v.separate_audio(w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    let (source, output) = view.read_with(cx, |v, _| {
        (
            v.resolve_source(AudioInput::Layer(h)).unwrap(),
            v.layers
                .energy_result(&energy)
                .unwrap()
                .output
                .clone()
                .unwrap(),
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(p), "Percussive audio");
            let restored = v.resolve_source(AudioInput::Layer(h)).unwrap();
            assert_eq!(restored.key, source.key);
            assert!(Arc::ptr_eq(&restored.source, &source.source));
            assert!(Arc::ptr_eq(
                v.layers
                    .energy_result(&energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &output
            ));
            assert!(!v.input_stale(h));
            assert!(!v.input_stale(energy));
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.resolve_source(AudioInput::Layer(h)).unwrap().key,
                source.key
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_review_rejects_completed_analysis_from_a_different_parent(cx: &mut TestAppContext) {
    use crate::layers::Placement;
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (_, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.reparent_layer(
                LayerId::Energy,
                Placement {
                    parent: Some(h),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .is_some()
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers.binding(LayerId::Energy).unwrap().parent,
                Some(LayerId::Audio)
            );
            assert!(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_review_keeps_cleared_selection_outside_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add_point(1.0, None);
        v.history_changed(cx);
    });
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Annotations, "Notes").unwrap();
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.layers.active_cues().unwrap().selected().is_none());
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().selected().is_none());
            v.redo_cue(&RedoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().selected().is_none());
        })
    });
}

#[gpui_kit::test]
fn history_ui_review_never_reuses_cue_ids_after_layer_undo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let layer = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_layer(LayerKind::Annotations, w, cx).unwrap()
        })
    });
    let first = view.update(cx, |v, cx| {
        let id = v
            .layers
            .active_cues_mut()
            .unwrap()
            .add_point(1.0, None)
            .unwrap();
        v.history_changed(cx);
        id
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.cue(layer).is_none());
            v.redo_cue(&RedoCue, w, cx);
            v.select_layer(layer, w, cx);
            assert!(
                v.layers
                    .active_cues_mut()
                    .unwrap()
                    .add_point(2.0, None)
                    .unwrap()
                    > first
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_interleaves_annotations_tree_and_names_across_selected_layers(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add_point(1.0, None);
        v.history_changed(cx);
    });
    let energy =
        cx.update(|w, cx| view.update(cx, |v, cx| v.add_layer(LayerKind::Energy, w, cx).unwrap()));
    view.update(cx, |v, cx| {
        v.layers.rename(energy, "Bass").unwrap();
        v.history_changed(cx);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::OnsetStrength, w, cx);
            v.preview_seconds = 7.0;
            v.viewport.zoom(2.0, 10.0, v.width());
            let viewport = v.viewport;
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(energy), energy.label());
            assert_eq!(v.layers.selected, LayerId::OnsetStrength);
            assert_eq!(v.preview_seconds, 7.0);
            assert_eq!(v.viewport.pixels_per_second, viewport.pixels_per_second);
            v.undo_cue(&UndoCue, w, cx);
            assert!(!v.layers.records().iter().any(|l| l.id == energy));
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.layers.name(energy), "Bass");
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        })
    });
}

#[gpui_kit::test]
fn history_ui_annotations_are_chronological_across_targets_and_noops_keep_redo(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let other = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_layer(LayerKind::Annotations, w, cx).unwrap()
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Annotations, w, cx);
            v.layers.active_cues_mut().unwrap().add_point(1.0, None);
            v.history_changed(cx);
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(other, w, cx);
            v.layers.active_cues_mut().unwrap().add_point(2.0, None);
            v.history_changed(cx);
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.seek(5.0);
            v.playback.set_playing(true);
            let before = v.playback.desired();
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.cue(other).unwrap().items().is_empty());
            assert_eq!(v.layers.cue(LayerId::Annotations).unwrap().items().len(), 1);
            assert_eq!(v.playback.desired().revision, before.revision);
            assert_eq!(v.playback.desired().seconds, 5.0);
            assert!(v.playback.desired().playing);
            assert_eq!(v.layers.selected, LayerId::Energy);
            assert!(v.layers.rename(other, "  ").is_err());
            v.layers.rename(LayerId::Energy, "Energy").unwrap();
            v.history_changed(cx);
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.history.can_redo());
            v.redo_cue(&RedoCue, w, cx);
            let editor = v.layers.cue(other).unwrap();
            assert_eq!(editor.items()[0].start_frame, 96000);
            v.undo_cue(&UndoCue, w, cx);
            v.undo_cue(&UndoCue, w, cx);
            assert!(
                v.layers
                    .cue(LayerId::Annotations)
                    .unwrap()
                    .items()
                    .is_empty()
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_deleted_audio_branch_restores_shared_sources_and_rejects_late_jobs(
    cx: &mut TestAppContext,
) {
    use crate::processing::hpss::Component;
    use crate::processing::hpss::Settings;
    use crate::processing::hpss::separate;
    use crate::processing::inputs::audio::AudioInput;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let notes = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Annotations, h, w, cx).unwrap()
        })
    });
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add_point(0.05, None);
        v.layers.rename(p, "Drums").unwrap();
        v.history_changed(cx);
    });
    let (input, token, source, branch) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let input = v.analysis_source(h).unwrap();
            let source = v.resolve_source(AudioInput::Layer(h)).unwrap();
            let token = v.begin_job(h).unwrap();
            let branch = v.layers.subtree_ids(p);
            v.remove_layer(p, w, cx);
            (input, token, source, branch)
        })
    });
    assert!(token.load(Ordering::Relaxed));
    let late = separate(
        &input.audio.source,
        Component::Harmonic,
        Settings::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.subtree_ids(p), branch);
            assert_eq!(v.layers.name(p), "Drums");
            assert_eq!(v.layers.cue(notes).unwrap().items().len(), 1);
            let restored = v.resolve_source(AudioInput::Layer(h)).unwrap();
            assert_eq!(restored.key, source.key);
            assert!(Arc::ptr_eq(&restored.source, &source.source));
            assert!(!v.input_stale(h));
            let fresh = v.begin_job(h).unwrap();
            v.finish_hpss(h, &input, &token, Settings::default(), Ok(late), cx);
            assert!(Arc::ptr_eq(
                v.jobs.get(&h).unwrap().token().unwrap(),
                &fresh
            ));
            assert_eq!(
                v.resolve_source(AudioInput::Layer(h)).unwrap().key,
                restored.key
            );
            v.redo_cue(&RedoCue, w, cx);
            assert!(!v.layers.records().iter().any(|l| branch.contains(&l.id)));
            assert!(fresh.load(Ordering::Relaxed));
            v.undo_cue(&UndoCue, w, cx);
            let added = v.add_layer(LayerKind::Percussive, w, cx).unwrap();
            assert!(!branch.contains(&added));
        })
    });
}

#[gpui_kit::test]
fn history_ui_slider_drag_is_one_action_and_reuses_cached_curve(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px, test::TestWindowExt};
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let output = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
            v.history_changed(cx);
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .clone()
                .unwrap()
        })
    });
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Energy, "Level").unwrap();
        v.history_changed(cx);
    });
    let slider = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("energy-smoothing").bounds()
    });
    let start = point(slider.left() + px(30.0), slider.center().y);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    for x in [45.0, 60.0, 90.0] {
        cx.simulate_mouse_move(
            point(slider.left() + px(x), start.y),
            MouseButton::Left,
            Modifiers::default(),
        );
    }
    cx.simulate_mouse_up(
        point(slider.left() + px(90.0), start.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    let final_value = view.read_with(cx, |v, cx| {
        v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx)
    });
    assert_ne!(final_value, 1.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
                1.0
            );
            assert_eq!(v.layers.name(LayerId::Energy), "Level");
            assert!(Arc::ptr_eq(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &output
            ));
            assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(LayerId::Energy), "Energy");
            v.redo_cue(&RedoCue, w, cx);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
                final_value
            );
        })
    });
}

#[gpui_kit::test]
fn history_ui_undo_retires_full_scan_without_reprocessing_cached_children(cx: &mut TestAppContext) {
    use std::sync::{Arc, atomic::Ordering};
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
            v.queue_live_update(LayerId::Changes, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let child = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&LayerId::Changes)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Energy, "Level").unwrap();
        v.history_changed(cx);
    });
    let token = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.analyze_energy(w, cx);
            let token = v
                .jobs
                .get(&LayerId::Energy)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            v.undo_cue(&UndoCue, w, cx);
            token
        })
    });
    assert!(token.load(Ordering::Relaxed));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.name(LayerId::Energy), "Energy");
        assert!(Arc::ptr_eq(
            &child,
            v.layers
                .events_result(&LayerId::Changes)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
    });
}

#[gpui_kit::test]
fn history_ui_grid_and_display_settings_restore_controls_and_new_edits_clear_redo(
    cx: &mut TestAppContext,
) {
    use crate::timeline::waveform::theme as waveform_theme;
    let (view, cx, _) = setup(cx);
    let old = view.read_with(cx, |v, _| v.grid);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(128.0, 0.2, w, cx).unwrap();
        })
    });
    view.update(cx, |v, cx| {
        v.select_layer_theme(LayerId::Audio, waveform_theme::by_id("rgb").unwrap(), cx)
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, "blue");
            assert_eq!(v.grid.bpm, 128.0);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.grid, old);
            assert_eq!(
                v.grid_editor.bpm.read(cx).value().as_ref(),
                old.bpm.to_string()
            );
            v.set_grid(130.0, 0.0, w, cx).unwrap();
        })
    });
    view.read_with(cx, |v, _| assert!(!v.history.can_redo()));
}

#[gpui_kit::test]
fn history_ui_failed_and_stale_imports_keep_history_success_starts_fresh(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Audio, "Track").unwrap();
        v.history_changed(cx);
    });
    let current = view.update(cx, |v, cx| {
        let failed = v.import.begin();
        v.finish_import(failed, Err("Bad audio".into()), Default::default(), cx);
        v.record_history(cx);
        assert!(v.history.can_undo());
        let stale = v.import.begin();
        let current = v.import.begin();
        v.finish_import(
            stale,
            Ok(v.sources.original_source().cloned().unwrap()),
            Default::default(),
            cx,
        );
        assert!(v.history.can_undo());
        current
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = v.sources.original_source().cloned().unwrap();
            v.finish_import(current, Ok(source), Default::default(), cx);
            v.record_history(cx);
            assert!(!v.history.can_undo());
            assert!(!v.history.can_redo());
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(LayerId::Audio), "Track");
        })
    });
}

#[gpui_kit::test]
fn history_ui_grid_and_resize_gestures_commit_once_and_cancel_preserves_redo(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{Modifiers, MouseButton, point, px, test::TestWindowExt};
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Audio, "Track").unwrap();
        v.grid_visible = true;
        v.grid_edit_mode = true;
        v.viewport = autolight_audio::viewport::Viewport::new(100.0, v.width());
        v.viewport.pixels_per_second = 100.0;
        v.history_changed(cx);
    });
    let old = view.read_with(cx, |v, _| v.grid);
    let start = view.read_with(cx, |v, _| {
        point(
            v.timeline_bounds.left() + px(100.0),
            v.timeline_bounds.top() + px(30.0),
        )
    });
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    for x in [5.0, 10.0, 20.0] {
        cx.simulate_mouse_move(
            start + point(px(x), px(0.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
    }
    cx.simulate_mouse_up(
        start + point(px(20.0), px(0.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_ne!(view.read_with(cx, |v, _| v.grid), old);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.grid, old);
            assert_eq!(v.layers.name(LayerId::Audio), "Track");
            assert!(v.history.can_redo());
        })
    });
    let (grip, before) = cx.update(|w, cx| {
        w.render_frame(cx);
        (
            w.find("resize-layer-audio").bounds().center(),
            w.find("layer-audio").bounds().size.height,
        )
    });
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        grip + point(px(0.0), px(40.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(grip, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| assert!(v.history.can_redo()));
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    for y in [10.0, 20.0, 40.0] {
        cx.simulate_mouse_move(
            grip + point(px(0.0), px(y)),
            MouseButton::Left,
            Modifiers::default(),
        );
    }
    cx.simulate_mouse_up(
        grip + point(px(0.0), px(40.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    view.read_with(cx, |v, _| assert!(!v.history.can_redo()));
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.update(|w, _| assert_eq!(w.find("layer-audio").bounds().size.height, before));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.name(LayerId::Audio), LayerId::Audio.label());
        })
    });
}

#[gpui_kit::test]
fn history_ui_caps_history_and_never_reuses_cue_ids_after_undo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for i in 0..105 {
        view.update(cx, |v, cx| {
            v.layers
                .rename(LayerId::Audio, &format!("Track {i}"))
                .unwrap();
            v.history_changed(cx);
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..100 {
                v.undo_cue(&UndoCue, w, cx);
            }
            assert_eq!(v.layers.name(LayerId::Audio), "Track 4");
            assert!(!v.history.can_undo());
            let first = v
                .layers
                .active_cues_mut()
                .unwrap()
                .add_point(1.0, None)
                .unwrap();
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            let second = v
                .layers
                .active_cues_mut()
                .unwrap()
                .add_point(2.0, None)
                .unwrap();
            assert!(second > first);
        })
    });
}

#[gpui_kit::test]
fn history_application_actions_record_without_explicit_checkpoints(cx: &mut TestAppContext) {
    use crate::app::workspace::AddCue;
    use gpui_kit::component::slider::SliderEvent;
    let (view, cx, _) = setup(cx);
    let grid = view.read_with(cx, |v, _| v.grid);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_cue(&AddCue, w, cx)));
    let layer = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.begin_layer_rename(layer, w, cx);
            v.layer_name
                .input
                .update(cx, |s, cx| s.set_value("Bass", w, cx));
            assert!(v.finish_layer_rename(true, w, cx));
        })
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.change_layer(layer, false, w, cx)));
    cx.update(|w, cx| view.update(cx, |v, cx| v.change_layer(layer, true, w, cx)));
    cx.update(|w, cx| view.update(cx, |v, cx| v.set_grid(123.0, 0.1, w, cx).unwrap()));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.numeric_controls_for(layer).unwrap()["smoothing"]
                .state
                .clone()
                .update(cx, |s, cx| {
                    s.set_value(2.0, w, cx);
                    cx.emit(SliderEvent::Change(s.value()));
                    cx.emit(SliderEvent::Release(s.value()));
                });
        })
    });
    view.read_with(cx, |v, _| assert_eq!(v.history.step_counts(), (7, 0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..7 {
                v.undo_cue(&UndoCue, w, cx);
            }
            assert!(!v.layers.records().iter().any(|l| l.id == layer));
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            assert_eq!(v.grid, grid);
            for _ in 0..7 {
                v.redo_cue(&RedoCue, w, cx);
            }
            assert_eq!(v.layers.name(layer), "Bass");
            assert_eq!(v.layers.energy(layer).unwrap().smoothing_seconds, 2.0);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        })
    });
}

#[gpui_kit::test]
fn history_hidden_menu_show_is_separate_from_the_next_edit(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (view, cx, _) = setup(cx);
    let grid = view.read_with(cx, |v, _| v.grid);
    cx.update(|w, cx| view.update(cx, |v, cx| v.change_layer(LayerId::Energy, false, w, cx)));
    cx.update(|w, cx| w.click("hidden-layers", cx));
    cx.update(|w, cx| w.click("show-layer-energy", cx));
    cx.update(|w, cx| view.update(cx, |v, cx| v.set_grid(123.0, 0.1, w, cx).unwrap()));
    view.read_with(cx, |v, _| assert_eq!(v.history.step_counts(), (3, 0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.grid, grid);
            assert!(v.layers.expanded(LayerId::Energy));
            v.undo_cue(&UndoCue, w, cx);
            assert!(!v.layers.expanded(LayerId::Energy));
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.expanded(LayerId::Energy));
        })
    });
}

#[gpui_kit::test]
fn history_point_button_is_separate_from_the_next_edit(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Annotations, w, cx)));
    cx.update(|w, cx| w.click("add-point", cx));
    cx.update(|w, cx| view.update(cx, |v, cx| v.set_grid(123.0, 0.1, w, cx).unwrap()));
    view.read_with(cx, |v, _| assert_eq!(v.history.step_counts(), (2, 0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items()[0].is_point());
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
        })
    });
}

#[gpui_kit::test]
fn history_cancelled_rename_records_reveal_but_visible_noop_keeps_redo(cx: &mut TestAppContext) {
    use crate::app::workspace::AddCue;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_cue(&AddCue, w, cx)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.change_layer(LayerId::Annotations, false, w, cx)
        })
    });
    cx.simulate_keystrokes("f2 escape");
    view.read_with(cx, |v, _| {
        assert!(v.layers.expanded(LayerId::Annotations));
        assert_eq!(v.history.step_counts(), (3, 0));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.set_grid(123.0, 0.1, w, cx).unwrap()));
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.simulate_keystrokes("f2 escape");
    view.read_with(cx, |v, _| assert_eq!(v.history.step_counts(), (3, 1)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert!(!v.layers.expanded(LayerId::Annotations));
        })
    });
}

#[gpui_kit::test]
fn inspector_controls_do_not_scale_with_layer_count(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..32 {
                v.add_layer(LayerKind::Energy, w, cx).unwrap();
            }
            assert!(
                v.editors.numeric.iter().count() <= 1,
                "inactive layers retain control entities"
            );
        })
    });
}
