use crate::layers::LayerId;
use autolight_playback::{Desired, Snapshot};
use std::collections::HashMap;

#[derive(Default)]
pub struct LayerActivity {
    clock: Option<(u64, u64)>,
    position: Option<f64>,
    include_start: bool,
    hits: HashMap<LayerId, f64>,
}

pub fn active(desired: &Desired, audio: &Snapshot) -> bool {
    desired.playing
        && audio.playing
        && desired.revision == audio.revision
        && desired.source_revision == audio.source_revision
        && desired.seek_revision == audio.seek_revision
        && audio.error.is_none()
}

impl LayerActivity {
    pub fn remove(&mut self, id: LayerId) {
        self.hits.remove(&id);
    }
    pub fn update(
        &mut self,
        desired: &Desired,
        audio: &Snapshot,
        latest: impl IntoIterator<Item = (LayerId, Option<f64>)>,
    ) {
        let clock = (desired.source_revision, desired.seek_revision);
        if self.clock != Some(clock) {
            self.clock = Some(clock);
            self.position = None;
            self.include_start = true;
            self.hits.clear();
        }
        if !active(desired, audio) {
            self.hits.clear();
            if desired.revision == audio.revision
                && desired.source_revision == audio.source_revision
                && desired.seek_revision == audio.seek_revision
            {
                self.position = Some(audio.seconds);
            }
            return;
        }
        let first = self.include_start;
        let previous = self.position.unwrap_or(desired.seconds);
        if audio.seconds < previous {
            self.hits.clear();
        } else {
            for (layer, latest) in latest {
                if let Some(time) = latest
                    && (time > previous || (first && time == previous))
                    && time <= audio.seconds
                {
                    self.hits.insert(layer, time);
                }
            }
        }
        self.position = Some(audio.seconds);
        self.include_start = false;
    }
    pub fn intensity(&self, layer: LayerId, seconds: f64) -> f32 {
        self.hits.get(&layer).map_or(0.0, |hit| {
            (1.0 - (seconds - hit) / 0.160).clamp(0.0, 1.0) as f32
        })
    }
}

pub fn latest_event(events: &[f32], seconds: f64) -> Option<f64> {
    events
        .partition_point(|t| f64::from(*t) <= seconds)
        .checked_sub(1)
        .map(|i| f64::from(events[i]))
}

#[cfg(test)]
#[path = "../tests/layers/layer_activity.rs"]
mod tests;

use crate::{app::workspace::Workspace, layers::LayerKind};
impl Workspace {
    pub(crate) fn active_region(&self, id: LayerId) -> Option<usize> {
        if id.kind() != LayerKind::Regions
            || !crate::layers::activity::active(&self.playback.desired(), &self.audio)
            || self.layer_processing(id)
            || self.input_stale(id)
        {
            return None;
        }
        self.layers
            .events_result(&id)?
            .output
            .as_ref()?
            .events
            .region_at(self.audio.seconds)
    }
    pub fn layer_brightness(&self, id: LayerId, cx: &gpui_kit::App) -> f32 {
        if ((id.is_event_processor() || id.kind().is_descriptor())
            && (self.layer_processing(id) || self.input_stale(id)))
            || !crate::layers::activity::active(&self.playback.desired(), &self.audio)
        {
            return 0.0;
        }
        match id.kind() {
            LayerKind::Regions => {
                if self.active_region(id).is_some() {
                    1.0
                } else {
                    0.0
                }
            }
            LayerKind::Audio
            | LayerKind::Harmonic
            | LayerKind::Percussive
            | LayerKind::FrequencyFilter
            | LayerKind::Stem => self.output_monitor.read(cx).level(),
            kind if kind.output_type() == crate::layers::SignalType::Curve => self
                .layers
                .curve_result(&id)
                .and_then(|s| s.output.as_ref())
                .map_or(0.0, |o| o.curve.value_at(self.audio.seconds)),
            _ => self.layer_activity.intensity(id, self.audio.seconds),
        }
    }
}
