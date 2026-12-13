use crate::app::workspace::Menu;
use crate::layers::LayerLayout;
use crate::{
    layers::{LayerId, LayerKind, Layers},
    tests::support::setup,
};
use gpui_kit::{
    InputEvent, Modifiers, MouseButton, ScrollDelta, ScrollWheelEvent, TestAppContext, point, px,
    size, test::TestWindowExt,
};

#[gpui_kit::test]
fn presentation_scrollbar_drag_scrolls_both_layer_columns(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    view.update(cx, |v, cx| {
        v.layers.selected = LayerId::Audio;
        v.layer_offset = 0.0;
        v.reveal_layer = None;
        cx.notify();
    });
    let (from, to) = cx.update(|w, cx| {
        w.render_frame(cx);
        let scrollbar = w.find("layer-scrollbar").bounds();
        let bottom = w.find("inspector-pane").bounds().top();
        (
            point(scrollbar.right() - px(2.0), scrollbar.top() + px(4.0)),
            point(scrollbar.right() - px(2.0), bottom - px(4.0)),
        )
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.update(|w, cx| w.render_frame(cx));
    view.read_with(cx, |v, _| {
        assert!(
            v.layer_offset > 0.0,
            "dragging the scrollbar must scroll rows"
        );
        assert!(!v.scrubbing, "scrollbar dragging must not seek audio");
    });
    cx.update(|w, _| {
        let rail = w.find("layer-audio").bounds();
        let lane = w.find("lane-audio").bounds();
        assert_eq!(rail.top(), lane.top());
        assert_eq!(rail.size.height, lane.size.height);
    });
}

#[gpui_kit::test]
fn presentation_scrollbar_ignores_non_primary_clicks(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    view.update(cx, |v, cx| {
        v.layers.selected = LayerId::Audio;
        v.layer_offset = 0.0;
        v.reveal_layer = None;
        cx.notify();
    });
    let bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("layer-scrollbar").bounds()
    });
    let thumb = point(bounds.right() - px(2.0), bounds.top() + px(4.0));
    let track = point(bounds.right() - px(2.0), bounds.bottom() - px(4.0));
    for button in [MouseButton::Right, MouseButton::Middle] {
        for from in [track, thumb] {
            cx.simulate_mouse_down(from, button, Modifiers::default());
            cx.simulate_mouse_up(track, button, Modifiers::default());
            cx.update(|w, cx| w.render_frame(cx));
            assert_eq!(view.read_with(cx, |v, _| v.layer_offset), 0.0);
        }
    }
}

