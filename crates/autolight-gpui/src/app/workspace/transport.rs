//! Playback commands and heard-position monitoring.
use super::{TogglePlayback, Workspace};
use crate::layers::LayerKind;
use autolight_playback::Snapshot;
use gpui_kit::{Context, Window};

impl Workspace {
    pub(super) fn toggle_playback(
        &mut self,
        _: &TogglePlayback,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sources.original_source().is_none()
            || self.event_drag.is_some()
            || self.menus.root.is_some()
        {
            return;
        }
        let desired = self.playback.desired();
        if !desired.playing && self.preview_seconds >= self.viewport.duration_seconds {
            self.preview_seconds = 0.0;
            self.playback.seek(0.0);
        }
        self.playback.set_playing(!desired.playing);
        // The worker may coalesce a quick pause/resume without a paused snapshot.
        self.layer_activity
            .update(&self.playback.desired(), &self.audio, []);
        self.monitor_audio(cx);
        cx.notify();
    }

    pub(super) fn accept_audio(&mut self, audio: Snapshot) {
        let desired = self.playback.desired();
        if desired.source.is_none() || audio.source_revision != desired.source_revision {
            return;
        }
        let latest: Vec<_> = self
            .layers
            .records()
            .iter()
            .map(|l| {
                let id = l.id;
                let time = if id.kind() == LayerKind::Annotations {
                    self.layers
                        .cue(id)
                        .and_then(|c| c.latest_start(audio.seconds))
                } else {
                    self.layers.event_data(id).and_then(|(events, _)| {
                        crate::layers::activity::latest_event(events, audio.seconds)
                    })
                };
                (id, time)
            })
            .collect();
        self.layer_activity.update(&desired, &audio, latest);
        if audio.seek_revision == desired.seek_revision && !self.scrubbing {
            self.preview_seconds = audio.seconds;
            if audio.playing && self.follow_playback && self.event_drag.is_none() {
                self.viewport.follow(audio.seconds, self.width());
            }
        }
        self.audio = audio;
    }

    pub(crate) fn monitor_audio(&mut self, cx: &mut Context<Self>) {
        if self.monitoring_audio {
            return;
        }
        self.monitoring_audio = true;
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(8))
                    .await;
                let running = view.update(cx, |view, cx| {
                    let audio = view.playback.snapshot();
                    if audio != view.audio {
                        view.accept_audio(audio.clone());
                        cx.notify();
                    }
                    view.validate_eq_band_audition();
                    let desired = view.playback.desired();
                    let running = desired.revision != audio.revision || audio.playing;
                    view.output_monitor
                        .update(cx, |display, cx| display.poll(&view.playback, !running, cx));
                    if !running {
                        view.monitoring_audio = false;
                    }
                    running
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}
