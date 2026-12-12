use super::{FitWaveform, ImportAudio, RedoCue, TogglePlayback, UndoCue, Workspace};
use crate::{app::presentation::toolbar_icon, layers::LayerId, timeline};
use gpui_kit::{
    Context, IntoElement, TestSupportExt,
    assets::IconName,
    component::{
        Disableable, Selectable, Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba,
};

fn separator() -> impl IntoElement {
    div()
        .mx(px(5.0))
        .w(px(1.0))
        .h(px(16.0))
        .bg(rgba(0xffffff24))
}

impl Workspace {
    fn import_button(&self, empty: bool, cx: &Context<Self>) -> Button {
        let button = Button::new("import")
            .icon(IconName::FolderOpen)
            .accessibility_label("Import Audio")
            .tooltip("Import audio  ⌘O")
            .loading(self.import.loading && self.processing_visible(LayerId::Audio))
            .disabled(self.import.loading)
            .on_click(cx.listener(|v, _, w, cx| v.choose_audio(&ImportAudio, w, cx)));
        let button = if empty {
            button.primary().label(if self.import.loading {
                "Importing…"
            } else {
                "Choose file"
            })
        } else {
            button.ghost().small().size(px(30.0))
        };
        self.progress_button(LayerId::Audio, button)
    }

    pub(super) fn empty_song(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("empty-song")
            .test_support()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .bg(rgb(0x171717))
            .child(
                div()
                    .text_size(px(19.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .child(if self.import.loading {
                        "Opening audio"
                    } else {
                        "Drop audio here"
                    }),
            )
            .child(self.import_button(true, cx))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0xaaaaaa))
                    .child("WAV, MP3, M4A, FLAC, Ogg or AIFF"),
            )
            .when_some(self.import.error.clone(), |el, error| {
                el.child(
                    div()
                        .max_w(px(520.0))
                        .text_color(rgb(0xffb3ad))
                        .child(error),
                )
            })
    }

    pub(super) fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let desired = self.playback.desired();
        let preview = self.scrubbing
            || desired.source.is_some() && desired.seek_revision != self.audio.seek_revision;
        let error = self
            .import
            .error
            .clone()
            .or_else(|| self.audio.error.clone())
            .or_else(|| self.detail.borrow().error.clone())
            .or_else(|| self.preference_error.clone());
        let bar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(52.0))
            .pl(px(86.0))
            .pr(px(14.0))
            .gap(px(10.0))
            .border_b_1()
            .border_color(rgba(0xffffff14))
            .bg(rgba(0x202020ce));
        let Some(song) = self.sources.original_source() else {
            return bar.child(
                div()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .child("Autolight"),
            );
        };
        let file = song
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let format = format!(
            "{} Hz · {}",
            song.sample_rate,
            if song.channels == 1 { "Mono" } else { "Stereo" }
        );
        bar.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .truncate()
                        .child(file),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .truncate()
                        .text_color(rgb(if error.is_some() { 0xffb3ad } else { 0xb5b5b5 }))
                        .child(error.unwrap_or(format)),
                ),
        )
        .child(
            Button::new("play")
                .secondary()
                .small()
                .size(px(32.0))
                .icon(if desired.playing {
                    IconName::Pause
                } else {
                    IconName::Play
                })
                .accessibility_label(if desired.playing { "Pause" } else { "Play" })
                .tooltip("Play / Pause  Space")
                .on_click(cx.listener(|v, _, w, cx| v.toggle_playback(&TogglePlayback, w, cx))),
        )
        .child(
            div()
                .w(px(180.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .font_family(".AppleSystemUIFontMonospaced")
                        .child(
                            div()
                                .text_size(px(17.0))
                                .child(timeline::time_label(self.preview_seconds, true)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(0xb5b5b5))
                                .child(format!(
                                    "/ {}",
                                    timeline::time_label(song.duration_seconds(), false)
                                )),
                        ),
                )
                .when(preview, |el| {
                    el.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0xcccccc))
                            .child(format!(
                                "Preview · Audio {}",
                                timeline::time_label(self.audio.seconds, true)
                            )),
                    )
                }),
        )
        .child(self.output_monitor.clone())
        .child(self.import_button(false, cx))
        .child(crate::annotations::browser::toggle(self, cx))
    }

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("timeline-tools")
            .test_support()
            .h(px(40.0))
            .px(px(12.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(3.0))
            .bg(rgb(0x232323))
            .child(crate::layers::menu::analysis(self, cx))
            .child(separator())
            .child(
                toolbar_icon("undo-cue", IconName::Undo2)
                    .accessibility_label("Undo")
                    .tooltip("Undo  ⌘Z")
                    .disabled(!self.history.can_undo() || self.import.loading)
                    .on_click(cx.listener(|v, _, w, cx| v.undo_cue(&UndoCue, w, cx))),
            )
            .child(
                toolbar_icon("redo-cue", IconName::Redo2)
                    .accessibility_label("Redo")
                    .tooltip("Redo  ⇧⌘Z")
                    .disabled(!self.history.can_redo() || self.import.loading)
                    .on_click(cx.listener(|v, _, w, cx| v.redo_cue(&RedoCue, w, cx))),
            )
            .child(separator())
            .child(crate::timeline::grid::ui::selector(self, cx))
            .child(crate::timeline::grid::ui::grid_toggle(self, cx))
            .child(crate::timeline::grid::ui::snap_toggle(self, cx))
            .child(crate::timeline::grid::ui::edit_toggle(self, cx))
            .child(crate::timeline::grid::ui::follow_toggle(self, cx))
            .child(div().flex_1())
            .child(crate::annotations::cues::inspector::creation(self, cx))
            .child(separator())
            .child(
                toolbar_icon("zoom-out", IconName::ZoomOut)
                    .accessibility_label("Zoom out")
                    .tooltip("Zoom out")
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
                    .on_click(
                        cx.listener(|view, _, window, cx| view.fit(&FitWaveform, window, cx)),
                    ),
            )
            .child(separator())
            .child(
                toolbar_icon("inspector-toggle", IconName::PanelBottom)
                    .selected(self.inspector_open)
                    .toggled(self.inspector_open)
                    .tooltip("Show or hide inspector")
                    .accessibility_label("Inspector")
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.stop_eq_band_audition();
                        v.finish_eq_gesture(w, cx);
                        v.inspector_open = !v.inspector_open;
                        v.focus.focus(w, cx);
                        cx.notify();
                    })),
            )
    }
}
