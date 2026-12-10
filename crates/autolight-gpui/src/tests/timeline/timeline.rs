use crate::{
    layers::{LayerId, LayerKind},
    tests::support::setup,
};
use autolight_audio::test_support::AudioFixture;
use gpui_kit::{TestAppContext, px, size, test::TestWindowExt};

#[gpui_kit::test]
fn waveform_traversal_skips_masked_rows_and_keeps_partial_rows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let audio = AudioFixture::new(8000, 1, 8192, |n, _| (n as f32 * 0.3).sin() * 0.5);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, audio.source.clone());
            v.viewport = autolight_audio::viewport::Viewport::new(
                audio.source.duration_seconds(),
                v.width(),
            );
            for _ in 0..7 {
                v.duplicate_layer(LayerId::Audio, w, cx).unwrap();
            }
            for layer in v.layers.test_records_mut() {
                layer.header.visible = layer.id.kind() == LayerKind::Audio;
                layer.header.height = Some(80.0);
            }
            v.layers.selected = LayerId::Audio;
            v.reveal_layer = None;
            cx.notify();
        });
    });
    cx.run_until_parked();
    for (width, height) in [(820.0, 460.0), (1000.0, 520.0)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|w, cx| w.render_frame(cx));
        for offset in [80.0, 79.0] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.layer_offset = offset;
                    v.reveal_layer = None;
                    v.perf.borrow_mut().waveform_peak_visits.clear();
                    cx.notify();
                });
                w.render_frame(cx);
                view.read_with(cx, |v, _| {
                    let counts = &v.perf.borrow().waveform_peak_visits;
                    let original = counts.get(&LayerId::Audio).copied().unwrap_or(0);
                    if offset == 80.0 {
                        assert_eq!(original, 0, "a row ending at the ruler is fully masked");
                    } else {
                        assert!(
                            original > 0,
                            "one visible pixel must retain waveform traversal"
                        );
                    }
                    let bottom = f32::from(v.timeline_bounds.size.height);
                    let rows = v.layer_rows();
                    let partial = rows
                        .iter()
                        .find(|r| r.top < bottom && r.top + r.height > bottom)
                        .expect("fixture must cross the bottom of the content mask");
                    assert!(
                        counts
                            .get(&partial.layer.id)
                            .is_some_and(|count| *count > 0)
                    );
                    let offscreen: Vec<_> = rows.iter().filter(|r| r.top >= bottom).collect();
                    assert!(!offscreen.is_empty());
                    for row in offscreen {
                        assert!(
                            !counts.contains_key(&row.layer.id),
                            "offscreen row {:?} still traversed peaks",
                            row.layer.id
                        );
                    }
                });
            });
        }
    }
}

#[gpui_kit::test]
fn curve_traversal_skips_masked_rows_and_keeps_partial_rows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_region_steps(v);
            let output = v
                .layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .clone();
            for _ in 0..7 {
                let id = v.duplicate_layer(LayerId::Energy, w, cx).unwrap();
                v.layers.energy_result_mut(&id).unwrap().output = output.clone();
            }
            for layer in v.layers.test_records_mut() {
                layer.header.visible =
                    matches!(layer.id.kind(), LayerKind::Audio | LayerKind::Energy);
                layer.header.height = Some(80.0);
            }
            v.layers.selected = LayerId::Energy;
            v.reveal_layer = None;
            cx.notify();
        })
    });
    cx.run_until_parked();
    for (width, height) in [(820.0, 460.0), (1000.0, 520.0)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|w, cx| w.render_frame(cx));
        for offset in [160.0, 158.0] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.layer_offset = offset;
                    v.reveal_layer = None;
                    v.perf.borrow_mut().lane_geometry_visits.clear();
                    cx.notify();
                });
                w.render_frame(cx);
                view.read_with(cx, |v, _| {
                    let counts = &v.perf.borrow().lane_geometry_visits;
                    let original = counts.get(&LayerId::Energy).copied().unwrap_or(0);
                    assert_eq!(original > 0, offset == 158.0);
                    let bottom = f32::from(v.timeline_bounds.size.height);
                    let rows = v.layer_rows();
                    let partial = rows
                        .iter()
                        .find(|r| r.top < bottom && r.top + r.height > bottom)
                        .unwrap();
                    assert!(counts.get(&partial.layer.id).is_some_and(|n| *n > 0));
                    let offscreen: Vec<_> = rows.iter().filter(|r| r.top >= bottom).collect();
                    assert!(!offscreen.is_empty());
                    assert!(offscreen.iter().all(|r| !counts.contains_key(&r.layer.id)));
                });
            });
        }
    }
}