#[gpui_kit::test]
fn presentation_timeline_scroll_routes_axes_without_suspending_vertical_follow(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    view.update(cx, |v, cx| {
        v.layers.selected = LayerId::Audio;
        v.layer_offset = 0.0;
        v.reveal_layer = None;
        v.viewport.zoom(8.0, 0.0, v.width());
        v.follow_playback = true;
        cx.notify();
    });
    cx.update(|w, cx| w.render_frame(cx));
    let initial_offset = view.read_with(cx, |v, _| v.layer_offset);
    let before = view.read_with(cx, |v, _| v.viewport);
    let scrollbar_bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        let scrollbar = w.find("layer-scrollbar").bounds();
        let timeline = view.read(cx).timeline_bounds;
        assert!(scrollbar.left() >= timeline.right() - px(16.0));
        assert!(scrollbar.right() <= timeline.right());
        assert!(scrollbar.top() >= timeline.top() + px(38.0));
        assert!(scrollbar.bottom() <= w.find("inspector-pane").bounds().top());
        scrollbar
    });
    let position = view.read_with(cx, |v, _| v.timeline_bounds.center());
    let wheel = |cx: &mut gpui_kit::VisualTestContext, x, y, modifiers| {
        cx.update(|w, cx| {
            w.dispatch_event(
                ScrollWheelEvent {
                    position,
                    delta: ScrollDelta::Pixels(point(px(x), px(y))),
                    modifiers,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            w.render_frame(cx);
        });
    };
    wheel(cx, 0.0, -40.0, Modifiers::default());
    cx.update(|w, _| assert_eq!(w.find("layer-scrollbar").bounds(), scrollbar_bounds));
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layer_offset,
            (initial_offset + 40.0).min(v.layer_scroll_max())
        );
        assert_eq!(v.viewport.start_seconds, before.start_seconds);
        assert!(v.follow_playback);
    });
    let offset = view.read_with(cx, |v, _| v.layer_offset);
    wheel(cx, -30.0, 0.0, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layer_offset, offset);
        assert!(v.viewport.start_seconds > before.start_seconds);
        assert!(!v.follow_playback);
    });
    let start = view.read_with(cx, |v, _| v.viewport.start_seconds);
    wheel(
        cx,
        0.0,
        -30.0,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.layer_offset, offset);
        assert!(v.viewport.start_seconds > start);
    });
    let scale = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    wheel(
        cx,
        0.0,
        -30.0,
        Modifiers {
            platform: true,
            ..Default::default()
        },
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.layer_offset, offset);
        assert!(v.viewport.pixels_per_second > scale);
    });
    view.update(cx, |v, _| v.scrubbing = true);
    wheel(cx, 0.0, -30.0, Modifiers::default());
    assert_eq!(view.read_with(cx, |v, _| v.layer_offset), offset);
}

#[gpui_kit::test]
fn presentation_follow_fits_toolbar_and_icon_toggles_keep_actions(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.grid_visible = true;
            cx.notify();
        });
        w.render_frame(cx);
        let grid = w.find("beat-grid").bounds();
        let follow = w.find("follow").bounds();
        assert_eq!(follow.center().y, grid.center().y);
        let mut right = grid.right();
        for id in [
            "grid-toggle",
            "cue-snap",
            "grid-edit-toggle",
            "follow",
            "zoom-out",
            "zoom-in",
            "fit",
        ] {
            let b = w.find(id).bounds();
            assert!(b.left() >= right && b.right() <= px(800.0), "{id}: {b:?}");
            right = b.right();
        }
        assert!(w.try_find("waveform-theme").is_none());
        w.click("grid-toggle", cx);
        assert!(!view.read(cx).grid_visible);
        w.click("grid-toggle", cx);
        w.click("follow", cx);
    });
    assert!(!view.read_with(cx, |v, _| v.follow_playback));
    cx.update(|w, cx| {
        w.click("cue-snap", cx);
        w.click("grid-edit-toggle", cx);
    });
    view.read_with(cx, |v, _| assert!(v.snap_enabled && v.grid_edit_mode));
}

#[gpui_kit::test]
fn presentation_processing_tracks_each_instance_in_rail_and_lane(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (energy, hpss) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let energy = v.add_layer(LayerKind::Energy, w, cx).unwrap();
            v.begin_job(energy).unwrap();
            let hpss = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            v.begin_job(hpss).unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.begin_job(LayerId::Energy).unwrap();
            v.begin_job(LayerId::Events).unwrap();
            v.begin_job(LayerId::Beats).unwrap();
            v.begin_job(LayerId::Sections).unwrap();
            cx.notify();
            (energy, hpss)
        })
    });
    cx.update(|w, cx| w.render_frame(cx));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        for id in [
            LayerId::Energy,
            energy,
            hpss,
            LayerId::Events,
            LayerId::Beats,
            LayerId::Sections,
        ] {
            let band = w.find(format!("processing-row-{}", id.key())).bounds();
            let rail = w.find(format!("layer-{}", id.key())).bounds();
            assert_eq!(band.left(), rail.left());
            assert_eq!(band.top(), rail.top());
            assert_eq!(band.size.height, rail.size.height);
            assert_eq!(band.right(), view.read(cx).timeline_bounds.right());
        }
        assert!(w.try_find("processing-row-downbeats").is_none());
        let token = view.read_with(cx, |v, _| {
            v.jobs
                .get(&LayerId::Energy)
                .unwrap()
                .token()
                .cloned()
                .unwrap()
        });
        w.click("layer-analyze", cx);
        assert!(view.read_with(cx, |v, _| {
            std::sync::Arc::ptr_eq(
                &token,
                v.jobs.get(&LayerId::Energy).unwrap().token().unwrap(),
            )
        }));
        w.click("layer-cancel", cx);
        assert!(token.load(std::sync::atomic::Ordering::Relaxed));
        view.update(cx, |v, cx| {
            v.publish_result(LayerId::Energy, &token, Err("cancelled".into()), |v, id| {
                v.energy_result_mut(&id)
            });
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.try_find("processing-row-energy").is_none());
        assert!(
            w.try_find(format!("processing-row-{}", energy.key()))
                .is_some()
        );
    });
}

