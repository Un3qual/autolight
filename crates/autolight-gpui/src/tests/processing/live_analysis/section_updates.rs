use super::*;

#[gpui_kit::test]
fn section_reanalysis_requirement_survives_inspector_remount(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let original = prepare_sections(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.sections_mut(LayerId::Sections).unwrap().algorithm =
                sections::Algorithm::Sonara;
            assert_eq!(
                v.queue_live_update(LayerId::Sections, true, cx)
                    .unwrap_err(),
                "Reanalyze to use Sonara"
            );
            v.select_layer(LayerId::Energy, w, cx);
            v.select_layer(LayerId::Sections, w, cx);
            assert_eq!(
                v.numeric_controls_for(LayerId::Sections)
                    .unwrap()
                    .error
                    .as_deref(),
                Some("Reanalyze to use Sonara")
            );
            assert!(Arc::ptr_eq(
                &original,
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            v.layers.sections_mut(LayerId::Sections).unwrap().algorithm =
                original.settings.algorithm;
            v.select_layer(LayerId::Energy, w, cx);
            v.select_layer(LayerId::Sections, w, cx);
            assert!(
                v.numeric_controls_for(LayerId::Sections)
                    .unwrap()
                    .error
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn live_section_selection_reuses_scores_and_only_publishes_latest_intent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let original = prepare_sections(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            change_sections(v, 30.0, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| view.update(cx, |v, cx| change_sections(v, 90.0, w, cx)));
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let current = v
            .layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(v.layers.sections_result(&LayerId::Sections).unwrap().run, 2);
        assert_eq!(current.settings.sensitivity, 90.0);
        assert!(
            Arc::ptr_eq(&original.scores, &current.scores),
            "selection-only live edits recomputed novelty scores"
        );
        assert_eq!(current.audio_input, original.audio_input);
        let expected: Vec<_> = std::iter::once(0.0)
            .chain(
                current
                    .scores
                    .profile()
                    .derive(current.settings, &AtomicBool::new(false))
                    .unwrap()
                    .into_iter()
                    .map(|t| t as f32),
            )
            .collect();
        assert_eq!(current.starts, expected);
    });
}

#[gpui_kit::test]
fn cached_section_hits_cannot_publish_after_cancel_source_change_or_undo(cx: &mut TestAppContext) {
    for action in ["cancel", "source", "undo"] {
        let (view, cx, _) = setup(cx);
        let original = prepare_sections(&view, cx);
        let gate = Arc::new(Gate::default());
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
                change_sections(v, 90.0, w, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| match action {
                "cancel" => v.cancel_sections(LayerId::Sections, cx),
                "source" => {
                    v.import.revision = 1;
                    v.sources
                        .set_original(1, crate::tests::support::readable_source());
                }
                _ => v.undo_cue(&crate::app::workspace::UndoCue, w, cx),
            })
        });
        gate.release();
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(
                Arc::ptr_eq(
                    &original,
                    v.layers
                        .sections_result(&LayerId::Sections)
                        .unwrap()
                        .output
                        .as_ref()
                        .unwrap()
                ),
                "{action}"
            );
            assert_eq!(
                v.layers.sections_result(&LayerId::Sections).unwrap().run,
                1,
                "{action}"
            );
            assert!(!v.live_running(LayerId::Sections), "{action}");
        });
    }
}

#[gpui_kit::test]
fn equivalent_energy_and_section_release_preserves_applied_arcs(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let sections = prepare_sections(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.queue_live_update(LayerId::Sections, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &sections,
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ))
    });
    let energy = view.update(cx, |v, _| {
        crate::tests::support::import_tone(v);
        crate::tests::support::install_energy_scene(v, LayerId::Energy, Default::default(), None);
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &energy,
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(Arc::ptr_eq(
            &sections,
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
    });
}
