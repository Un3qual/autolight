use crate::{
    layers::{LayerId, LayerKind, Layers},
    tests::support::setup,
};
use gpui_kit::{TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
fn grid_cancellation_remembers_its_target_and_falls_back_after_removal(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let copy = v.duplicate_layer(LayerId::Beats, w, cx).unwrap();
            let original = v.begin_job(LayerId::Beats).unwrap();
            let copied = v.begin_job(copy).unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.cancel_beat_analysis(w, cx);
            assert!(copied.load(Ordering::Relaxed));
            assert!(!original.load(Ordering::Relaxed));
            v.remove_layer(copy, w, cx);
            v.cancel_beat_analysis(w, cx);
            assert!(original.load(Ordering::Relaxed));
        })
    });
}

#[gpui_kit::test]
fn startup_registries_only_own_installed_layers(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.read_with(cx, |v, _| {
        let installed: std::collections::HashSet<_> =
            v.layers.records().iter().map(|l| l.id).collect();
        assert!(
            v.editors
                .label
                .as_ref()
                .is_none_or(|(id, _)| installed.contains(id))
        );
        assert!(v.layers.hpss_results().next().is_none());
        assert!(v.layers.filters_results().next().is_none());
        for id in v
            .layers
            .analysis_results()
            .map(|(id, _)| id)
            .copied()
            .chain(v.layers.onset_strength_results().map(|(id, _)| id).copied())
            .chain(v.layers.energy_results().map(|(id, _)| id).copied())
            .chain(v.layers.events_results().map(|(id, _)| id).copied())
            .chain(v.layers.sections_results().map(|(id, _)| id).copied())
            .chain(v.editors.numeric.iter().map(|(id, _)| *id))
            .chain(v.editors.eq.iter().map(|(id, _)| *id))
            .chain(v.editors.beat.iter().map(|(id, _)| *id))
            .chain(v.layers.cue_layers().map(|(id, _)| id))
            .chain(v.layers.appearances().map(|(id, _)| id))
        {
            assert!(installed.contains(&id), "orphan state: {id:?}");
        }
    });
}

#[gpui_kit::test]
fn layer_row_background_selects_without_button_or_resize_selection(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, point, px};
    let (view, cx, _) = setup(cx);
    let background = cx.update(|w, _| {
        let row = w.find("layer-energy").bounds();
        point(row.right() - px(9.0), row.bottom() - px(9.0))
    });
    cx.simulate_click(background, Modifiers::default());
    view.read_with(cx, |v, _| assert_eq!(v.layers.selected, LayerId::Energy));
    cx.update(|w, cx| w.click("select-layer-annotations", cx));
    cx.update(|w, cx| w.click("collapse-energy", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, LayerId::Annotations)
    });
    cx.update(|w, cx| w.click("collapse-energy", cx));
    cx.update(|w, cx| w.click("resize-layer-energy", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, LayerId::Annotations)
    });
    cx.update(|w, cx| w.click("listen-layer-audio", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, LayerId::Annotations)
    });
}

