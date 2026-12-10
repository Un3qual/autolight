use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{App, Context, Window};
/// One bounded control cache per family; selection never owns or cancels processing.
/// Spectrogram ownership is independent because row popovers can edit another layer.
#[derive(Default)]
pub(crate) struct Session {
    pub selected: Option<LayerId>,
    pub numeric: Option<(LayerId, NumericEditor)>,
    pub beat: Option<(
        LayerId,
        crate::controls::numeric_parameter::NumericParameter,
    )>,
    pub eq: Option<(LayerId, crate::processing::eq::editor::Editor)>,
    pub label: Option<(LayerId, crate::annotations::events::EventEditor)>,
    pub spectrogram: Option<(
        LayerId,
        crate::timeline::audio_appearance::SpectrogramEditor,
    )>,
}
/// The existing numeric cache retains either ordinary controls or a section-owned editor.
/// This keeps section input eviction tied to numeric mounting, not an independent family slot.
pub(crate) enum NumericEditor {
    Fields(super::form::Controls),
    Sections(crate::processing::section_detection::editing::Editor),
}
impl NumericEditor {
    pub(crate) fn controls(&self) -> &super::form::Controls {
        match self {
            Self::Fields(c) => c,
            Self::Sections(e) => &e.controls,
        }
    }
    pub(crate) fn controls_mut(&mut self) -> &mut super::form::Controls {
        match self {
            Self::Fields(c) => c,
            Self::Sections(e) => &mut e.controls,
        }
    }
}

macro_rules! editor_accessors {
    ($($field:ident: $ty:ty => $read:ident $(, $write:ident)?;)*) => {
        impl Session {
            pub fn remove(&mut self, id: LayerId) {
                self.selected = self.selected.filter(|owner| *owner != id);
                $(if self.$field.as_ref().is_some_and(|(owner, _)| *owner == id) {
                    self.$field = None;
                })*
            }
        }
        impl Workspace {
            $(pub(crate) fn $read(&self, id: LayerId) -> Option<&$ty> {
                self.editors.$field.as_ref().filter(|(owner, _)| *owner == id).map(|(_, e)| e)
            }
            $(pub(crate) fn $write(&mut self, id: LayerId) -> Option<&mut $ty> {
                self.editors.$field.as_mut().filter(|(owner, _)| *owner == id).map(|(_, e)| e)
            })?)*
        }
    };
}
editor_accessors! {
    numeric: NumericEditor => numeric_editor, numeric_editor_mut;
    beat: crate::controls::numeric_parameter::NumericParameter => beat_offset_editor;
    eq: crate::processing::eq::editor::Editor => filter_editor, filter_editor_mut;
    label: crate::annotations::events::EventEditor => label_editor, label_editor_mut;
    spectrogram: crate::timeline::audio_appearance::SpectrogramEditor => spectrogram_editor, spectrogram_editor_mut;
}

impl Workspace {
    fn new_numeric_controls(
        &mut self,
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> NumericEditor {
        let mut settings = self.layers.record(id).unwrap().settings.clone();
        let controls = super::form::Controls::new(id, &mut settings, window, cx);
        if matches!(settings, crate::document::settings::Settings::Sections(_)) {
            NumericEditor::Sections(crate::processing::section_detection::editing::Editor::new(
                id, controls, window, cx,
            ))
        } else {
            NumericEditor::Fields(controls)
        }
    }
}

impl Workspace {
    pub(crate) fn history_parameter_dragging(&self, cx: &App) -> bool {
        self.editors
            .numeric
            .as_ref()
            .is_some_and(|(_, e)| e.controls().parameters().any(|p| p.dragging(cx)))
            || self
                .editors
                .beat
                .as_ref()
                .is_some_and(|(_, p)| p.dragging(cx))
            || self
                .editors
                .eq
                .as_ref()
                .is_some_and(|(_, e)| e.gesture_active(cx))
            || self
                .editors
                .spectrogram
                .as_ref()
                .is_some_and(|(_, e)| e.parameters.dragging(cx))
    }

