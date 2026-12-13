use crate::layers::LayerId;
use crate::processing::event_detection::*;
#[gpui_kit::test]
fn regions_editor_roundtrip(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v
                .add_child_layer(crate::layers::LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            for mode in [RegionMode::Above, RegionMode::Below] {
                let settings = DetectorSettings::Regions(RegionSettings {
                    mode,
                    exit: if mode == RegionMode::Above {
                        45.0
                    } else {
                        55.0
                    },
                    minimum_duration_seconds: 1.0,
                    join_gap_seconds: 0.2,
                    ..Default::default()
                });
                *v.layers.detector_mut(id).unwrap() = Config::new(settings);
                v.reconfigure_numeric_controls(id, cx);
                assert_eq!(v.layers.detector_settings(id).unwrap(), settings);
                let entry = if mode == RegionMode::Above {
                    40.0
                } else {
                    60.0
                };
                v.set_numeric_value(id, "entry", entry, cx);
                v.layers.test_record_mut(id).unwrap().settings.constrain();
                v.reconfigure_numeric_controls(id, cx);
                let DetectorSettings::Regions(s) = v.layers.detector_settings(id).unwrap() else {
                    panic!()
                };
                assert_eq!(s.exit, entry);
                assert_eq!(v.numeric_value(id, "exit", cx), entry);
            }
            assert_eq!(
                Config::new(DetectorSettings::default()).settings().unwrap(),
                DetectorSettings::default()
            );
        })
    });
}
