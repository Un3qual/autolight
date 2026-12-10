//! Waveform theme selection and preferences.
use super::Workspace;
use crate::layers::LayerId;
use gpui_kit::Context;

impl Workspace {
    pub(crate) fn default_waveform_theme(
        &self,
    ) -> &'static crate::timeline::waveform::theme::WaveformTheme {
        crate::timeline::waveform::theme::by_id(self.quit_theme.get().0).unwrap()
    }
    pub fn select_layer_theme(
        &mut self,
        id: LayerId,
        theme: &'static crate::timeline::waveform::theme::WaveformTheme,
        cx: &mut Context<Self>,
    ) {
        let Some(mut value) = self.layers.appearance(id).copied() else {
            return;
        };
        value.theme = theme.id;
        value.mode = crate::timeline::audio_appearance::AudioDisplay::Waveform;
        self.layers.set_appearance(id, value);
        self.quit_theme.set((theme.id, self.quit_theme.get().1 + 1));
        self.preference_error = None;
        self.start_theme_save(cx);
        self.history_changed(cx);
    }
    pub(crate) fn restore_default_theme(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.quit_theme.get().0 != id {
            self.quit_theme.set((id, self.quit_theme.get().1 + 1));
            self.start_theme_save(cx);
        }
    }
    pub(super) fn start_theme_save(&mut self, cx: &mut Context<Self>) {
        if self.saving_theme {
            return;
        }
        self.saving_theme = true;
        let (id, revision) = self.quit_theme.get();
        let preferences = self.preferences.clone();
        let work = cx
            .background_executor()
            .spawn(async move { preferences.save(id, revision) });
        cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |view, cx| {
                view.saving_theme = false;
                if view.quit_theme.get() == (id, revision) {
                    view.preference_error = result.err();
                } else {
                    view.start_theme_save(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