    pub(crate) fn reconfigure_numeric_controls(&mut self, id: LayerId, cx: &mut gpui_kit::App) {
        let Some(record) = self.layers.record(id) else {
            return;
        };
        let mut settings = record.settings.clone();
        let editor = self.numeric_controls_mut(id);
        if let Some(editor) = editor {
            editor.reconfigure(&mut settings, cx);
        }
    }
    pub(crate) fn restore_document_controls(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editors.selected = None;
        self.editors.label = None;
        self.editors.spectrogram = None;
        self.resolve_audio_appearances(cx);
        self.mount_layer_controls(self.layers.selected, window, cx);
    }
}

impl Workspace {
    pub(crate) fn mount_layer_controls(
        &mut self,
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editors.selected == Some(id) {
            return;
        }
        use crate::document::settings::Settings;
        let Some(record) = self.layers.record(id) else {
            return;
        };
        let mut settings = record.settings.clone();
        let appearance = record.audio;
        let label = record.label.clone();
        let color = record.label_color;
        if self.label_editor(id).is_none() {
            if let Some((owner, _)) = &self.editors.label {
                self.history_label_edit =
                    self.history_label_edit.filter(|current| current != owner);
            }
            let mut e = Self::new_event_editor(id, window, cx);
            e.name.update(cx, |s, cx| s.set_value(label, window, cx));
            e.color = color;
            self.editors.label = Some((id, e));
        }
        match settings {
            Settings::Energy(_)
            | Settings::Detector(_)
            | Settings::Descriptor(_)
            | Settings::Sections(_) => {
                let mut e = self
                    .editors
                    .numeric
                    .take()
                    .filter(|(owner, _)| *owner == id)
                    .map(|(_, e)| e)
                    .unwrap_or_else(|| self.new_numeric_controls(id, window, cx));
                let controls = e.controls_mut();
                controls.reconfigure(&mut settings, cx);
                controls.error = settings
                    .effective()
                    .err()
                    .or_else(|| self.live_settings_error(id));
                self.editors.numeric = Some((id, e));
            }
            Settings::Beat { offset_ms } => {
                let mut e = Self::new_beat_offset(id, window, cx);
                if let Some(source) = self.sources.original_source() {
                    let limit = crate::processing::beat_detection::editing::offset_limit(
                        source.duration_seconds(),
                    );
                    e.reconfigure_range(-limit, limit, cx);
                }
                e.reconfigure_value(offset_ms, cx);
                self.editors.beat = Some((id, e));
            }
            Settings::Eq(c) => {
                if self.filter_editor(id).is_none() {
                    let e = crate::processing::eq::editor::Editor::new(
                        id,
                        &c,
                        self.eq_sample_rate(id),
                        window,
                        cx,
                    );
                    self.editors.eq = Some((id, e));
                }
                self.sync_filter_editor(id, window, cx);
            }
            _ => {}
        }
        if appearance.is_some() {
            self.mount_spectrogram_controls(id, window, cx);
        }
        self.editors.selected = Some(id);
    }
}

impl Workspace {
    pub(crate) fn mount_spectrogram_controls(
        &mut self,
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let appearance = self.layers.appearance(id).copied();
        if let Some(a) = appearance
            && self.spectrogram_editor(id).is_none()
        {
            let (rate, _) = self.appearance_format(id);
            let e = crate::timeline::audio_appearance::SpectrogramEditor::new(
                id,
                a.spectrogram,
                rate,
                window,
                cx,
            );
            self.editors.spectrogram = Some((id, e));
        }
    }
}

impl Workspace {
    pub(crate) fn numeric_controls_for(&self, id: LayerId) -> Option<&super::form::Controls> {
        self.numeric_editor(id).map(NumericEditor::controls)
    }
    pub(crate) fn numeric_controls_mut(
        &mut self,
        id: LayerId,
    ) -> Option<&mut super::form::Controls> {
        self.numeric_editor_mut(id).map(NumericEditor::controls_mut)
    }
}
