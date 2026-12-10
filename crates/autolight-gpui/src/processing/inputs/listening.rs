use crate::app::presentation::layer_action;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::inputs::audio::AudioInput,
};
use gpui_kit::{
    Context, IntoElement,
    component::{Disableable, Selectable},
    prelude::*,
    px, relative,
};

impl Workspace {
    pub(crate) fn can_listen_to(&self, id: LayerId) -> bool {
        if id.kind() == LayerKind::FrequencyFilter {
            self.analysis_source_ref(id).is_ok()
        } else {
            self.resolve_source_ref(if id.kind() == LayerKind::Audio {
                AudioInput::Original
            } else {
                AudioInput::Layer(id)
            })
            .is_ok()
        }
    }
    pub fn listen_to(&mut self, input: AudioInput, cx: &mut Context<Self>) {
        let eq_input = match input {
            AudioInput::Layer(id) if id.kind() == LayerKind::FrequencyFilter => {
                self.analysis_source(id).ok().map(|input| (id, input))
            }
            _ => None,
        };
        let snapshot = if let Some((_, parent)) = &eq_input {
            parent.audio.clone()
        } else {
            let Ok(snapshot) = self.resolve_source(input) else {
                return;
            };
            snapshot
        };
        let desired = self.playback.desired();
        let heard = self.playback.snapshot();
        let seconds = if heard.source_revision == desired.source_revision
            && heard.seek_revision == desired.seek_revision
        {
            heard.seconds
        } else {
            desired.seconds
        };
        if let Some((id, parent)) = eq_input {
            let Some(settings) = self.layers.eq(id) else {
                return;
            };
            let Ok(plan) = settings.compile(parent.audio.source.sample_rate) else {
                return;
            };
            if let Some((layer, key, session)) = self.live_eq
                && layer == id
                && key == parent.audio.key
                && self.playback.update_eq(session, plan.clone())
            {
                return;
            }
            self.stop_eq_band_audition();
            let session = self.playback.replace_source_with_eq_at(
                parent.audio.source.clone(),
                plan,
                seconds,
                desired.playing,
            );
            self.live_eq = Some((id, parent.audio.key, session));
        } else {
            self.stop_eq_band_audition();
            self.live_eq = None;
            self.playback
                .replace_source_at(snapshot.source.clone(), seconds, desired.playing);
        }
        self.audition = input;
        self.audition_layer = match input {
            AudioInput::Layer(id) => Some(id),
            AudioInput::Original => self
                .layers
                .records()
                .iter()
                .find(|l| l.id.kind() == LayerKind::Audio)
                .map(|l| l.id),
        };
        self.monitor_audio(cx);
        cx.notify();
    }
}
pub fn listen_control(
    view: &Workspace,
    id: LayerId,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let input = if id.kind() == LayerKind::Audio {
        AudioInput::Original
    } else {
        AudioInput::Layer(id)
    };
    layer_action(format!("listen-layer-{}", id.key()))
        .icon(
            gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Volume2)
                .size(px(14.0))
                .max_h(relative(1.0)),
        )
        .selected(view.audition_layer == Some(id))
        .toggled(view.audition_layer == Some(id))
        .disabled(
            view.import.loading || (!view.can_listen_to(id) && view.audition_layer != Some(id)),
        )
        .accessibility_label(format!(
            "Listen to {} → {}",
            view.input_path(id),
            id.label()
        ))
        .tooltip("Listen to this audio layer")
        .on_click(cx.listener(move |v, _, _, cx| {
            if v.import.loading || !v.can_listen_to(id) {
                return;
            }
            if v.audition != input {
                v.listen_to(input, cx);
            }
            v.audition_layer = Some(id);
            cx.notify();
        }))
}
