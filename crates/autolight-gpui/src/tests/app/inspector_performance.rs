//! Focused release probes: build, isolated inspector frame, and full workspace frame.
use crate::{
    app::{preferences::Preferences, workspace::Workspace},
    layers::{LayerId, LayerKind, Placement},
    tests::support::{measure::measure, metadata_source, setup},
};
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Render, TestAppContext, VisualTestContext, Window,
    div, prelude::*, px, test::TestWindowExt,
};

struct InspectorOnly(Entity<Workspace>);
impl Render for InspectorOnly {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(1000.0)).child(self.0.update(cx, |v, cx| {
            v.mount_layer_controls(v.layers.selected, window, cx);
            crate::layers::inspector::render(v, 900.0, cx).into_any_element()
        }))
    }
}
fn isolated(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let mut model = None;
    let (_, cx) = cx.add_window_view(|w, cx| {
        let workspace = cx.new(|cx| {
            Workspace::with_layers(
                w,
                cx,
                Preferences::at(None),
                crate::layers::Layers::with_analysis(),
            )
        });
        model = Some(workspace.clone());
        let panel = cx.new(|_| InspectorOnly(workspace));
        gpui_kit::base::Root::new(panel, w, cx)
    });
    let model = model.unwrap();
    model.update(cx, |v, _| {
        let source = metadata_source("test.wav");

        v.sources.set_original(0, source);
    });
    (model, cx)
}
const KINDS: [LayerKind; 14] = [
    LayerKind::Audio,
    LayerKind::Beats,
    LayerKind::OnsetStrength,
    LayerKind::Energy,
    LayerKind::Events,
    LayerKind::Changes,
    LayerKind::Regions,
    LayerKind::BeatFilter,
    LayerKind::RegionFilter,
    LayerKind::Sections,
    LayerKind::Density,
    LayerKind::FrequencyBalance,
    LayerKind::Harmonic,
    LayerKind::Stem,
];
fn run(view: Entity<Workspace>, cx: &mut VisualTestContext, prefix: &str) {
    for kind in KINDS {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id =
                    if let Some(layer) = v.layers.records().iter().find(|r| r.id.kind() == kind) {
                        layer.id
                    } else {
                        let parent = match kind {
                            LayerKind::Regions => LayerId::Energy,
                            LayerKind::BeatFilter
                            | LayerKind::RegionFilter
                            | LayerKind::Density => LayerId::Events,
                            _ => LayerId::Audio,
                        };
                        let id = v
                            .layers
                            .insert(
                                kind,
                                Placement {
                                    parent: Some(parent),
                                    before: None,
                                },
                            )
                            .unwrap();
                        v.install_layer(id, None);
                        id
                    };
                v.select_layer(id, w, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..10 {
                w.render_frame(cx);
            }
            let root = w.find("layer-inspector").bounds().origin;
            for key in [
                "layer-inspector",
                "layer-analyze",
                "layer-status",
                "energy-smoothing",
                "energy-bin",
                "energy-method-button",
                "energy-aggregation-button",
                "events-detector-button",
                "section-algorithm-button",
                "section-sensitivity",
                "section-context",
                "section-minimum",
                "descriptor-window",
                "descriptor-ceiling",
                "hpss-time-button",
                "hpss-frequency-button",
                "hpss-separate",
                "hpss-status",
                "stem-model-button",
                "stem-output-button",
                "stem-separate",
                "adaptive-peaks-sensitivity",
                "changes-sensitivity",
                "changes-window",
                "changes-spacing",
                "regions-entry",
                "regions-exit",
                "regions-minimum-duration",
                "regions-join-gaps",
                "beat-filter-strength",
                "region-filter-source-button",
                "region-filter-mode",
            ] {
                if let Some(e) = w.try_find(key) {
                    let bounds = e.bounds();
                    eprintln!(
                        "INSPECTOR_GEOMETRY {prefix}-{kind:?} {key} {:?} {:?} {:?} {:?}",
                        bounds.origin - root,
                        bounds.size,
                        e.disabled(),
                        e.label()
                    );
                }
            }
            measure(&format!("{prefix}-build-{kind:?}"), 256, || {
                view.update(cx, |v, cx| {
                    crate::layers::inspector::render(v, 900.0, cx).into_any_element()
                })
            });
            measure(
                &format!("{prefix}-frame-{kind:?}"),
                if prefix == "only" { 128 } else { 16 },
                || w.render_frame(cx),
            );
        });
    }
}
#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn full(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    run(view, cx, "full");
}
#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn only(cx: &mut TestAppContext) {
    let (view, cx) = isolated(cx);
    run(view, cx, "only");
}