#[gpui_kit::test]
fn layer_group_guides_leave_space_before_parent_and_child_handles(cx: &mut TestAppContext) {
    use gpui_kit::px;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
        });
        w.render_frame(cx);
        for id in [LayerId::Audio, LayerId::Energy] {
            let guide = w.find(format!("layer-group-{}", id.key())).bounds();
            let grip = w.find(format!("drag-layer-{}", id.key())).bounds();
            assert!(
                grip.left() >= guide.left() + px(7.0),
                "{id:?}: {guide:?}; {grip:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn every_layer_type_supports_add_duplicate_remove_without_aliasing(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            for kind in LayerKind::ALL {
                let first = if kind.is_event_processor() || kind == LayerKind::Density {
                    v.add_child_layer(
                        kind,
                        if kind.is_event_filter() || kind == LayerKind::Density {
                            LayerId::Events
                        } else if kind == LayerKind::Changes {
                            LayerId::Energy
                        } else {
                            LayerId::OnsetStrength
                        },
                        window,
                        cx,
                    )
                    .unwrap()
                } else {
                    v.add_layer(kind, window, cx).unwrap()
                };
                let second = v.duplicate_layer(first, window, cx).unwrap();
                assert_ne!(first, second);
                assert_eq!(second.kind(), kind);
                assert_eq!(v.layers.selected, second);
                v.layers.resize(second, 150.0);
                assert_eq!(
                    v.layers
                        .records()
                        .iter()
                        .find(|l| l.id == first)
                        .unwrap()
                        .height,
                    None
                );
                match kind {
                    LayerKind::Audio
                    | LayerKind::Harmonic
                    | LayerKind::Percussive
                    | LayerKind::FrequencyFilter
                    | LayerKind::Stem => {
                        let before = v.layers.appearance(first).unwrap().theme;
                        let choice = if before == "blue" { "rgb" } else { "blue" };
                        v.layers.appearance_mut(second).unwrap().theme =
                            crate::timeline::waveform::theme::by_id(choice).unwrap().id;
                        assert_eq!(v.layers.appearance(first).unwrap().theme, before);
                    }
                    LayerKind::Annotations => {
                        v.record_history(cx);
                        v.layers.active_cues_mut().unwrap().add_point(1.0, None);
                        assert!(v.layers.cue(first).unwrap().items().is_empty());
                        v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
                        assert!(v.layers.active_cues().unwrap().items().is_empty());
                    }
                    LayerKind::Beats | LayerKind::Downbeats => {
                        v.layers
                            .analysis_result_mut(&second)
                            .unwrap()
                            .set_offset_seconds(0.1, 100.0)
                            .unwrap();
                        assert_eq!(
                            v.layers.analysis_result(&second).unwrap().offset_seconds,
                            0.1
                        );
                        assert_eq!(
                            v.layers.analysis_result(&first).unwrap().offset_seconds,
                            0.0
                        );
                    }
                    LayerKind::Events | LayerKind::Changes => {
                        v.set_numeric_value(second, "sensitivity", 88.0, cx);
                        assert_eq!(v.numeric_value(second, "sensitivity", cx), 88.0);
                        assert_ne!(v.numeric_value(first, "sensitivity", cx), 88.0);
                    }
                    LayerKind::OnsetStrength => {
                        let token = v.begin_job(second).unwrap();
                        assert!(v.jobs.get(&first).unwrap().token().is_none());
                        v.jobs.get_mut(&second).unwrap().cancel();
                        assert!(token.load(std::sync::atomic::Ordering::Relaxed));
                    }
                    LayerKind::Regions | LayerKind::BeatFilter | LayerKind::RegionFilter => {
                        v.set_numeric_value(second, "entry", 88.0, cx);
                        assert_eq!(v.numeric_value(second, "entry", cx), 88.0);
                        assert_eq!(v.numeric_value(first, "entry", cx), 50.0);
                    }
                    LayerKind::Sections => {
                        v.set_numeric_value(second, "minimum", 16.0, cx);
                        assert_eq!(v.numeric_value(second, "minimum", cx), 16.0);
                        assert_eq!(v.numeric_value(first, "minimum", cx), 8.0);
                    }
                    LayerKind::Density | LayerKind::FrequencyBalance => {
                        assert!(v.layers.curve_result(&second).is_some());
                        assert!(v.numeric_controls_for(second).is_some());
                    }
                    LayerKind::Energy => {
                        v.set_numeric_value(second, "smoothing", 3.0, cx);
                        v.layers.energy_mut(second).unwrap().method =
                            crate::processing::energy_detection::methods::Method::MomentaryLufs;
                        assert_eq!(v.numeric_value(second, "smoothing", cx), 3.0);
                        assert_eq!(
                            v.layers.energy(second).unwrap().method,
                            crate::processing::energy_detection::methods::Method::MomentaryLufs
                        );
                        assert_ne!(v.numeric_value(first, "smoothing", cx), 3.0);
                        assert_eq!(
                            v.layers.energy(first).unwrap().method,
                            crate::processing::energy_detection::methods::Method::Rms
                        );
                    }
                }
                v.remove_layer(first, window, cx);
                v.remove_layer(second, window, cx);
                assert!(
                    !v.layers
                        .records()
                        .iter()
                        .any(|l| l.id == first || l.id == second)
                );
            }
        })
    });
}

