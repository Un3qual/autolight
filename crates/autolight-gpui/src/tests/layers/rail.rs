use crate::{
    layers::{LayerId, LayerKind, LayerLayout},
    tests::support::setup,
};
use gpui_kit::{Focusable, TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
fn playback_redraw_reuses_controls_and_keeps_boundary_tab_targets(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let last = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..64 {
                v.add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                    .unwrap();
            }
            v.select_layer(LayerId::Energy, w, cx);
            v.layer_offset = 0.0;
            v.reveal_layer = None;
            v.layers
                .rows(f32::from(v.timeline_bounds.size.height))
                .last()
                .unwrap()
                .layer
                .id
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
    });
    let before = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.preview_seconds += 0.016;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        let row = w.find("layer-audio").bounds();
        let timeline = view.read(cx).timeline_bounds;
        assert_eq!(
            row.right() + gpui_kit::px(1.0),
            timeline.left(),
            "Cached controls must span the rail up to its divider"
        );
        assert!(
            w.try_find(format!("select-layer-{}", last.key())).is_some(),
            "the offscreen boundary must remain available for keyboard entry"
        );
    });
    let built = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds) - before;
    assert!(
        built <= 1,
        "unchanged rows rebuilt during playback: {built}"
    );
}

#[gpui_kit::test]
fn cached_controls_update_names_themes_and_listening_on_notify(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            v.layers.rename(LayerId::Audio, "Parent").unwrap();
            v.layers.rename(LayerId::Energy, "Child").unwrap();
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.theme = "rgb";
            v.layers.set_appearance(LayerId::Audio, a);
            v.audition_layer = Some(LayerId::Audio);
            v.import.loading = true;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert_eq!(
            w.find("select-layer-energy").label(),
            Some("Select Parent → Child layer")
        );
        assert_eq!(
            w.find("waveform-theme-audio").label(),
            Some("Waveform theme: RGB")
        );
        assert_eq!(w.find("listen-layer-audio").checked(), Some(true));
        view.update(cx, |v, cx| {
            v.import.loading = false;
            v.audition_layer = None;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert_eq!(w.find("listen-layer-audio").checked(), Some(false));
        assert_eq!(
            w.find("select-layer-energy").label(),
            Some("Select Parent → Child layer")
        );
    });
}

#[gpui_kit::test]
fn descendant_accessibility_path_changes_when_only_an_ancestor_is_renamed(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let last = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let first = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            let second = v
                .add_child_layer(LayerKind::Harmonic, first, w, cx)
                .unwrap();
            let last = v.add_child_layer(LayerKind::Energy, second, w, cx).unwrap();
            v.layers.rename(first, "弦").unwrap();
            v.layers.rename(second, "Harmonic").unwrap();
            v.layers.rename(last, "起伏").unwrap();
            last
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
    });
    view.update(cx, |v, cx| {
        v.layers.rename(LayerId::Audio, "原曲").unwrap();
        cx.notify();
    });
    for _ in 0..3 {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert_eq!(
                w.find(format!("select-layer-{}", last.key())).label(),
                Some("Select 原曲 → 弦 → Harmonic → 起伏 layer")
            );
        });
        view.update(cx, |_, cx| cx.notify());
    }
}

#[gpui_kit::test]
fn inline_name_edit_keeps_focus_through_notify_only_playback_frames(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.double_click("select-layer-energy", cx));
    cx.simulate_input("Still editing");
    for _ in 0..3 {
        view.update(cx, |v, cx| {
            v.preview_seconds += 0.016;
            cx.notify();
        });
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(
                view.read(cx)
                    .layer_name
                    .input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(w)
            );
        });
    }
    cx.simulate_keystrokes("enter");
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(
            w.find("select-layer-energy")
                .label()
                .unwrap()
                .contains("Still editing")
        );
    });
}

#[gpui_kit::test]
fn open_audio_menu_refreshes_transient_editor_state_without_document_edits(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = crate::timeline::audio_appearance::AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            v.mount_spectrogram_controls(LayerId::Audio, w, cx);
            v.menus
                .set(crate::app::workspace::Menu::Audio(LayerId::Audio), true);
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.try_find("spectrogram-channel-button").is_none());
        view.update(cx, |v, cx| {
            v.spectrogram_editor_mut(LayerId::Audio).unwrap().advanced = true;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert!(
            w.try_find("spectrogram-channel-button").is_some(),
            "cached menu ignored transient editor state"
        );
    });
}

