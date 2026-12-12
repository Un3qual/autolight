use crate::app::workspace::Menu;
use crate::{
    layers::{LayerId, LayerKind, Placement},
    processing::{beat_detection::BeatAnalysis, inputs::audio::AudioInput},
    tests::support::setup,
};
use gpui_kit::{TestAppContext, point, px, size, test::TestWindowExt};
use std::sync::{Arc, atomic::Ordering};

#[gpui_kit::test]
fn layer_parenting_row_menu_targets_clicked_layer(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    let (p, h) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for id in v.layers.records().iter().map(|l| l.id).collect::<Vec<_>>() {
                if !matches!(id, LayerId::Audio | LayerId::Annotations) {
                    v.remove_layer(id, w, cx);
                }
            }
            let p = v
                .add_child_layer(LayerKind::Percussive, LayerId::Audio, w, cx)
                .unwrap();
            let h = v.add_child_layer(LayerKind::Harmonic, p, w, cx).unwrap();
            v.select_layer(LayerId::Annotations, w, cx);
            (p, h)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        assert!(
            w.try_find("add-child-layer").is_none(),
            "the child control belongs to each row"
        );
        for id in [LayerId::Audio, p, h, LayerId::Annotations] {
            let row = w.find(format!("layer-{}", id.key())).bounds();
            let control = w.find(format!("add-child-layer-{}", id.key())).bounds();
            assert!(control.left() >= row.left() && control.right() <= row.right());
            assert!(
                control.top() >= row.top() && control.bottom() <= row.bottom(),
                "{id:?}: control {control:?}, row {row:?}"
            );
        }
        w.click(format!("add-child-layer-{}", p.key()), cx);
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, LayerId::Annotations)
    });
    cx.update(|w, cx| {
        assert!(w.try_find("add-child-audio").is_none());
        assert!(w.try_find("add-child-harmonic").is_some());
        // Changing selection while open must not retarget the clicked row's menu.
        view.update(cx, |v, cx| v.select_layer(h, w, cx));
    });
    cx.update(|w, cx| w.click("add-child-onset-strength", cx));
    let onset = view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected.kind(), LayerKind::OnsetStrength);
        assert_eq!(v.layers.binding(v.layers.selected).unwrap().parent, Some(p));
        v.layers.selected
    });
    cx.update(|w, cx| {
        w.click(format!("add-child-layer-{}", onset.key()), cx);
        assert!(w.try_find("add-child-harmonic").is_none());
        assert!(w.try_find("add-child-onset-strength").is_none());
        assert!(w.try_find("add-child-annotations").is_some());
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, _| assert!(w.try_find("add-child-annotations").is_none()));
    cx.update(|w, cx| {
        w.click(format!("add-child-layer-{}", onset.key()), cx);
        view.update(cx, |v, cx| {
            v.remove_layer(onset, w, cx);
            assert!(!matches!(v.menus.root, Some(Menu::Child(_))));
        });
    });
    cx.run_until_parked();
    cx.update(|w, _| assert!(w.try_find("add-child-annotations").is_none()));
}

#[gpui_kit::test]
fn layer_parenting_completed_results_reject_changed_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (_, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let unready = cx
        .update(|w, cx| view.update(cx, |v, cx| v.add_layer(LayerKind::Harmonic, w, cx).unwrap()));
    for kind in [
        LayerKind::Energy,
        LayerKind::Changes,
        LayerKind::Events,
        LayerKind::OnsetStrength,
        LayerKind::Sections,
        LayerKind::Beats,
        LayerKind::Downbeats,
    ] {
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = crate::tests::support::add_under(v, kind, h, w, cx);
                if kind.is_energy() {
                    v.analyze_energy(w, cx);
                } else if kind.is_curve_event() {
                    v.analyze_selected_events(cx);
                } else if kind.is_onset() {
                    v.analyze_onsets(w, cx);
                } else if kind == LayerKind::Sections {
                    v.analyze_sections(w, cx);
                } else {
                    let mut output =
                        BeatAnalysis::from_events(vec![0.0, 0.25, 0.5, 0.75], vec![0.0], 1.0)
                            .unwrap();
                    output.audio_input = Some(v.analysis_source(id).unwrap().provenance());
                    let token = v
                        .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                        .unwrap();
                    v.publish_test_beats(
                        v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                        &token,
                        Ok(output),
                        1.0,
                    );
                }
                id
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let binding = v.layers.binding(id).unwrap();
                let applied = v.applied_input(id).unwrap().clone();
                let input = v.analysis_source(id).unwrap();
                let token = v.begin_job(id).unwrap();
                let before = v.layers.records().to_vec();
                assert!(
                    v.reparent_layer(
                        id,
                        Placement {
                            parent: None,
                            before: None
                        },
                        cx
                    )
                    .is_err(),
                    "{kind:?}: moving results from Harmonic audio to Original must be rejected"
                );
                assert_eq!(v.layers.records(), before);
                assert_eq!(v.layers.binding(id), Some(binding));
                assert_eq!(v.applied_input(id), Some(&applied));
                assert!(v.input_queries().input_is_current(id, &input));
                assert!(!token.load(Ordering::Relaxed));
                assert!(
                    v.reparent_layer(
                        id,
                        Placement {
                            parent: Some(unready),
                            before: None
                        },
                        cx
                    )
                    .is_err()
                );
                assert_eq!(v.layers.records(), before);
                assert!(!token.load(Ordering::Relaxed));
                // The drag preview uses the same rejection, before releasing.
                let anchor = point(
                    v.timeline_bounds.origin.x - px(80.0),
                    v.timeline_bounds.origin.y + px(50.0),
                );
                let root_gutter = point(
                    v.timeline_bounds.origin.x - px(175.0),
                    v.timeline_bounds.origin.y + px(39.0),
                );
                v.begin_layer_edit(id, false, anchor, w, cx);
                v.preview_layer_edit(root_gutter, cx);
                assert!(v.layer_drop_feedback().is_some());
                assert!(v.layer_drop_target().is_some_and(|(_, valid)| !valid));
                v.finish_layer_edit(w, cx);
                assert_eq!(v.layers.records(), before);
                assert!(!token.load(Ordering::Relaxed));
            })
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(h, w, cx);
            let before = v.layers.records().to_vec();
            let output = v.resolve_source(AudioInput::Layer(h)).unwrap();
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(h), cx);
            v.playback.seek(0.1);
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            assert!(
                v.reparent_layer(
                    h,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            assert_eq!(v.layers.records(), before);
            assert_eq!(v.audition, AudioInput::Layer(h));
            let after = v.playback.desired();
            assert_eq!(
                (
                    after.revision,
                    after.source_revision,
                    after.seek_revision,
                    after.seconds,
                    after.playing
                ),
                (
                    desired.revision,
                    desired.source_revision,
                    desired.seek_revision,
                    desired.seconds,
                    desired.playing
                )
            );
            assert!(Arc::ptr_eq(
                after.source.as_ref().unwrap(),
                desired.source.as_ref().unwrap()
            ));
            assert_eq!(
                v.resolve_source(AudioInput::Layer(h)).unwrap().key,
                output.key
            );
        })
    });
}