#[gpui_kit::test]
fn removed_last_processor_cancels_and_new_layer_does_not_reuse_identity(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Events).unwrap();
            v.remove_layer(LayerId::Events, window, cx);
            assert!(token.load(std::sync::atomic::Ordering::Relaxed));
            assert!(v.layers.events_result_mut(&LayerId::Events).is_none());
            let new = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, window, cx)
                .unwrap();
            assert_ne!(new, LayerId::Events);
            assert!(v.jobs.get(&new).unwrap().token().is_none());
            assert!(v.layers.events_result(&new).unwrap().output.is_none());
        })
    });
}

#[gpui_kit::test]
fn common_layer_menu_adds_and_duplicates_annotation_lanes(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-layer", cx));
    cx.update(|w, cx| w.click("add-layer-annotations", cx));
    let id = view.read_with(cx, |v, _| v.layers.selected);
    assert_eq!(id.kind(), LayerKind::Annotations);
    assert_ne!(id, LayerId::Annotations);
    cx.update(|w, cx| w.click(format!("manage-layer-{}", id.key()), cx));
    cx.update(|w, cx| w.click("duplicate-layer", cx));
    assert_ne!(view.read_with(cx, |v, _| v.layers.selected), id);
}

#[gpui_kit::test]
fn empty_processor_registries_render_and_cancel_safely(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let ids: Vec<_> = v
                .layers
                .records()
                .iter()
                .map(|l| l.id)
                .filter(|id| id.kind() != LayerKind::Audio)
                .collect();
            for id in ids {
                v.remove_layer(id, window, cx);
            }
            assert!(v.grid_analysis().is_none());
            assert!(v.layers.energy_result(&LayerId::Energy).is_none());
            assert!(v.layers.sections_result(&LayerId::Sections).is_none());
            assert!(v.layers.events_results().next().is_none());
            assert!(!v.cue_gesture_active());
            v.cancel_beat_analysis(window, cx);
            v.cancel_energy(LayerId::Energy, cx);
            v.cancel_sections(LayerId::Sections, cx);
            v.open_grid_settings(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("grid-analyze").label().is_some());
    });
    cx.simulate_keystrokes("escape space");
    view.read_with(cx, |v, _| assert!(v.grid_analysis().is_none()));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.remove_layer(LayerId::Audio, window, cx);
            assert!(v.layers.records().is_empty());
            assert!(v.label_editor(v.layers.selected).is_none());
            assert!(v.layers.appearances().next().is_none());
        });
        window.render_frame(cx);
    });
}

#[gpui_kit::test]
fn no_annotation_commands_are_safe_and_add_recreates_a_target(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.remove_layer(LayerId::Annotations, window, cx);
            assert_eq!(v.layers.annotation_target(), None);
            v.copy_cue(&crate::app::workspace::CopyCue, window, cx);
            v.duplicate_cue(&crate::app::workspace::DuplicateCue, window, cx);
            v.rename_cue(&crate::app::workspace::RenameCue, window, cx);
            v.begin_cue_rename(1, window, cx);
            v.delete_cue(&crate::app::workspace::DeleteCue, window, cx);
            v.color_cue(crate::annotations::cues::CueColor::default(), window, cx);
            v.apply_cue(window, cx);
            assert_eq!(v.layers.annotation_target(), None);
            assert!(v.renaming_cue.is_none());
            v.add_cue(&crate::app::workspace::AddCue, window, cx);
            let id = v.layers.annotation_target().unwrap();
            assert_ne!(id, LayerId::Annotations);
            assert_eq!(v.layers.cue(id).unwrap().items().len(), 1);
        });
        window.render_frame(cx);
    });
}

#[gpui_kit::test]
fn accepting_and_pasting_recreate_a_removed_annotation_target(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.remove_layer(LayerId::Annotations, window, cx);
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(
                    crate::processing::beat_detection::BeatAnalysis::from_events(
                        vec![1.25],
                        vec![],
                        100.0,
                    )
                    .unwrap(),
                ),
            );
            v.select_event_at(
                LayerId::Beats,
                1.25 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            assert_ne!(v.layers.selected, LayerId::Annotations);
            assert_eq!(v.layers.selected.kind(), LayerKind::Annotations);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .layer
                    .as_deref(),
                Some("beats")
            );
            v.copy_cue(&crate::app::workspace::CopyCue, window, cx);
            v.remove_layer(v.layers.selected, window, cx);
            v.paste_cue(&crate::app::workspace::PasteCue, window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            assert!(v.inspector.error.is_none());
        })
    });
}

