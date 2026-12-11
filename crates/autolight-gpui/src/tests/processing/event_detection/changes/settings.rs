use crate::layers::LayerId;
use crate::processing::event_detection::*;
#[gpui_kit::test]
fn energy_changes_editor_defaults_and_units(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = LayerId::Changes;
            v.select_layer(id, w, cx);
            assert_eq!(
                v.layers.detector_settings(id).unwrap(),
                DetectorSettings::Changes(Default::default())
            );
            let editor = v.numeric_controls_for(id).unwrap();
            assert_eq!(
                (
                    editor["spacing"].state.read(cx).min_value(),
                    editor["spacing"].state.read(cx).max_value()
                ),
                (0.25, 30.0)
            );
            v.set_numeric_value(id, "window", 0.5, cx);
            v.set_numeric_value(id, "spacing", 0.75, cx);
            assert_eq!(
                v.layers.detector_settings(id).unwrap(),
                DetectorSettings::Changes(ChangeSettings {
                    window_seconds: 0.5,
                    spacing_seconds: 0.75,
                    ..Default::default()
                })
            );
        })
    });
}