fn state(view: &Entity<Workspace>, cx: &mut VisualTestContext, name: &str) {
    cx.run_until_parked();
    cx.update(|w, cx| {
        for _ in 0..10 {
            w.render_frame(cx);
        }
        let root = w.find("layer-inspector").bounds().origin;
        for key in [
            "layer-inspector",
            "layer-analyze",
            "layer-status",
            "accept-event",
            "energy-low-weight",
            "energy-mid-weight",
            "energy-high-weight",
            "energy-attack",
            "energy-release",
            "section-groups",
            "section-minimum",
            "events-name",
            "event-color",
            "adaptive-peaks-sensitivity",
            "beat-filter-strength",
        ] {
            if let Some(e) = w.try_find(key) {
                let b = e.bounds();
                eprintln!(
                    "INSPECTOR_GEOMETRY {name} {key} {:?} {:?} {:?} {:?}",
                    b.origin - root,
                    b.size,
                    e.disabled(),
                    e.label()
                );
            }
        }
        measure(&format!("{name}-build"), 256, || {
            view.update(cx, |v, cx| {
                crate::layers::inspector::render(v, 900.0, cx).into_any_element()
            })
        });
        measure(&format!("{name}-frame"), 64, || w.render_frame(cx));
    });
}

#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn states(cx: &mut TestAppContext) {
    use crate::processing::{
        energy_detection::methods::{Band, Method},
        section_detection::dsp::Algorithm,
    };
    use crate::tests::support::install_strength_scene;
    use autolight_analysis::signal_curve::SignalCurve;
    use std::sync::Arc;
    let (view, cx) = isolated(cx);
    for method in [Method::Multiband, Method::Envelope] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let c = v.layers.energy_mut(LayerId::Energy).unwrap();
                c.method = method;
                c.band = Band::Weighted;
                v.select_layer(LayerId::Energy, w, cx);
                v.reconfigure_numeric_controls(LayerId::Energy, cx);
            })
        });
        state(&view, cx, &format!("conditional-{method:?}"));
    }
    for algorithm in [Algorithm::Spectral, Algorithm::Sonara] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.layers.sections_mut(LayerId::Sections).unwrap().algorithm = algorithm;
                v.select_layer(LayerId::Sections, w, cx);
                v.reconfigure_numeric_controls(LayerId::Sections, cx);
            })
        });
        state(&view, cx, &format!("conditional-{algorithm:?}"));
    }
    view.update(cx, |v, _| {
        let source = crate::tests::support::readable_source();

        v.sources.set_original(0, source);
        v.viewport = autolight_audio::viewport::Viewport::new(100.0, 1000.0);
    });
    let mut parent = LayerId::Audio;
    for depth in 1..=32 {
        parent = cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                let id = v
                    .layers
                    .insert(
                        LayerKind::Harmonic,
                        Placement {
                            parent: Some(parent),
                            before: None,
                        },
                    )
                    .unwrap();
                v.install_layer(id, None);
                let input = v.analysis_source(id).unwrap();
                let token = v.begin_job(id).unwrap();
                assert!(
                    v.finish_hpss(
                        id,
                        &input,
                        &token,
                        Default::default(),
                        Ok(input.audio.source.clone()),
                        cx
                    ) == crate::processing::jobs::Outcome::Published
                );
                id
            })
        });
        if ![1, 8, 32].contains(&depth) {
            continue;
        }
        let events = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let strength = v
                    .layers
                    .insert(
                        LayerKind::OnsetStrength,
                        Placement {
                            parent: Some(parent),
                            before: None,
                        },
                    )
                    .unwrap();
                v.install_layer(strength, None);
                install_strength_scene(
                    v,
                    strength,
                    Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0, 0.6, 0.0], 0.25, 1.25).unwrap()),
                );
                v.add_child_layer(LayerKind::Events, strength, w, cx)
                    .unwrap()
            })
        });
        cx.run_until_parked();
        let filter = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.grid_visible = true;
                v.grid.bpm = 120.0;
                v.grid.first_beat = 0.0;
                v.add_child_layer(LayerKind::BeatFilter, events, w, cx)
                    .unwrap()
            })
        });
        cx.run_until_parked();
        for id in [events, filter] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    assert!(!v.input_stale(id));
                    v.select_layer(id, w, cx);
                    let time = v.layers.event_data(id).unwrap().0[0];
                    v.select_event_at(id, f64::from(time) * v.viewport.pixels_per_second, w, cx);
                    assert!(v.event_selection().is_some());
                })
            });
            state(&view, cx, &format!("nested-{depth}-{:?}", id.kind()));
        }
        if depth == 32 {
            // Keep retained results, but invalidate their audio ancestor.
            view.update(cx, |v, _| {
                v.remove_source(parent);
            });
            state(&view, cx, "nested-stale");
            let before = view.read_with(cx, |v, _| {
                assert!(v.input_stale(filter));
                assert!(v.event_selection().is_none());
                v.layers.active_cues().unwrap().items().len()
            });
            cx.update(|w, cx| w.click("accept-event", cx));
            view.read_with(cx, |v, _| {
                assert_eq!(v.layers.active_cues().unwrap().items().len(), before)
            });
        }
    }
}

