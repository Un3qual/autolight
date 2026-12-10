use super::*;

#[gpui_kit::test]
fn eq_ui_band_controls_and_independence(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx));
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("eq-gain-value").is_some());
        assert!(w.try_find("eq-gain").is_none());
        assert!(w.try_find("eq-q-value").is_some());
        assert!(w.try_find("eq-q").is_none());
        assert!(w.try_find("eq-slope-select").is_none());
        w.click("eq-band-type", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-kind-HighShelf", cx));
    cx.run_until_parked();
    let copy = cx.update(|w, cx| view.update(cx, |v, cx| v.duplicate_layer(id, w, cx).unwrap()));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_eq_band(copy, crate::processing::eq::settings::BandId(3), w, cx);
            v.choose_eq_settings(copy, Some(BandKind::Bell), None, true, w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].kind, BandKind::HighShelf);
        assert!(v.layers.eq(id).unwrap().bands[2].enabled);
        assert_eq!(v.layers.eq(copy).unwrap().bands[2].kind, BandKind::Bell);
        assert!(!v.layers.eq(copy).unwrap().bands[2].enabled);
    });
}

#[gpui_kit::test]
fn eq_ui_new_band_types_have_relevant_controls_and_undo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    for name in ["Notch", "BandPass", "TiltShelf"] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click("eq-band-type", cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| w.click(format!("eq-kind-{name}"), cx));
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert!(w.try_find("eq-q-value").is_some(), "{name} needs Q");
            assert_eq!(w.try_find("eq-gain-value").is_some(), name == "TiltShelf");
            assert!(w.try_find("eq-slope-select").is_none());
            view.update(cx, |v, cx| {
                let band = v.layers.eq(id).unwrap().bands[2];
                assert_eq!(
                    serde_json::to_value(band.kind).unwrap(),
                    serde_json::json!(name)
                );
                assert!(v.filter_output_is_current(id));
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            });
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_exact_entry_and_independent_frequencies(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let domain = view.read_with(cx, |v, cx| {
        v.filter_editor(id)
            .unwrap()
            .frequency
            .state
            .read(cx)
            .max_value()
    });
    cx.update(|w, cx| w.double_click("eq-frequency-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("1000");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[0].frequency_hz(), 1000.0);
        assert_eq!(v.layers.eq(id).unwrap().bands[1].frequency_hz(), 250.0);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-handle-2", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.double_click("eq-frequency-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("200");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.eq(id).unwrap().bands[1].frequency_hz(), 200.0);
        assert_eq!(
            v.filter_editor(id)
                .unwrap()
                .frequency
                .state
                .read(cx)
                .max_value(),
            domain
        );
    });
    cx.update(|w, cx| w.double_click("eq-frequency-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("24000");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[1].frequency_hz(), 200.0)
    });
    cx.simulate_keystrokes("escape");
}

#[gpui_kit::test]
fn eq_ui_cut_slope_dropdown_selects_steps_and_undo(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    for (index, slope) in crate::processing::eq::Rolloff::ALL
        .into_iter()
        .chain([crate::processing::eq::Rolloff::Brickwall])
        .enumerate()
    {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click("eq-slope-select", cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            if index >= 13 {
                w.scroll(
                    "eq-slope-menu",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                        gpui_kit::px(0.0),
                        gpui_kit::px(-512.0),
                    )),
                    cx,
                );
            }
            w.within("eq-slope-menu").click(index, cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            let label = if slope == crate::processing::eq::Rolloff::Brickwall {
                "Brickwall".to_owned()
            } else {
                format!("{:.0} dB/oct", slope.db_per_octave())
            };
            assert_eq!(w.find("eq-slope-select").label(), Some(label.as_str()));
            assert!(w.try_find("eq-slope-menu").is_none());
            assert!(w.try_find("eq-band-popup").is_some());
            assert!(w.try_find("eq-slope-value").is_none());
            view.update(cx, |v, cx| {
                assert_eq!(v.layers.eq(id).unwrap().bands[0].rolloff, slope);
                assert!(v.filter_output_is_current(id));
                // Choosing the current slope must not create an undo entry.
                if slope != before.bands[0].rolloff {
                    v.undo_cue(&UndoCue, w, cx);
                    assert_eq!((*v.layers.eq(id).unwrap()), before);
                    v.redo_cue(&RedoCue, w, cx);
                    assert_eq!(v.layers.eq(id).unwrap().bands[0].rolloff, slope);
                    v.undo_cue(&UndoCue, w, cx);
                }
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            })
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_cut_slope_menu_escape_and_outside_dismissal(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    cx.update(|w, cx| w.click("eq-slope-select", cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("eq-slope-menu").is_none());
        assert!(w.try_find("eq-band-popup").is_some());
        w.click("eq-slope-select", cx);
    });
    cx.run_until_parked();
    // Arrow keys choose a menu option without editing a numeric field.
    cx.update(|w, cx| w.within("eq-slope-menu").hover(0_usize, cx));
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.eq(id).unwrap().bands[0].rolloff,
            crate::processing::eq::Rolloff::Db12
        );
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx));
        w.render_frame(cx);
        w.click("eq-slope-select", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("grid-toggle", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.grid_visible);
        assert!(!v.filter_editor(id).unwrap().popup.is_open());
        assert!(v.filter_editor(id).unwrap().popup.slope_menu().is_none());
        assert_eq!((*v.layers.eq(id).unwrap()), before);
    });
}