#[gpui_kit::test]
fn presentation_listen_controls_switch_sources_on_audio_rows(cx: &mut TestAppContext) {
    use crate::processing::inputs::audio::AudioInput;
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let source = Arc::new(source);
    let (id, alias) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            v.playback = autolight_playback::Playback::offline(source.clone());
            v.playback.seek(0.1);
            v.playback.set_playing(true);
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let input = v.analysis_source(id).unwrap();
            let token = v.begin_job(id).unwrap();
            v.finish_hpss(id, &input, &token, Default::default(), Ok(source), cx);
            let alias = v.duplicate_layer(LayerId::Audio, w, cx).unwrap();
            (id, alias)
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("listen-button").is_none());
        assert_eq!(w.find("listen-layer-audio").checked(), Some(true));
        assert_eq!(
            w.find(format!("listen-layer-{}", alias.key())).checked(),
            Some(false)
        );
        let source_revision = view.read(cx).playback.desired().source_revision;
        w.click(format!("listen-layer-{}", alias.key()), cx);
        assert_eq!(
            view.read(cx).playback.desired().source_revision,
            source_revision
        );
        assert_eq!(view.read(cx).audition_layer, Some(alias));
        assert_eq!(w.find("listen-layer-audio").checked(), Some(false));
        assert_eq!(
            w.find(format!("listen-layer-{}", alias.key())).checked(),
            Some(true)
        );
        w.click(format!("listen-layer-{}", id.key()), cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.audition, AudioInput::Layer(id));
            assert_eq!(v.playback.desired().seconds, 0.1);
            assert!(v.playback.desired().playing);
        });
        w.click("listen-layer-audio", cx);
        assert_eq!(view.read(cx).audition, AudioInput::Original);
        w.click(format!("listen-layer-{}", id.key()), cx);
        view.update(cx, |v, cx| v.remove_layer(id, w, cx));
        assert_eq!(view.read(cx).audition, AudioInput::Original);
    });
}

#[gpui_kit::test]
fn presentation_hpss_button_reports_measured_progress(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            v.begin_job(id).unwrap();
            let frames = v.analysis_source(id).unwrap().audio.source.frames;
            v.begin_progress(id, true, cx).report(frames / 2, frames);
            cx.notify();
            id
        })
    });
    cx.update(|w, cx| w.render_frame(cx));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("hpss-separate").label(), Some("Separate: 50.0%"));
        let token = view.read(cx).job(id).unwrap().token().cloned().unwrap();
        w.click("hpss-separate", cx);
        assert!(std::sync::Arc::ptr_eq(
            &token,
            view.read(cx).job(id).unwrap().token().unwrap()
        ));
    });
}