#[gpui_kit::test]
fn duplicate_processor_acceptance_keeps_origin_and_destination_instances(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(
                    crate::processing::beat_detection::BeatAnalysis::from_events(
                        vec![1.25],
                        vec![],
                        100.0,
                    )
                    .unwrap(),
                ),
            );
            let second = v.duplicate_layer(LayerId::Beats, window, cx).unwrap();
            v.layers.test_record_mut(v.layers.selected).unwrap().label = "Second beat".into();
            v.select_event_at(second, 1.25 * v.viewport.pixels_per_second, window, cx);
            v.accept_event(window, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].name,
                "Second beat"
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .layer,
                Some(second.key().into())
            );
            v.select_event_at(
                LayerId::Beats,
                1.25 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            assert!(!v.event_accepted(LayerId::Beats, 1.25));
            assert_eq!(
                v.label_editor(v.layers.selected)
                    .unwrap()
                    .name
                    .read(cx)
                    .value(),
                ""
            );
            v.accept_event(window, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
            let target = v.add_layer(LayerKind::Annotations, window, cx).unwrap();
            v.select_event_at(second, 1.25 * v.viewport.pixels_per_second, window, cx);
            assert!(!v.event_accepted(second, 1.25));
            v.accept_event(window, cx);
            assert_eq!(v.layers.cue(target).unwrap().items().len(), 1);
            assert_eq!(v.layers.cue(LayerId::Annotations).unwrap().items().len(), 2);
        })
    });
}

#[gpui_kit::test]
fn layer_and_processor_menus_activate_the_focused_choice_with_keyboard(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-child-layer-audio", cx));
    focus_choice(cx, "add-child-energy");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_ne!(v.layers.selected, LayerId::Annotations)
    });
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.selected.kind()),
        LayerKind::Energy
    );
    cx.run_until_parked();
    let id = view.read_with(cx, |v, _| v.layers.selected);
    cx.update(|window, cx| {
        assert!(
            window.simulate_next_frame(cx) > 0,
            "Layout change must schedule a real follow-up frame"
        );
        window.draw(cx).clear(cx);
        let row = window.find(format!("lane-{}", id.key())).bounds();
        let timeline = view.read(cx).timeline_bounds;
        assert!(
            row.top() >= timeline.top() + gpui_kit::px(38.0) && row.bottom() <= timeline.bottom(),
            "added row: {row:?}; timeline: {timeline:?}"
        );
    });
    cx.update(|w, cx| w.click("energy-method-button", cx));
    focus_choice(cx, "energy-method-1");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.energy(id).unwrap().method,
            crate::processing::energy_detection::methods::Method::MomentaryLufs
        )
    });
}
#[gpui_kit::test]
fn stem_choices_preserve_the_other_setting_and_do_not_start_inference(cx: &mut TestAppContext) {
    use crate::processing::stem_separation::Model;
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Stem, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.update(|w, cx| w.click("stem-model-button", cx));
    cx.update(|w, cx| w.click(format!("stem-model-{}", Model::HtDemucs.id()), cx));
    cx.update(|w, cx| w.click("stem-output-button", cx));
    focus_choice(cx, "stem-output-instrumental");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        let settings = v.layers.stem(id).unwrap();
        assert_eq!(settings.model, Model::HtDemucs);
        assert_eq!(settings.stem, "instrumental");
        assert!(v.job(id).unwrap().token().is_none());
    });
}

fn focus_choice(cx: &mut gpui_kit::VisualTestContext, id: &'static str) {
    cx.update(|window, cx| {
        for _ in 0..48 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find(id).focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find(id).focused(), Some(true));
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn layer_color_keyboard_and_pointer_keep_menu_open_and_record_undo(cx: &mut TestAppContext) {
    use crate::{annotations::cues::CueColor, app::workspace::Menu};
    let (view, cx, _) = setup(cx);
    let id = view.update(cx, |v, cx| {
        v.history.clear();
        v.record_history(cx);
        v.layers.selected
    });
    let before = view.read_with(cx, |v, _| {
        v.layers
            .records()
            .iter()
            .find(|l| l.id == id)
            .unwrap()
            .color
    });
    cx.update(|w, cx| w.click(format!("manage-layer-{}", id.key()), cx));
    focus_choice(cx, "layer-color-Coral");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .records()
                .iter()
                .find(|l| l.id == id)
                .unwrap()
                .color,
            CueColor::Coral.rgb()
        );
        assert_eq!(v.layers.selected, id);
        assert_eq!(v.menus.root, Some(Menu::Manage(id)));
    });
    cx.update(|w, cx| w.click("layer-color-Amber", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .records()
                .iter()
                .find(|l| l.id == id)
                .unwrap()
                .color,
            CueColor::Amber.rgb()
        );
        assert_eq!(v.menus.root, Some(Menu::Manage(id)));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert_eq!(
                v.layers
                    .records()
                    .iter()
                    .find(|l| l.id == id)
                    .unwrap()
                    .color,
                CueColor::Coral.rgb()
            );
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert_eq!(
                v.layers
                    .records()
                    .iter()
                    .find(|l| l.id == id)
                    .unwrap()
                    .color,
                before
            );
        })
    });
}

