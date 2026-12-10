//! Authored mutations. Callers coordinate runtime safety, processing and history effects.
use super::{Layer, LayerId, Layers, Record};
use crate::document::{appearance::AudioAppearance, cues::CueColor, settings::Settings};

impl Layers {
    /// Read-only ordered records; structure and authored writes stay with this owner.
    pub fn records(&self) -> &[Record] {
        &self.items
    }
    /// Apply one ordinary settings edit, preserving inactive drafts and constraining linked values.
    pub fn edit_settings(&mut self, id: LayerId, edit: impl FnOnce(&mut Settings)) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let before = record.settings.clone();
        edit(&mut record.settings);
        record.settings.constrain();
        record.settings != before
    }
    pub fn constrain_settings(&mut self, id: LayerId) {
        if let Some(record) = self.record_mut(id) {
            record.settings.constrain();
        }
    }
    pub fn set_appearance(&mut self, id: LayerId, value: AudioAppearance) -> bool {
        let Some(current) = self.record_mut(id).and_then(|r| r.audio.as_mut()) else {
            return false;
        };
        let changed = *current != value;
        *current = value;
        changed
    }
    pub fn set_label(&mut self, id: LayerId, label: String) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let changed = record.label != label;
        record.label = label;
        changed
    }
    pub fn set_label_color(&mut self, id: LayerId, color: CueColor) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let changed = record.label_color != color;
        record.label_color = color;
        changed
    }
    pub fn set_color(&mut self, id: LayerId, color: u32) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let changed = record.header.color != color;
        record.header.color = color;
        changed
    }
    pub fn set_visible(&mut self, id: LayerId, visible: bool) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let changed = record.header.visible != visible;
        record.header.visible = visible;
        changed
    }
    pub fn set_collapsed(&mut self, id: LayerId, collapsed: bool) -> bool {
        let Some(record) = self.record_mut(id) else {
            return false;
        };
        let changed = record.header.collapsed != collapsed;
        record.header.collapsed = collapsed;
        changed
    }
    pub fn edit_heights(&mut self, mut height: impl FnMut(&Layer) -> Option<f32>) {
        for record in &mut self.items {
            record.header.height = height(&record.header);
        }
    }
    pub fn resize(&mut self, id: LayerId, height: f32) {
        if height.is_finite()
            && let Some(record) = self.record_mut(id)
        {
            record.header.height = Some(height.clamp(
                if id.kind() == super::LayerKind::Annotations {
                    72.0
                } else {
                    24.0
                },
                1200.0,
            ));
        }
    }
    /// Clamp imported timing drafts and update completed offsets in one record-order pass.
    /// Consume the iterator to apply updates; callers present each returned error/editor value.
    pub fn clamp_beat_offsets(
        &mut self,
        limit_ms: f32,
        duration_seconds: f64,
    ) -> impl Iterator<Item = (LayerId, f32, Result<(), String>)> {
        self.items.iter_mut().filter_map(move |record| {
            let Settings::Beat { offset_ms } = &mut record.settings else {
                return None;
            };
            *offset_ms = offset_ms.clamp(-limit_ms, limit_ms);
            let result = if let crate::document::results::ResultData::Beats(state) =
                &mut std::sync::Arc::make_mut(&mut record.computation).data
            {
                state.set_offset_seconds(f64::from(*offset_ms) / 1000.0, duration_seconds)
            } else {
                Ok(())
            };
            Some((record.header.id, *offset_ms, result))
        })
    }
    pub fn remap_region_sources(&mut self, pairs: &[(LayerId, LayerId)]) {
        for &(_, new) in pairs {
            if let Some(record) = self.record_mut(new)
                && let Settings::Detector(config) = &mut record.settings
                && let Some(source) = config.region_source
                && let Some((_, copy)) = pairs.iter().find(|(old, _)| *old == source)
            {
                config.region_source = Some(*copy);
            }
        }
    }
}