#[gpui_kit::test]
fn presentation_analysis_button_uses_scan_progress(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            v.begin_job(LayerId::Energy).unwrap();
            v.begin_progress(LayerId::Energy, true, cx);
            cx.notify();
        });
        w.render_frame(cx);
    });
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            w.find("layer-analyze").label(),
            Some("Energy scan progress: 0.0%")
        );
        let progress = view
            .read(cx)
            .job(LayerId::Energy)
            .unwrap()
            .progress()
            .unwrap()
            .clone();
        progress.report(25, 100);
        view.update(cx, |_, cx| cx.notify());
        w.render_frame(cx);
        assert_eq!(
            w.find("layer-analyze").label(),
            Some("Energy scan progress: 25.0%")
        );
        progress.indeterminate();
        view.update(cx, |_, cx| cx.notify());
        w.render_frame(cx);
        assert_eq!(w.find("layer-analyze").label(), Some("Analyze energy"));
        w.click("layer-cancel", cx);
    });
}

#[gpui_kit::test]
fn presentation_row_themes_are_independent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let alias = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.duplicate_layer(LayerId::Audio, w, cx).unwrap()
        })
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Audio, w, cx)));
    let (selection, revision, other) = view.read_with(cx, |v, _| {
        (
            v.layers.selected,
            v.playback.desired().revision,
            v.layers.appearance(LayerId::Audio).unwrap().theme,
        )
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click(format!("waveform-theme-{}", alias.key()), cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("rgb", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.appearance(alias).unwrap().theme, "rgb");
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, other);
        assert_eq!(v.default_waveform_theme().id, "rgb");
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, other);
        assert_eq!(v.layers.selected, selection);
        assert_eq!(v.playback.desired().revision, revision);
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))));
    });
}

#[gpui_kit::test]
fn presentation_row_controls_fit_deep_audio(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut parent = LayerId::Audio;
            for _ in 0..6 {
                parent = v
                    .add_child_layer(LayerKind::Harmonic, parent, w, cx)
                    .unwrap();
            }
            parent
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        let rail = w.find(format!("layer-{}", id.key())).bounds();
        let label = w.find(format!("select-layer-{}", id.key())).bounds();
        assert!(label.size.width >= px(50.0), "deep label {label:?}");
        let mut right = rail.left();
        for prefix in [
            "waveform-theme",
            "listen-layer",
            "add-child-layer",
            "visible",
        ] {
            let b = w.find(format!("{prefix}-{}", id.key())).bounds();
            assert!(
                b.left() >= right
                    && b.right() <= rail.right()
                    && b.top() >= label.bottom()
                    && b.bottom() <= rail.bottom(),
                "{prefix}: {b:?}, {rail:?}"
            );
            right = b.right();
        }
        let before = view.read(cx).playback.desired().revision;
        w.click(format!("listen-layer-{}", id.key()), cx);
        assert_eq!(view.read(cx).playback.desired().revision, before);
        assert_ne!(view.read(cx).audition_layer, Some(id));
    });
}

#[gpui_kit::test]
fn presentation_controls_fit_minimum_height_rows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for height in [24.0, 36.0, 48.0, 120.0] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.layers
                    .freeze_heights(f32::from(v.timeline_bounds.size.height));
                v.layers.resize(LayerId::Audio, height);
                v.layer_offset = 0.0;
                v.reveal_layer = None;
                cx.notify();
            });
            w.render_frame(cx);
            let row = w.find("layer-audio").bounds();
            let title = w.find("select-layer-audio").bounds();
            for id in [
                "waveform-theme-audio",
                "listen-layer-audio",
                "add-child-layer-audio",
                "visible-audio",
            ] {
                let control = w.find(id).bounds();
                assert!(control.size.height > px(0.0));
                assert!(control.top() >= title.bottom(), "{height} px: {id}");
                assert!(
                    control.bottom() <= row.bottom(),
                    "{height} px: {id} {control:?} outside {row:?}"
                );
            }
        });
    }
}