#[gpui_kit::test]
fn span_geometry_skips_masked_regions_and_sections_but_keeps_partial_rows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for kind in [LayerKind::Regions, LayerKind::Sections] {
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                crate::tests::support::install_region_steps(v);
                let id = if kind == LayerKind::Regions {
                    v.add_child_layer(kind, LayerId::Energy, w, cx).unwrap()
                } else {
                    let profile = crate::processing::section_detection::dsp::Profile {
                        levels_db: vec![-20.0; 40],
                        sonara_boundaries: None,
                        features: vec![[0.0; 25]; 40],
                        step_seconds: 0.5,
                        duration: 20.0,
                    };
                    let mut output = crate::processing::section_detection::SectionAnalysis::derive(
                        std::sync::Arc::new(profile),
                        Default::default(),
                        &std::sync::atomic::AtomicBool::new(false),
                    )
                    .unwrap();
                    output.starts = vec![0.0, 4.0, 8.0, 12.0, 16.0];
                    v.layers
                        .sections_result_mut(&LayerId::Sections)
                        .unwrap()
                        .output = Some(std::sync::Arc::new(output));
                    LayerId::Sections
                };
                v.layers.selected = id;
                v.reveal_layer = None;
                id
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                for _ in 0..7 {
                    let copy = v.duplicate_layer(id, w, cx).unwrap();
                    if kind == LayerKind::Regions {
                        v.layers.events_result_mut(&copy).unwrap().output =
                            v.layers.events_result(&id).unwrap().output.clone();
                    } else {
                        v.layers.sections_result_mut(&copy).unwrap().output =
                            v.layers.sections_result(&id).unwrap().output.clone();
                    }
                }
                for layer in v.layers.test_records_mut() {
                    layer.header.visible =
                        matches!(layer.id.kind(), LayerKind::Audio | LayerKind::Energy)
                            || layer.id.kind() == kind;
                    layer.header.height = Some(80.0);
                }
                v.layer_offset = 0.0;
                v.reveal_layer = None;
                cx.notify();
            })
        });
        cx.simulate_resize(size(px(820.0), px(460.0)));
        cx.update(|w, cx| w.render_frame(cx));
        let masked_offset = view.read_with(cx, |v, _| {
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == id)
                .unwrap();
            row.top + row.height + v.layer_offset - crate::layers::RULER_HEIGHT
        });
        for offset in [masked_offset, masked_offset - 2.0] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.layer_offset = offset;
                    v.reveal_layer = None;
                    v.perf.borrow_mut().lane_geometry_visits.clear();
                    cx.notify();
                });
                w.render_frame(cx);
                view.read_with(cx, |v, _| {
                    let counts = &v.perf.borrow().lane_geometry_visits;
                    assert_eq!(
                        counts.get(&id).is_some_and(|n| *n > 0),
                        offset < masked_offset,
                        "{kind:?} requested={offset} actual={} rows={:?}",
                        v.layer_offset,
                        v.layer_rows()
                            .iter()
                            .map(|r| (r.layer.id, r.top, r.height))
                            .collect::<Vec<_>>()
                    );
                    let bottom = f32::from(v.timeline_bounds.size.height);
                    let rows = v.layer_rows();
                    let partial = rows
                        .iter()
                        .find(|r| {
                            r.layer.id.kind() == kind && r.top < bottom && r.top + r.height > bottom
                        })
                        .unwrap();
                    assert!(
                        counts.get(&partial.layer.id).is_some_and(|n| *n > 0),
                        "{kind:?}"
                    );
                    assert!(
                        rows.iter()
                            .filter(|r| r.top >= bottom)
                            .all(|r| !counts.contains_key(&r.layer.id))
                    );
                });
            });
        }
    }
}