#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn choices(cx: &mut TestAppContext) {
    let (view, cx) = isolated(cx);
    for (kind, key) in [
        (LayerKind::Energy, "energy-method"),
        (LayerKind::Energy, "energy-aggregation"),
        (LayerKind::Sections, "section-algorithm"),
        (LayerKind::Events, "events-detector"),
        (LayerKind::Harmonic, "hpss-time"),
        (LayerKind::Harmonic, "hpss-frequency"),
        (LayerKind::Regions, "regions-mode"),
    ] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v
                    .layers
                    .records()
                    .iter()
                    .find(|r| r.id.kind() == kind)
                    .map(|r| r.id)
                    .unwrap_or_else(|| {
                        let parent = if kind == LayerKind::Regions {
                            LayerId::Energy
                        } else {
                            LayerId::Audio
                        };
                        let id = v
                            .layers
                            .insert(
                                kind,
                                Placement {
                                    parent: Some(parent),
                                    before: None,
                                },
                            )
                            .unwrap();
                        v.install_layer(id, None);
                        id
                    });
                v.select_layer(id, w, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click(format!("{key}-button"), cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..10 {
                w.render_frame(cx);
            }
            assert!(w.try_find(format!("{key}-0")).is_some());
            for i in 0..8 {
                if let Some(e) = w.try_find(format!("{key}-{i}")) {
                    eprintln!("CHOICE_GEOMETRY {key}-{i} {:?} {:?}", e.bounds(), e.label());
                }
            }
            measure(&format!("choice-open-{key}"), 128, || w.render_frame(cx));
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert!(v.menus.root.is_none()));
    }
}

