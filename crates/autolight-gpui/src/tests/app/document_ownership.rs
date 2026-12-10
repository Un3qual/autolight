use crate::tests::support::setup;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn switching_inspectors_finishes_the_focused_annotation_label_edit(cx: &mut TestAppContext) {
    use crate::layers::LayerId;
    use gpui_kit::test::TestWindowExt;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.reconcile_dependents(LayerId::Energy, cx);
            v.select_layer(LayerId::Changes, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(LayerId::Changes, 5.0 * v.viewport.pixels_per_second, w, cx);
            assert!(v.event_selection().is_some());
            v.record_history(cx);
        });
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            v.label_editor(LayerId::Changes)
                .unwrap()
                .name
                .update(cx, |input, cx| {
                    input.focus(w, cx);
                });
        });
        w.render_frame(cx);
    });
    cx.simulate_input("Impact");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.history_label_edit == Some(LayerId::Changes));
        assert_eq!(v.layers.record(LayerId::Changes).unwrap().label, "Impact");
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Sections, w, cx)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.history_label_edit.is_none());
            assert!(v.history.can_undo());
            v.undo_document(false, w, cx);
            assert!(v.layers.record(LayerId::Changes).unwrap().label.is_empty());
        })
    });
}

#[gpui_kit::test]
fn history_roundtrips_authored_settings_without_mounting_controls(cx: &mut TestAppContext) {
    use crate::{document::settings::Settings, layers::LayerId};
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.numeric_controls_for(LayerId::Energy).is_none());
            v.record_history(cx);
            let Settings::Energy(c) =
                &mut v.layers.test_record_mut(LayerId::Energy).unwrap().settings
            else {
                panic!("energy record");
            };
            c.smoothing_seconds = 1.25;
            c.attack_seconds = 0.075;
            v.record_history(cx);
            v.undo_document(false, w, cx);
            assert_ne!(
                v.layers.energy(LayerId::Energy).unwrap().smoothing_seconds,
                1.25
            );
            v.undo_document(true, w, cx);
            let c = v.layers.energy(LayerId::Energy).unwrap();
            assert_eq!(c.smoothing_seconds, 1.25);
            assert_eq!(c.attack_seconds, 0.075);
            assert!(v.numeric_controls_for(LayerId::Energy).is_none());
            v.select_layer(LayerId::Energy, w, cx);
            assert_eq!(v.numeric_value(LayerId::Energy, "smoothing", cx), 1.25);
            let copy = v.duplicate_layer(LayerId::Energy, w, cx).unwrap();
            assert_eq!(v.layers.energy(copy).unwrap().smoothing_seconds, 1.25);
            assert_eq!(v.editors.numeric.iter().count(), 1);
        })
    });
}

#[gpui_kit::test]
fn mounted_controls_cannot_overwrite_document_settings_during_processing(cx: &mut TestAppContext) {
    use crate::layers::LayerId;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            assert_ne!(v.numeric_value(LayerId::Energy, "smoothing", cx), 1.25);
            v.layers
                .energy_mut(LayerId::Energy)
                .unwrap()
                .smoothing_seconds = 1.25;
            let _ = v.queue_live_update(LayerId::Energy, true, cx);
            assert_eq!(
                v.layers.energy(LayerId::Energy).unwrap().smoothing_seconds,
                1.25
            );
            assert_eq!(v.numeric_value(LayerId::Energy, "smoothing", cx), 1.25);
        })
    });
}

#[gpui_kit::test]
fn invalid_authored_settings_remain_visible_after_remounting_controls(cx: &mut TestAppContext) {
    use crate::{
        layers::LayerId,
        processing::energy_detection::methods::{Band, Method},
    };
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
            let config = v.layers.energy_mut(LayerId::Energy).unwrap();
            config.method = Method::Multiband;
            config.band = Band::Weighted;
            config.band_weights = [0.0; 3];
            assert!(v.queue_live_update(LayerId::Energy, true, cx).is_err());
            assert!(
                v.numeric_controls_for(LayerId::Energy)
                    .unwrap()
                    .error
                    .is_some()
            );
            v.select_layer(LayerId::Sections, w, cx);
            v.select_layer(LayerId::Energy, w, cx);
            assert!(
                v.numeric_controls_for(LayerId::Energy)
                    .unwrap()
                    .error
                    .is_some()
            );
        })
    });
}
