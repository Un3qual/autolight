use super::settings::BandId;
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{
    Context, IntoElement, TestSupportExt,
    assets::IconName,
    component::{
        Disableable, Selectable, Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
};
impl Workspace {
    pub(crate) fn eq_audition_key(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.modifiers != gpui_kit::Modifiers::default()
            || !matches!(event.keystroke.key.as_str(), "space" | "enter")
        {
            return false;
        }
        let target = self.editors.eq.as_ref().and_then(|(id, e)| {
            e.audition_focus
                .is_focused(window)
                .then_some((*id, e.popup.selected()))
        });
        let Some((id, band)) = target else {
            return false;
        };
        if !event.is_held
            && let Some(band) = band
        {
            self.toggle_eq_band_audition(id, band);
            cx.notify();
        }
        cx.stop_propagation();
        true
    }
    fn toggle_eq_band_audition(&mut self, id: LayerId, band: BandId) {
        if self.eq_band_audition == Some((id, band)) {
            self.stop_eq_band_audition();
        } else {
            self.start_eq_band_audition(id, band);
        }
    }
    pub(crate) fn start_eq_band_audition(&mut self, id: LayerId, band: BandId) -> bool {
        let Some((layer, _, session)) = self.live_eq.filter(|(layer, _, _)| *layer == id) else {
            return false;
        };
        if self.layers.selected != layer || !self.playback.desired().playing {
            return false;
        }
        let Some(source) = self.playback.desired().source else {
            return false;
        };
        let Some(band_settings) = self
            .layers
            .eq(id)
            .and_then(|s| s.bands.iter().find(|b| b.id == band))
        else {
            return false;
        };
        let Ok(plan) = band_settings.audition_plan(source.sample_rate) else {
            return false;
        };
        if !self.playback.set_eq_audition(session, Some(plan)) {
            return false;
        }
        self.eq_band_audition = Some((id, band));
        true
    }
    pub(crate) fn stop_eq_band_audition(&mut self) -> bool {
        if self.eq_band_audition.take().is_none() {
            return false;
        }
        if let Some((_, _, session)) = self.live_eq {
            self.playback.set_eq_audition(session, None);
        }
        true
    }
    pub(crate) fn validate_eq_band_audition(&mut self) {
        if let Some((id, band)) = self.eq_band_audition
            && (self.layers.selected != id
                || self.import.loading
                || !self.playback.desired().playing
                || !self.playback.eq_audition_active()
                || self.audio.error.is_some()
                || (self.audio.revision == self.playback.desired().revision && !self.audio.playing)
                || self.live_eq.is_none_or(|(layer, _, _)| layer != id)
                || self
                    .layers
                    .eq(id)
                    .is_none_or(|s| !s.bands.iter().any(|b| b.id == band)))
        {
            self.stop_eq_band_audition();
        }
    }
}
pub fn control(
    view: &Workspace,
    id: LayerId,
    band: BandId,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let disabled = view.import.loading
        || !view.playback.desired().playing
        || view.live_eq.is_none_or(|(layer, _, _)| layer != id);
    let selected = view.eq_band_audition == Some((id, band));
    let focus = view.filter_editor(id).unwrap().audition_focus.clone();
    let down_focus = focus.clone();
    div().id("eq-audition-control").test_support().track_focus(&focus).tab_index(0).key_context("EqBandAudition")
        .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
        .child(Button::new("eq-audition-band").ghost().small().icon(IconName::Headphones).selected(selected).toggled(selected).tab_stop(false).disabled(disabled)
            .accessibility_label("Audition band").tooltip("Toggle audition of this frequency region. Escape returns to normal EQ. Listen to this EQ first.")
            .on_click(cx.listener(move |v,_,w,cx| { down_focus.focus(w,cx); v.toggle_eq_band_audition(id,band); cx.notify(); })))
}
