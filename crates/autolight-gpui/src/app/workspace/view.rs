//! Main window composition.
use super::{Quit, Workspace};
use crate::layers::LayerLayout;
use crate::{
    layers::{LayerKind, RULER_HEIGHT},
    timeline,
};
use gpui_kit::{
    Bounds, Context, DragMoveEvent, ExternalPaths, FileDropEvent, IntoElement, MouseButton,
    MouseMoveEvent, Render, TestSupportExt, Window,
    component::{
        Sizable,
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
        let eq_selected =
            self.inspector_open && self.layers.selected.kind() == LayerKind::FrequencyFilter;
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
        let compact_browser = self.annotation_browser.open
            && f32::from(window.viewport_size().width)
                - self.rail_width
                - crate::annotations::browser::PANEL_WIDTH
                < 480.0;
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
            .text_color(rgb(0xededed))
            .bg(rgba(0x16161699))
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
                                        && view.inspector_open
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
            .child(self.title_bar(cx))
            .when(!loaded, |el| el.child(self.empty_song(cx)))
            .when(loaded, |el| {
                el.child(self.toolbar(cx)).child(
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
                                .when(compact_browser, |el| {
                                    el.child(crate::annotations::browser::panel(self, cx))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_1()
                                        .min_w_0()
                                        .relative()
                                        .when(!compact_browser, |el| {
                                            el.child(crate::layers::panel::rail(
                                                self, rows, window, cx,
                                            ))
                                        })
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
                                .when(self.annotation_browser.open && !compact_browser, |el| {
                                    el.child(crate::annotations::browser::panel(self, cx))
                                }),
                        )
                        .when(self.inspector_open, |el| {
                            el
                                // A fixed baseline keeps layer geometry independent of the selected
                                // inspector. Larger inspectors cover lower rows instead of resizing them.
                                .child(div().h(px(68.0)).flex_shrink_0())
                                .child(
                                    div()
                                        .id("inspector-pane")
                                        .test_support()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .occlude()
                                        .bg(rgba(0x222222ff))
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
                                                                v.reveal_layer =
                                                                    Some(v.layers.selected);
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
                                )
                        }),
                )
            })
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