#[gpui_kit::test]
fn eq_ui_graph_import_during_capture_updates_lower_rate_domain(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let audio = autolight_audio::test_support::AudioFixture::new(8000, 1, 17, |_, _| 0.0);
    cx.update(|w, cx| {
        w.render_frame(cx);
        let position = w.find("eq-handle-1").bounds().center();
        view.update(cx, |v, cx| {
            v.begin_eq_drag(
                id,
                crate::processing::eq::settings::BandId(1),
                position,
                w,
                cx,
            );
            assert!(v.history_parameter_dragging(cx));
        });
    });
    view.update(cx, |v, cx| v.import_path(audio.file.path().to_owned(), cx));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(!v.history_parameter_dragging(cx));
        let e = &v.filter_editor(id).unwrap();
        let low = e.frequency.state.read(cx);
        assert!(low.min_value() < low.max_value() && low.max_value() < 4000.0);
        assert!(e.frequency.value(cx) <= low.max_value());
        assert!(v.filter_output_is_current(id));
    });
}

#[gpui_kit::test]
fn eq_ui_remove_band_undo_and_limit(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-remove-band", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands.len(), 2)
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 3);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 2);
            for _ in 0..20 {
                v.add_eq_band(id, BandKind::Bell, w, cx);
            }
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 16);
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn eq_ui_graph_compacts_to_keep_timeline_usable_at_minimum_size(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..14 {
                v.add_eq_band(id, BandKind::Bell, w, cx);
            }
        })
    });
    cx.run_until_parked();
    cx.simulate_resize(size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        w.render_frame(cx);
        let inspector = w.find("layer-inspector").bounds();
        let graph = w.find("eq-plot").bounds();
        assert!(graph.size.height >= px(24.0));
        view.read_with(cx, |v, _| {
            assert!(v.timeline_bounds.bottom() > inspector.top());
            assert!(
                v.layer_viewport_height() >= 60.0,
                "timeline height {:?}",
                v.timeline_bounds.size.height
            );
        });
        for button in [
            "eq-handle-16",
            "eq-band-type",
            "eq-frequency-value",
            "eq-gain-value",
            "eq-q-value",
        ] {
            let b = w.find(button).bounds();
            assert!(b.left() >= px(0.0) && b.right() <= px(820.0));
            assert!(b.top() >= px(0.0) && b.bottom() <= px(460.0));
        }
    });
}

#[gpui_kit::test]
fn eq_ui_nested_pending_parent_uses_visible_lower_rate_domain(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let audio = autolight_audio::test_support::AudioFixture::new(8000, 1, 8001, |_, _| 0.0);
    let parent = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, audio.source.clone());
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::FrequencyFilter, parent, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut settings = (*v.layers.eq(parent).unwrap()).clone();
            settings.bands[0].frequency_millihz = 90000;
            v.request_frequency_filter(parent, settings, false, cx)
                .unwrap();
            assert!(v.analysis_source(child).is_err());
            v.select_layer(child, w, cx);
            v.filter_editor_mut(child).unwrap().popup.hide();
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.double_click("eq-plot", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let actual = v
            .layers
            .eq(child)
            .unwrap()
            .bands
            .last()
            .unwrap()
            .frequency_hz();
        let domain = crate::processing::eq::graph::GraphDomain::new(8000).unwrap();
        assert!(
            (actual - domain.frequency_at(0.5) as f32).abs() < 0.02,
            "{actual}"
        );
    });
}

#[gpui_kit::test]
fn eq_ui_cut_q_entry_updates_audio_and_is_undoable(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for index in 0..2 {
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let band = before.bands[index];
        cx.update(|w, cx| {
            view.update(cx, |v, cx| v.select_eq_band(id, band.id, w, cx));
            w.render_frame(cx);
            assert!(w.try_find("eq-q-value").is_some());
            w.double_click("eq-q-value", cx);
        });
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input("2");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let changed = v.layers.eq(id).unwrap();
                assert_eq!(changed.bands[index].q_milli, 2000);
                assert_eq!(changed.bands[index].rolloff, band.rolloff);
                assert!(v.filter_output_is_current(id));
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            });
        });
        cx.run_until_parked();
    }
}