struct AppearanceOnly {
    view: Entity<Workspace>,
    id: LayerId,
    spectrum: bool,
}
impl Render for AppearanceOnly {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(800.0)).child(self.view.update(cx, |v, cx| {
            v.mount_layer_controls(self.id, window, cx);
            if self.spectrum {
                crate::processing::eq::spectrum_ui::selector(v, self.id, cx).into_any_element()
            } else {
                crate::timeline::spectrogram::ui::controls(v, self.id, cx).into_any_element()
            }
        }))
    }
}
#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn appearance(cx: &mut TestAppContext) {
    use crate::timeline::spectrogram::FrequencyScale;
    for spectrum in [false, true] {
        cx.update(gpui_kit::init);
        let mut model = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let view = cx.new(|cx| {
                Workspace::with_layers(
                    w,
                    cx,
                    Preferences::at(None),
                    crate::layers::Layers::with_analysis(),
                )
            });
            let id = view.update(cx, |v, cx| {
                let source = metadata_source("display.wav");

                v.sources.set_original(0, source);
                let id = if spectrum {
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
                    id
                } else {
                    LayerId::Audio
                };
                v.select_layer(id, w, cx);
                id
            });
            model = Some((view.clone(), id));
            let panel = cx.new(|_| AppearanceOnly { view, id, spectrum });
            gpui_kit::base::Root::new(panel, w, cx)
        });
        let (view, id) = model.unwrap();
        w.run_until_parked();
        if spectrum {
            w.update(|w, cx| w.click("eq-spectrum-settings", cx));
        }
        for advanced in [false, true] {
            w.update(|w, cx| {
                view.update(cx, |v, cx| {
                    let mut a = *v.layers.appearance(id).unwrap();
                    a.spectrogram.display.scale = if advanced {
                        FrequencyScale::Linear
                    } else {
                        FrequencyScale::Logarithmic
                    };
                    a.spectrum = Default::default();
                    if advanced {
                        crate::processing::eq::spectrum::Preset::Detailed.apply(&mut a.spectrum);
                    }
                    v.set_audio_appearance(id, a, w, cx);
                    v.spectrogram_editor_mut(id).unwrap().advanced = advanced;
                })
            });
            w.run_until_parked();
            w.update(|w, cx| {
                for _ in 0..10 {
                    w.render_frame(cx);
                }
                for key in [
                    "spectrogram-min",
                    "spectrogram-max",
                    "spectrogram-gain",
                    "spectrogram-range",
                    "spectrogram-fft-button",
                    "spectrogram-window-button",
                    "eq-spectrum-attack",
                    "eq-spectrum-release",
                    "eq-spectrum-smoothing",
                    "eq-spectrum-presets",
                    "eq-spectrum-resolutions",
                    "eq-spectrum-ranges",
                    "eq-spectrum-tilts",
                    "eq-spectrum-window-Hann",
                    "eq-spectrum-window-BlackmanHarris",
                    "eq-spectrum-resolution-label",
                    "eq-spectrum-window-label",
                    "eq-spectrum-range-label",
                    "eq-spectrum-tilt-label",
                ] {
                    if let Some(e) = w.try_find(key) {
                        eprintln!(
                            "DISPLAY_GEOMETRY {spectrum}-{advanced} {key} {:?} {:?} {:?}",
                            e.bounds(),
                            e.disabled(),
                            e.label()
                        );
                    }
                }
                measure(&format!("display-{spectrum}-{advanced}-frame"), 128, || {
                    w.render_frame(cx)
                });
            });
        }
        if !spectrum {
            view.update(w, |v, _| {
                v.menus.set(crate::app::workspace::Menu::Audio(id), true);
            });
            for key in [
                "spectrogram-fft",
                "spectrogram-scale",
                "spectrogram-palette",
                "spectrogram-window",
                "spectrogram-overlap",
                "spectrogram-channel",
            ] {
                w.update(|w, cx| w.click(format!("{key}-button"), cx));
                w.run_until_parked();
                w.update(|w, cx| {
                    for _ in 0..10 {
                        w.render_frame(cx);
                    }
                    assert!(w.try_find(format!("{key}-0")).is_some());
                    for i in 0..16 {
                        if let Some(e) = w.try_find(format!("{key}-{i}")) {
                            eprintln!(
                                "DISPLAY_GEOMETRY {key}-{i} {:?} {:?}",
                                e.bounds(),
                                e.label()
                            );
                        }
                    }
                    measure(&format!("display-open-{key}"), 128, || w.render_frame(cx));
                });
                w.simulate_keystrokes("escape");
                w.run_until_parked();
                view.read_with(w, |v, _| {
                    assert!(v.menus.selector.is_none());
                    assert_eq!(v.menus.root, Some(crate::app::workspace::Menu::Audio(id)));
                });
            }
        }
        w.update(|w, cx| {
            view.update(cx, |_, cx| {
                if spectrum {
                    measure("display-spectrum-construct", 32, || {
                        crate::processing::eq::spectrum_ui::Editor::new(id, w, cx)
                    });
                } else {
                    measure("display-spectrogram-construct", 32, || {
                        crate::timeline::audio_appearance::SpectrogramEditor::new(
                            id,
                            Default::default(),
                            48000,
                            w,
                            cx,
                        )
                    });
                }
            })
        });
    }
}