#[gpui_kit::test]
fn live_activity_repaints_without_rebuilding_rail_controls(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        crate::tests::support::install_energy_steps(v);
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
        let d = v.playback.desired();
        v.audio = autolight_playback::Snapshot {
            revision: d.revision,
            source_revision: d.source_revision,
            seek_revision: d.seek_revision,
            seconds: 1.0,
            playing: true,
            error: None,
        };
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.render_frame(cx));
    let before = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds);
    for seconds in [6.0, 1.0, 6.0] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.audio.seconds = seconds;
                cx.notify();
            });
            w.draw(cx).clear(cx);
            let (color, brightness) = view.read_with(cx, |v, cx| {
                (
                    v.layers.record(LayerId::Energy).unwrap().header.color,
                    v.layer_brightness(LayerId::Energy, cx),
                )
            });
            assert_eq!(brightness, if seconds == 1.0 { 0.4 } else { 0.8 });
            let row = w.find("layer-energy").bounds().scale(w.scale_factor());
            let expected = gpui_kit::rgb(color).opacity(brightness * 0.42).into();
            assert!(
                w.painted_quads().iter().any(|q| q.background == expected
                    && q.bounds.left() < row.right()
                    && q.bounds.right() <= row.right()
                    && q.bounds.top() >= row.top()
                    && q.bounds.bottom() <= row.bottom()),
                "live rail flash did not update"
            );
        });
    }
    let built = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds) - before;
    assert_eq!(built, 0, "activity rebuilt static controls");
    // The measured timeline size still belongs to the preceding frame during resize.
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.timeline_bounds.size.height = gpui_kit::px(60.0);
            cx.notify();
        });
        w.draw(cx).clear(cx);
        let row = w.find("layer-energy").bounds().scale(w.scale_factor());
        let color = view
            .read(cx)
            .layers
            .record(LayerId::Energy)
            .unwrap()
            .header
            .color;
        let expected = gpui_kit::rgb(color).opacity(0.8 * 0.42).into();
        assert!(
            w.painted_quads().iter().any(|q| q.background == expected
                && q.bounds.left() < row.right()
                && q.bounds.right() <= row.right()
                && q.bounds.top() >= row.top()
                && q.bounds.bottom() <= row.bottom()),
            "stale measured bounds suppressed newly visible rail chrome"
        );
    });
}

#[test]
fn group_spans_follow_tree_order_instead_of_animated_positions() {
    use crate::layers::{Layer, Row};
    let rows: Vec<_> = [0, 1, 2, 2, 1, 0, 1, 0]
        .into_iter()
        .enumerate()
        .map(|(i, depth)| Row {
            layer: Layer {
                id: LayerId::new(LayerKind::Harmonic, i as u64),
                parent: None,
                input_revision: 0,
                visible: true,
                collapsed: i == 3,
                height: None,
                color: 0,
            },
            depth,
            top: 500.0 - i as f32 * 12.0,
            height: 64.0,
        })
        .collect();
    assert_eq!(super::group_ends(&rows), [5, 4, 3, 4, 5, 7, 7, 8]);
    assert!(super::group_ends(&[]).is_empty());
}