#[gpui_kit::test]
fn presentation_transport_draws_the_play_and_pause_assets(_cx: &mut TestAppContext) {
    use gpui_kit::assets::{Assets, IconName};
    use gpui_kit::{AppContext, AssetSource, HeadlessAppContext, NoopTextSystem, SharedString};
    use std::{
        borrow::Cow,
        collections::HashSet,
        sync::{Arc, Mutex},
    };

    struct RecordedIcons(Arc<Mutex<HashSet<String>>>);
    impl AssetSource for RecordedIcons {
        fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
            let asset = Assets.load(path)?;
            if asset.is_some() {
                self.0.lock().unwrap().insert(path.to_owned());
            }
            Ok(asset)
        }
        fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
            Assets.list(path)
        }
    }

    let loaded = Arc::new(Mutex::new(HashSet::new()));
    let mut app = HeadlessAppContext::with_asset_source(
        Arc::new(NoopTextSystem),
        Arc::new(RecordedIcons(loaded.clone())),
    );
    app.update(gpui_kit::init);
    let mut view = None;
    let window = app
        .open_window(size(px(1200.0), px(720.0)), |w, cx| {
            let entity = cx.new(|cx| {
                crate::app::workspace::Workspace::new(
                    w,
                    cx,
                    crate::app::preferences::Preferences::at(None),
                )
            });
            entity.update(cx, |v, _| {
                v.sources
                    .set_original(0, crate::tests::support::metadata_source("transport.wav"));
                v.playback = autolight_playback::Playback::offline(
                    v.sources.original_source().cloned().unwrap(),
                );
            });
            view = Some(entity.clone());
            cx.new(|cx| gpui_kit::base::Root::new(entity, w, cx))
        })
        .unwrap();
    let view = view.unwrap();
    for (playing, icon) in [(false, IconName::Play), (true, IconName::Pause)] {
        app.update(|cx| {
            view.update(cx, |v, cx| {
                v.playback.set_playing(playing);
                cx.notify();
            })
        });
        app.update_window(window.into(), |_, w, cx| w.render_frame(cx))
            .unwrap();
        app.run_until_parked();
        assert!(
            loaded.lock().unwrap().contains(icon.path().as_ref()),
            "transport must paint its state icon when playing={playing}"
        );
    }
}

#[gpui_kit::test]
fn compact_cue_list_and_collapsible_inspector_preserve_song_space(cx: &mut TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup_layers(
        cx,
        crate::app::preferences::Preferences::at(None),
        Layers::default(),
    );
    cx.simulate_resize(size(px(820.), px(460.)));
    cx.run_until_parked();
    let height = view.read_with(cx, |v, _| v.layer_viewport_height());
    cx.update(|w, cx| w.click("inspector-toggle", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.layer_viewport_height() > height));
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        assert!(w.try_find("layer-audio").is_none());
        assert!(
            w.find("annotation-browser").bounds().right() <= view.read(cx).timeline_bounds.left()
        );
        assert!(view.read(cx).timeline_bounds.size.width >= px(500.));
        w.click("annotation-browser-close", cx);
    });
    cx.run_until_parked();
    let start = cx.update(|w, _| w.find("resize-layer-panel").bounds().center());
    let end = start + point(px(36.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.timeline_bounds.left() > start.x + px(25.));
        assert!(!v.resizing_rail && !v.scrubbing);
        assert_eq!(v.preview_seconds, 0.);
    });
}

#[gpui_kit::test]
fn resizing_with_both_panels_open_keeps_the_drag_handle_in_reach(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(1000.0), px(640.0)));
    cx.update(|w, cx| w.click("annotation-browser-toggle", cx));
    cx.run_until_parked();
    let start = cx.update(|w, _| w.find("resize-layer-panel").bounds().center());
    let end = start + point(px(80.0), px(0.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        assert!(w.find("resize-layer-panel").bounds().center().x > start.x);
        assert!(w.try_find("annotation-browser").is_some());
        assert!(view.read(cx).timeline_bounds.size.width >= px(480.0));
    });
}