#[gpui_kit::test]
fn layer_parenting_checks_descendants_and_revalidates_on_release(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, _) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let clone = v.duplicate_layer(p, w, cx).unwrap();
            let alias = v.add_layer(LayerKind::Audio, w, cx).unwrap();
            let before = v.layers.records().to_vec();
            // The clone root matches Original, but its retained descendant output
            // was computed from the original branch, not the cloned parent.
            assert!(
                v.reparent_layer(
                    clone,
                    Placement {
                        parent: Some(alias),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            assert_eq!(v.layers.records(), before);
            let leaf = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let anchor = point(
                v.timeline_bounds.origin.x - px(80.0),
                v.timeline_bounds.origin.y + px(39.0),
            );
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == p)
                .unwrap();
            let target = point(
                anchor.x,
                v.timeline_bounds.origin.y + px(row.top + row.height / 2.0),
            );
            v.begin_layer_edit(leaf, false, anchor, w, cx);
            v.preview_layer_edit(target, cx);
            assert!(v.layer_drop_target().unwrap().1);
            // A job may complete while the drop is being previewed.
            let input = v.analysis_source(leaf).unwrap();
            let token = v.begin_job(leaf).unwrap();
            let result = crate::processing::hpss::separate(
                &input.audio.source,
                crate::processing::hpss::Component::Harmonic,
                crate::processing::hpss::Settings::default(),
                &std::sync::atomic::AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            v.finish_hpss(
                leaf,
                &input,
                &token,
                crate::processing::hpss::Settings::default(),
                Ok(result),
                cx,
            );
            v.finish_layer_edit(w, cx);
            assert_eq!(v.layers.binding(leaf).unwrap().parent, Some(LayerId::Audio));
            assert!(!v.input_stale(leaf));
        })
    });
}

#[gpui_kit::test]
fn layer_parenting_preserves_reorder_unprocessed_and_manual_moves(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let input = v.analysis_source(h).unwrap();
            v.reparent_layer(
                h,
                Placement {
                    parent: input.binding.parent,
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert!(v.input_queries().input_is_current(h, &input));
            let leaf = v.add_child_layer(LayerKind::Harmonic, h, w, cx).unwrap();
            let token = v.begin_job(leaf).unwrap();
            v.reparent_layer(
                leaf,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert!(token.load(Ordering::Relaxed));
            assert_eq!(v.layers.binding(leaf).unwrap().parent, Some(LayerId::Audio));
            v.select_layer(LayerId::Annotations, w, cx);
            v.layers.active_cues_mut().unwrap().add_point(0.1, None);
            let cues = v.layers.active_cues().unwrap().items().to_vec();
            v.reparent_layer(
                LayerId::Annotations,
                Placement {
                    parent: Some(h),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert_eq!(v.layers.active_cues().unwrap().items(), cues.as_slice());
            // Moving between explicit Original views keeps the audio input.
            let result = v
                .add_child_layer(LayerKind::Beats, LayerId::Audio, w, cx)
                .unwrap();
            let mut output =
                BeatAnalysis::from_events(vec![0.0, 0.05, 0.1, 0.15], vec![0.0], 8193.0 / 48000.0)
                    .unwrap();
            let input = v.analysis_source(result).unwrap();
            output.audio_input = Some(input.provenance());
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(output),
                8193.0 / 48000.0,
            );
            let alias = v.add_layer(LayerKind::Audio, w, cx).unwrap();
            v.reparent_layer(
                result,
                Placement {
                    parent: Some(alias),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert_eq!(
                v.analysis_source(result).unwrap().audio.key,
                input.audio.key
            );
            assert_eq!(v.applied_input(result).unwrap().key, input.audio.key);
            // Repeated moves between Original views leave every stored PCM stage
            // in this computed branch derived from the same audio.
            v.reparent_layer(
                p,
                Placement {
                    parent: Some(alias),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.reparent_layer(
                p,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: None,
                },
                cx,
            )
            .unwrap();
        })
    });
}