#[gpui_kit::test]
fn scrolling_bounds_control_work_and_reveals_offscreen_layers(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let last = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut last = LayerId::Energy;
            for _ in 0..64 {
                last = v
                    .add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                    .unwrap();
                v.layers.resize(last, 64.0);
            }
            v.select_layer(LayerId::Energy, w, cx);
            v.layer_offset = 0.0;
            v.reveal_layer = None;
            last
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.render_frame(cx));
    let before = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds);
    cx.update(|w, cx| {
        use gpui_kit::InputEvent;
        w.dispatch_event(
            gpui_kit::ScrollWheelEvent {
                position: view.read(cx).timeline_bounds.center(),
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                    gpui_kit::px(0.0),
                    gpui_kit::px(-600.0),
                )),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.draw(cx).clear(cx);
    });
    view.read_with(cx, |v, _| {
        let built = v.perf.borrow().rail_row_builds - before;
        assert!(
            built < 64,
            "scroll rebuilt {built} controls for a small viewport"
        );
        assert!(v.layers.record(last).is_some());
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(last, w, cx));
        w.render_frame(cx);
        w.render_frame(cx);
        let target = w.find(format!("select-layer-{}", last.key())).bounds();
        let timeline = view.read(cx).timeline_bounds;
        assert!(
            target.bottom() > timeline.top() + gpui_kit::px(38.0)
                && target.top() < timeline.bottom(),
            "reveal must mount the scrolled-to row"
        );
        w.click(format!("select-layer-{}", last.key()), cx);
        assert_eq!(view.read(cx).layers.selected, last);
        let middle = view
            .read(cx)
            .layers
            .records()
            .iter()
            .filter(|r| r.id.kind() == LayerKind::Energy)
            .nth(20)
            .unwrap()
            .id;
        assert!(
            w.try_find(format!("select-layer-{}", middle.key()))
                .is_none()
        );
        for _ in 0..64 {
            w.focus_next(cx);
            w.draw(cx).clear(cx);
            if w.find("collapse-audio").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("collapse-audio").focused(), Some(true));
        assert!(
            w.try_find(format!("select-layer-{}", middle.key()))
                .is_some(),
            "keyboard use must restore the full tab chain"
        );
        let focus = w.focused(cx).unwrap();
        view.update(cx, |v, cx| {
            v.layer_offset = 0.0;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert!(
            focus.is_focused(w),
            "scrolling must preserve offscreen button focus"
        );
        assert!(
            w.try_find(format!("select-layer-{}", middle.key()))
                .is_some()
        );
        view.update(cx, |v, cx| {
            v.focus.focus(w, cx);
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert!(
            w.try_find(format!("select-layer-{}", middle.key()))
                .is_none(),
            "pointer/playback mode should return to bounded control work"
        );
        let boundary = view
            .read(cx)
            .layers
            .rows(f32::from(view.read(cx).timeline_bounds.size.height))
            .last()
            .unwrap()
            .layer
            .id;
        for _ in 0..64 {
            w.focus_prev(cx);
            w.draw(cx).clear(cx);
            if w.find(format!("visible-{}", boundary.key())).focused() == Some(true) {
                break;
            }
        }
        assert_eq!(
            w.find(format!("visible-{}", boundary.key())).focused(),
            Some(true),
            "reverse entry should start at the last rail control"
        );
        assert!(
            w.try_find(format!("select-layer-{}", middle.key()))
                .is_some(),
            "reverse entry must restore the full tab chain"
        );
    });
}

#[gpui_kit::test]
fn focused_scroll_reuses_offscreen_controls_and_preserves_focus(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let distant = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut distant = LayerId::Energy;
            for _ in 0..64 {
                distant = v
                    .add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                    .unwrap();
                v.layers.resize(distant, 64.0);
            }
            v.layer_offset = 0.0;
            v.reveal_layer = None;
            distant
        })
    });
    cx.run_until_parked();
    let (focus, before_queued) = cx.update(|w, cx| {
        w.render_frame(cx);
        for _ in 0..64 {
            w.focus_next(cx);
            w.draw(cx).clear(cx);
            if w.find("collapse-audio").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("collapse-audio").focused(), Some(true));
        let focus = w.focused(cx).unwrap();
        // Warm the focused tree before measuring scroll work.
        w.render_frame(cx);
        use gpui_kit::InputEvent;
        for delta in [-128.0, -128.0, -128.0, 128.0, -512.0] {
            let before = view.read(cx).perf.borrow().rail_row_builds;
            w.dispatch_event(
                gpui_kit::ScrollWheelEvent {
                    position: view.read(cx).timeline_bounds.center(),
                    delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                        gpui_kit::px(0.0),
                        gpui_kit::px(delta),
                    )),
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            w.draw(cx).clear(cx);
            // Unlike render_frame(), notify/draw does not force a full refresh.
            for _ in 0..2 {
                view.update(cx, |v, cx| {
                    v.preview_seconds += 0.016;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            }
            let built = view.read(cx).perf.borrow().rail_row_builds - before;
            assert!(
                built < 32,
                "focused scroll/idle rebuilt {built} rows outside the viewport"
            );
            assert!(
                focus.is_focused(w),
                "scroll must retain offscreen keyboard focus"
            );
            assert!(
                w.try_find(format!("select-layer-{}", distant.key()))
                    .is_some(),
                "full tab chain must stay mounted"
            );
            let timeline = view.read(cx).timeline_bounds;
            for row in view.read(cx).layers.rows(f32::from(timeline.size.height)) {
                let lane = w
                    .find(if row.layer.id == LayerId::Annotations {
                        "cue-lane".to_owned()
                    } else {
                        format!("lane-{}", row.layer.id.key())
                    })
                    .bounds();
                if lane.bottom() > timeline.top() + gpui_kit::px(38.0)
                    && lane.top() < timeline.bottom()
                {
                    let header = w.find(format!("layer-{}", row.layer.id.key())).bounds();
                    assert_eq!(
                        header.top(),
                        lane.top(),
                        "visible focused row {:?}",
                        row.layer.id
                    );
                    assert_eq!(header.size.height, lane.size.height);
                }
            }
        }
        (focus, view.read(cx).perf.borrow().rail_row_builds)
    });
    // A direct draw inside update does not drain queued application effects.
    // Check the same refresh path that the native event loop runs after input.
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let built = view.read(cx).perf.borrow().rail_row_builds - before_queued;
        assert!(
            built < 32,
            "queued app effects rebuilt {built} offscreen rows"
        );
        assert!(
            focus.is_focused(w),
            "queued effects must preserve rail focus"
        );
        // A deferred reveal must restore the target's real geometry and handlers.
        view.update(cx, |v, cx| v.select_layer(distant, w, cx));
        w.render_frame(cx);
        w.render_frame(cx);
        let target = w.find(format!("select-layer-{}", distant.key())).bounds();
        let timeline = view.read(cx).timeline_bounds;
        assert!(
            target.top() < timeline.bottom()
                && target.bottom() > timeline.top() + gpui_kit::px(38.0)
        );
        w.click(format!("select-layer-{}", distant.key()), cx);
        assert_eq!(view.read(cx).layers.selected, distant);
    });
}

