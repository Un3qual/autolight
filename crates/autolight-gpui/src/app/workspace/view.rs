//! Main window composition.
use super::{FitWaveform, ImportAudio, Quit, RedoCue, TogglePlayback, UndoCue, Workspace};
use crate::app::presentation::toolbar_icon;
use crate::layers::LayerLayout;
use crate::{
    layers::{LayerId, LayerKind, RULER_HEIGHT},
    timeline,
};
use gpui_kit::{
    Bounds, Context, DragMoveEvent, ExternalPaths, FileDropEvent, IntoElement, MouseButton,
    MouseMoveEvent, Render, TestSupportExt, Window,
    assets::IconName,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba,
};

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.mount_layer_controls(self.layers.selected, window, cx);
        let source = self
            .resolve_source_ref(crate::processing::inputs::audio::AudioInput::Original)
            .ok()
            .map(|s| s.key);
        if self.annotation_browser.source != source {
            self.annotation_browser.reset(window, cx);
            self.annotation_browser.source = source;
        }
        self.validate_eq_band_audition();
        let eq_selected = self.layers.selected.kind() == LayerKind::FrequencyFilter;
        let paired = self
            .live_eq
            .is_some_and(|(id, _, _)| id == self.layers.selected);
        self.playback.set_eq_spectrum_enabled(eq_selected && paired);
        self.sync_eq_spectrum_source(cx);
        if let Some(appearance) = self.layers.appearance(self.layers.selected) {
            self.playback.set_eq_spectrum_settings(appearance.spectrum);
        }
        let scrolling_enabled = !self.scrubbing
            && !self.cue_gesture_active()
            && self.grid_drag.is_none()
            && self.layer_edit.is_none()
            && self.event_drag.is_none();
        if let Some(offset) = self
            .layer_scrollbar
            .take_request()
            .filter(|_| scrolling_enabled)
        {
            self.layer_offset = offset;
        }
        let mut committed_rows = self
            .layers
            .rows(f32::from(self.timeline_bounds.size.height));
        let scroll_max = self.layer_scroll_max_for(&committed_rows);
        self.layer_offset = self.layer_offset.clamp(0.0, scroll_max);
        for row in &mut committed_rows {
            row.top -= self.layer_offset;
        }
        let height = self.layer_viewport_height() - RULER_HEIGHT;
        self.layer_scrollbar.sync(
            Bounds::new(
                self.timeline_bounds.origin + gpui_kit::point(px(0.0), px(RULER_HEIGHT)),
                gpui_kit::size(self.timeline_bounds.size.width, px(height)),
            ),
            gpui_kit::size(self.timeline_bounds.size.width, px(height + scroll_max)),
            gpui_kit::point(px(0.0), px(-self.layer_offset)),
            scrolling_enabled,
        );
        self.retire_spectrogram_images(window);
        self.prepare_spectrogram_rows(
            &committed_rows,
            self.width(),
            f64::from(window.scale_factor()),
            cx,
        );
        self.sync_processing_progress(cx);
        let drag_preview = self.layer_drag_preview();
        let rows = drag_preview
            .as_ref()
            .map_or(committed_rows.as_slice(), |p| p.rows.as_slice());
        self.inspector.sync(
            self.layers
                .annotation_target()
                .and_then(|id| self.layers.cue(id).map(|c| (id, c))),
            window,
            cx,
        );
        if self.annotation_browser.open {
            self.sync_annotation_browser(cx);
        }
        let loaded = self.sources.original_source().is_some();
        let desired = self.playback.desired();
        let play_label = if desired.playing { "Pause" } else { "Play" };
        let pending_seek =
            desired.source.is_some() && desired.seek_revision != self.audio.seek_revision;
        let position_label = if self.scrubbing || pending_seek {
            "PREVIEW POSITION"
        } else {
            "AUDIO POSITION"
        };
        let filename = self
            .sources
            .original_source()
            .and_then(|s| s.path.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No audio imported".into());
        let metadata = self
            .sources
            .original_source()
            .map(|s| {
                format!(
                    "{} Hz  ·  {}  ·  {}",
                    s.sample_rate,
                    if s.channels == 1 {
                        "Mono".into()
                    } else {
                        format!("{} channels", s.channels)
                    },
                    timeline::time_label(s.duration_seconds(), true)
                )
            })
            .unwrap_or_else(|| "WAV, MP3, M4A, FLAC, Ogg or AIFF".into());
        let drag_owner = cx.entity();
        div()
            .id("workspace")
            .relative()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .tab_group()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font_family(".AppleSystemUIFont")
            .text_size(px(13.0))
            .text_color(rgb(0xededf0))
            .bg(rgba(0x18181ca8))
            .on_drag_move(
                cx.listener(|view, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let count = event.drag(cx).paths().len();
                    if view.audio_drop_files != Some(count) {
                        view.audio_drop_files = Some(count);
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(Self::drop_audio))
            .on_action(cx.listener(Self::choose_audio))
            .on_action(cx.listener(Self::fit))
            .on_action(cx.listener(Self::toggle_playback))
            .on_action(cx.listener(Self::add_cue))
            .on_action(cx.listener(Self::undo_cue))
            .on_action(cx.listener(Self::redo_cue))
            .on_action(cx.listener(Self::delete_cue))
            .on_action(cx.listener(Self::copy_cue))
            .on_action(cx.listener(Self::paste_cue))
            .on_action(cx.listener(Self::duplicate_cue))
            .on_action(cx.listener(Self::rename_cue))
            .on_action(cx.listener(Self::toggle_annotation_browser))
            .capture_key_down(cx.listener(Self::playback_key))
            .on_modifiers_changed(cx.listener(
                |view, event: &gpui_kit::ModifiersChangedEvent, _, cx| {
                    if view
                        .grid_drag
                        .is_some_and(|drag| drag.stretch != event.modifiers.shift)
                    {
                        view.update_grid_drag_mode(event.modifiers.shift);
                        cx.notify();
                    }
                },
            ))
            .on_action(cx.listener(
                |v, _: &crate::diagnostics::workspace::OpenDiagnostics, w, cx| {
                    v.open_diagnostics(w, cx);
                },
            ))
            .on_action(|_: &Quit, _, cx| cx.quit())
            .child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let file_owner = drag_owner.clone();
                        window.on_mouse_event(move |event: &FileDropEvent, phase, _, cx| {
                            if phase == gpui_kit::DispatchPhase::Bubble
                                && matches!(event, FileDropEvent::Exited | FileDropEvent::Ended)
                            {
                                file_owner.update(cx, |view, cx| {
                                    if view.audio_drop_files.take().is_some() {
                                        cx.notify();
                                    }
                                });
                            }
                        });
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == gpui_kit::DispatchPhase::Bubble {
                                drag_owner.update(cx, |view, cx| {
                                    view.drag(event, window, cx);
                                    if view.layers.selected.kind() == LayerKind::FrequencyFilter
                                        && !view.import.loading
                                    {
                                        view.hover_eq_band(
                                            view.layers.selected,
                                            event.position,
                                            window,
                                            cx,
                                        );
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_scrub))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_scrub))
            .child(
                div()
                    .h(px(60.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(88.0))
                    .pr(px(20.0))
                    .border_b_1()
                    .border_color(rgba(0xffffff14))
                    .child(
                        div().flex().items_center().gap(px(12.0)).child(
                            div()
                                .text_size(px(17.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child("Autolight"),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(self.output_monitor.clone())
                            .child(
                                Button::new("import")
                                    .primary()
                                    .with_size(px(24.0))
                                    .h(px(36.0))
                                    .icon(IconName::FolderOpen)
                                    .child(div().text_size(px(14.0)).child("Import Audio"))
                                    .loading(
                                        self.import.loading
                                            && self.processing_visible(LayerId::Audio),
                                    )
                                    .accessibility_label("Import Audio")
                                    .tooltip("Import Audio  ⌘O")
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.choose_audio(&ImportAudio, window, cx)
                                    }))
                                    .map(|button| self.progress_button(LayerId::Audio, button)),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(54.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(20.0))
                    .gap(px(20.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .child(filename),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(
                                        if self.import.error.is_some() || self.audio.error.is_some()
                                        {
                                            rgb(0xffc4c4)
                                        } else {
                                            rgb(0xa0a0a6)
                                        },
                                    )
                                    .child(
                                        self.import
                                            .error
                                            .clone()
                                            .or_else(|| self.audio.error.clone())
                                            .or_else(|| self.detail.borrow().error.clone())
                                            .or_else(|| self.preference_error.clone())
                                            .unwrap_or(metadata),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                toolbar_icon("undo-cue", IconName::Undo2)
                                    .size(px(32.0))
                                    .accessibility_label("Undo")
                                    .tooltip("Undo  ⌘Z")
                                    .disabled(!self.history.can_undo() || self.import.loading)
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.undo_cue(&UndoCue, w, cx)),
                                    ),
                            )
                            .child(
                                toolbar_icon("redo-cue", IconName::Redo2)
                                    .size(px(32.0))
                                    .accessibility_label("Redo")
                                    .tooltip("Redo  ⇧⌘Z")
                                    .disabled(!self.history.can_redo() || self.import.loading)
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.redo_cue(&RedoCue, w, cx)),
                                    ),
                            )
                            .child(crate::layers::menu::analysis(self, cx))
                            .child(crate::timeline::grid::ui::selector(self, cx))
                            .child(crate::timeline::grid::ui::grid_toggle(self, cx))
                            .child(crate::timeline::grid::ui::snap_toggle(self, cx))
                            .child(crate::timeline::grid::ui::edit_toggle(self, cx))
                            .child(crate::timeline::grid::ui::follow_toggle(self, cx))
                            .child(crate::annotations::browser::toggle(self, cx))
                            .child(
                                toolbar_icon("zoom-out", IconName::ZoomOut)
                                    .accessibility_label("Zoom out")
                                    .tooltip("Zoom out")
                                    .disabled(!loaded)
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.stop_eq_band_audition();
                                        view.cancel_grid_drag(cx);
                                        view.cancel_layer_edit();
                                        view.cancel_event_drag();
                                        view.cancel_cue_gesture();
                                        view.follow_playback = false;
                                        view.viewport.zoom(0.5, view.width() / 2.0, view.width());
                                        cx.notify();
                                    })),
                            )
                            .child(
                                toolbar_icon("zoom-in", IconName::ZoomIn)
                                    .accessibility_label("Zoom in")
                                    .tooltip("Zoom in")
                                    .disabled(!loaded)
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.stop_eq_band_audition();
                                        view.cancel_grid_drag(cx);
                                        view.cancel_layer_edit();
                                        view.cancel_event_drag();
                                        view.cancel_cue_gesture();
                                        view.follow_playback = false;
                                        view.viewport.zoom(2.0, view.width() / 2.0, view.width());
                                        cx.notify();
                                    })),
                            )
                            .child(
                                toolbar_icon("fit", IconName::Maximize)
                                    .accessibility_label("Fit waveform")
                                    .tooltip("Fit waveform  ⌘0")
                                    .disabled(!loaded)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.fit(&FitWaveform, window, cx)
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .border_t_1()
                            .border_b_1()
                            .border_color(rgba(0xffffff12))
                            .relative()
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .relative()
                                    .child(crate::layers::panel::rail(self, rows, window, cx))
                                    .child(timeline::element(self, rows, scroll_max, cx))
                                    .child(crate::layers::row_chrome::processing_for(
                                        self,
                                        rows,
                                        RULER_HEIGHT,
                                        "",
                                    ))
                                    .child(crate::layers::drag::overlay(
                                        self,
                                        drag_preview.as_ref(),
                                        cx,
                                    )),
                            )
                            .when(self.annotation_browser.open, |el| {
                                el.child(crate::annotations::browser::panel(self, cx))
                            }),
                    )
                    // A fixed baseline keeps layer geometry independent of the selected
                    // inspector. Larger inspectors cover lower rows instead of resizing them.
                    .child(div().h(px(88.0)).flex_shrink_0())
                    .child(
                        div()
                            .id("inspector-overlay")
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .occlude()
                            .bg(rgba(0x232327f5))
                            .child(
                                gpui_kit::canvas(
                                    {
                                        let owner = cx.entity();
                                        move |bounds, window, cx| {
                                            owner.update(cx, |v, _| {
                                                if v.inspector_bounds != bounds {
                                                    v.inspector_bounds = bounds;
                                                    // Timeline prepaint has already used the previous
                                                    // inspector height; reveal against the new one next frame.
                                                    v.reveal_layer = Some(v.layers.selected);
                                                    window.request_animation_frame();
                                                }
                                            })
                                        }
                                    },
                                    |_, _, _, _| (),
                                )
                                .absolute()
                                .size_full(),
                            )
                            .child(crate::layers::inspector::render(
                                self,
                                f32::from(window.viewport_size().height),
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .h(px(72.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(22.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(18.0))
                            .child(
                                Button::new("play")
                                    .secondary()
                                    .with_size(px(24.0))
                                    .size(px(36.0))
                                    .icon(if desired.playing {
                                        IconName::Pause
                                    } else {
                                        IconName::Play
                                    })
                                    .accessibility_label(play_label)
                                    .disabled(!loaded)
                                    .tooltip("Play / Pause  Space")
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.toggle_playback(&TogglePlayback, window, cx)
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .font_family(".AppleSystemUIFontMonospaced")
                                            .text_size(px(23.0))
                                            .child(timeline::time_label(
                                                self.preview_seconds,
                                                true,
                                            )),
                                    )
                                    .child(
                                        div().text_size(px(10.0)).text_color(rgb(0xa0a0a8)).child(
                                            if self.scrubbing || pending_seek {
                                                format!(
                                                    "{position_label}  ·  Audio {}",
                                                    timeline::time_label(self.audio.seconds, true)
                                                )
                                            } else {
                                                position_label.into()
                                            },
                                        ),
                                    ),
                            ),
                    ),
            )
            .when(self.perf.borrow().enabled, |el| {
                el.child(
                    Button::new("timings")
                        .ghost()
                        .small()
                        .label("Report timings")
                        .on_click(cx.listener(|view, _, window, _| {
                            let (spectral, raster) = view.spectrogram.borrow().retained_bytes();
                            eprintln!(
                                "SPECTRO retained spectral_bytes={spectral} raster_bytes={raster}"
                            );
                            view.perf.borrow_mut().report(window);
                        })),
                )
            })
            .when_some(self.audio_drop_files, |el, count| {
                el.child(
                    div()
                        .id("audio-drop-target")
                        .test_support()
                        .absolute()
                        .inset_0()
                        .m(px(12.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgba(0xffffff70))
                        .bg(rgba(0x18181ce8))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(22.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(if self.import.loading {
                                    "Wait for the current import to finish"
                                } else if count != 1 {
                                    "Drop one audio file at a time"
                                } else {
                                    "Drop audio to import"
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(0xb5b5be))
                                .child("WAV, MP3, M4A, FLAC, Ogg or AIFF"),
                        ),
                )
            })
    }
}