#[gpui_kit::test]
fn layer_names_edit_inline_and_keep_type_and_controls_separate(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.double_click("select-layer-energy", cx));
    cx.update(|w, _| assert!(w.try_find("inline-layer-name").is_some()));
    cx.simulate_input("Bass movement");
    cx.simulate_keystrokes("enter");
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.find("select-layer-energy")
                .label()
                .unwrap()
                .contains("Bass movement")
        );
        assert_eq!(w.find("layer-type-energy").label(), Some("Energy"));
        let title = w.find("select-layer-energy").bounds();
        let controls = w.find("layer-controls-energy").bounds();
        assert!(controls.top() >= title.bottom());
        let rail = w.find("layer-energy").bounds();
        let lane = w.find("lane-energy").bounds();
        assert_eq!(
            (rail.top(), rail.size.height),
            (lane.top(), lane.size.height)
        );
        w.double_click("select-layer-energy", cx);
    });
    cx.simulate_input("Cancelled");
    cx.simulate_keystrokes("escape");
    cx.update(|w, _| {
        assert!(
            w.find("select-layer-energy")
                .label()
                .unwrap()
                .contains("Bass movement")
        )
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.binding(LayerId::Energy).unwrap().parent,
            Some(LayerId::Audio)
        )
    });
}

#[gpui_kit::test]
fn new_song_starts_with_audio_and_cues_and_reuses_requested_analysis(cx: &mut TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup_layers(
        cx,
        crate::app::preferences::Preferences::at(None),
        Layers::default(),
    );
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.records().iter().map(|r| r.id).collect::<Vec<_>>(),
            [LayerId::Audio, LayerId::Annotations]
        );
        assert!(v.grid_analysis_layer.is_none());
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.0), gpui_kit::px(740.0)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.find("lane-audio").bounds().size.height > w.find("cue-lane").bounds().size.height
        );
        w.click("inspector-toggle", cx);
    });
    for _ in 0..2 {
        cx.update(|w, cx| w.click("analysis", cx));
        cx.update(|w, cx| w.click("analysis-energy", cx));
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.records().len(), 3);
            let id = v.layers.selected;
            assert_eq!(id.kind(), LayerKind::Energy);
            assert!(v.inspector_open);
            assert_eq!(v.layers.name(id), "Energy");
            assert!(v.layers.expanded(id));
        });
    }
    cx.update(|w, cx| w.click("analysis", cx));
    cx.update(|w, cx| w.click("analysis-changes", cx));
    view.read_with(cx, |v, _| {
        let layer = v.layers.record(v.layers.selected).unwrap();
        assert_eq!(layer.id.kind(), LayerKind::Changes);
        assert_eq!(layer.parent.unwrap().kind(), LayerKind::Energy);
    });
}

#[gpui_kit::test]
fn analysis_menu_uses_the_audio_branch_of_a_nested_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let audio = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let audio = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            let energy = v.add_child_layer(LayerKind::Energy, audio, w, cx).unwrap();
            v.add_child_layer(LayerKind::Changes, energy, w, cx)
                .unwrap();
            audio
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("analysis", cx));
    cx.update(|w, cx| w.click("analysis-beats", cx));
    view.read_with(cx, |v, _| {
        let beats = v.layers.record(v.layers.selected).unwrap();
        assert_eq!(beats.id.kind(), LayerKind::Beats);
        assert_eq!(beats.parent, Some(audio));
    });
}