#[gpui_kit::test]
#[ignore = "alternating frozen release scrolling comparison"]
fn scrolling_comparison(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    use std::hash::{Hash, Hasher};
    let (view, cx, _) = setup(cx);
    for count in [8, 160] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                while v.layers.records().len() < count + 9 {
                    let id = v
                        .add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                        .unwrap();
                    v.layers.resize(id, 64.0);
                }
                v.select_layer(LayerId::Energy, w, cx);
                v.reveal_layer = None;
                v.layer_offset = 0.0;
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| w.render_frame(cx));
        cx.update(|w, cx| {
            for offset in [0.0, 65.0, 600.0, 2048.0] {
                view.update(cx, |v, cx| {
                    v.layer_offset = offset;
                    cx.notify();
                });
                w.render_frame(cx);
                let visible = gpui_kit::Bounds::new(Default::default(), w.viewport_size())
                    .scale(w.scale_factor());
                let quads: Vec<_> = w
                    .painted_quads()
                    .iter()
                    .filter(|q| {
                        let clipped = q
                            .bounds
                            .intersect(&visible)
                            .intersect(&q.content_mask.bounds);
                        clipped.size.width > gpui_kit::ScaledPixels(0.0)
                            && clipped.size.height > gpui_kit::ScaledPixels(0.0)
                    })
                    .map(|q| {
                        format!(
                            "{:?}",
                            (
                                q.bounds,
                                q.background,
                                q.border_color,
                                q.border_widths,
                                q.content_mask.bounds
                            )
                        )
                    })
                    .collect();
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                quads.hash(&mut hash);
                eprintln!(
                    "SCROLL_GEOMETRY count={count} offset={offset} quads={} digest={}",
                    quads.len(),
                    hash.finish()
                );
            }
            for keyboard in [false, true] {
                if keyboard && count == 8 {
                    continue;
                }
                if keyboard {
                    for _ in 0..64 {
                        w.focus_next(cx);
                        w.draw(cx).clear(cx);
                        if w.find("collapse-audio").focused() == Some(true) {
                            break;
                        }
                    }
                    assert_eq!(w.find("collapse-audio").focused(), Some(true));
                }
                let mut tick = 0;
                measure(
                    &format!("{}scroll-{count}", if keyboard { "keyboard-" } else { "" }),
                    8,
                    || {
                        view.update(cx, |v, cx| {
                            let target = (tick % 60) as f32 * 64.0;
                            let event = gpui_kit::ScrollWheelEvent {
                                position: v.timeline_bounds.center(),
                                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                                    gpui_kit::px(0.0),
                                    gpui_kit::px(v.layer_offset - target),
                                )),
                                ..Default::default()
                            };
                            v.scroll(&event, w, cx);
                            tick += 1;
                        });
                        w.draw(cx).clear(cx);
                    },
                );
            }
        });
    }
}
