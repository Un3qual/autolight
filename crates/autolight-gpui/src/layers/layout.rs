use super::{Layer, LayerKind, Layers};

/// Shared boundary between the ruler and scrollable layer rows.
pub(crate) const RULER_HEIGHT: f32 = 38.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Row {
    pub layer: Layer,
    pub depth: usize,
    pub top: f32,
    pub height: f32,
}

pub(crate) trait LayerLayout {
    fn freeze_heights(&mut self, height: f32);
    fn rows(&self, height: f32) -> Vec<Row>;
}
impl LayerLayout for Layers {
    fn freeze_heights(&mut self, height: f32) {
        let rows = self.rows(height);
        let defaults = layout_rows(
            self.records()
                .iter()
                .map(|r| {
                    (
                        Layer {
                            height: None,
                            collapsed: false,
                            ..r.header
                        },
                        0,
                    )
                })
                .collect(),
            height,
        );
        self.edit_heights(|layer| {
            if let Some(row) = rows
                .iter()
                .find(|r| r.layer.id == layer.id && !r.layer.collapsed)
            {
                Some(row.height)
            } else {
                // A first resize must also reserve the expanded heights of absent lanes.
                layer.height.or_else(|| {
                    defaults
                        .iter()
                        .find(|r| r.layer.id == layer.id)
                        .map(|r| r.height)
                })
            }
        });
    }
    // Both rendering and hit testing consume these rows. Small windows compact event lanes.
    fn rows(&self, height: f32) -> Vec<Row> {
        #[cfg(test)]
        self.row_builds.set(self.row_builds.get() + 1);
        layout_rows(self.visible_layers(), height)
    }
}

pub(super) fn layout_rows(visible: Vec<(Layer, usize)>, height: f32) -> Vec<Row> {
    let height = height.max(RULER_HEIGHT);
    let compact = height < 300.0;
    let mut rows: Vec<_> = visible
        .into_iter()
        .map(|(layer, depth)| Row {
            layer,
            depth,
            top: 0.0,
            height: if layer.collapsed {
                22.0
            } else {
                layer.height.unwrap_or(match layer.id.kind() {
                    LayerKind::Audio
                    | LayerKind::Harmonic
                    | LayerKind::Percussive
                    | LayerKind::FrequencyFilter
                    | LayerKind::Stem => 0.0,
                    LayerKind::Annotations => {
                        if compact {
                            72.0
                        } else {
                            96.0
                        }
                    }
                    LayerKind::OnsetStrength
                    | LayerKind::Energy
                    | LayerKind::Density
                    | LayerKind::FrequencyBalance => 60.0,
                    _ => 48.0,
                })
            },
        })
        .collect();
    let spare = (height - RULER_HEIGHT - rows.iter().map(|r| r.height).sum::<f32>()).max(0.0);
    let audio_count = rows
        .iter()
        .filter(|r| r.layer.id.kind().is_audio() && !r.layer.collapsed && r.layer.height.is_none())
        .count();
    let audio_height = if audio_count > 0 {
        (spare / audio_count as f32).clamp(48.0, 230.0)
    } else {
        0.0
    };
    for row in &mut rows {
        if row.layer.id.kind().is_audio() && !row.layer.collapsed && row.layer.height.is_none() {
            row.height = audio_height;
        }
    }
    let annotations_count = rows
        .iter()
        .filter(|r| {
            r.layer.id.kind() == LayerKind::Annotations
                && !r.layer.collapsed
                && r.layer.height.is_none()
        })
        .count();
    let remaining =
        (spare - audio_height * audio_count as f32).max(0.0) / annotations_count.max(1) as f32;
    for row in &mut rows {
        if row.layer.id.kind() == LayerKind::Annotations
            && !row.layer.collapsed
            && row.layer.height.is_none()
        {
            row.height += remaining;
        }
    }
    let mut top = RULER_HEIGHT;
    for row in &mut rows {
        row.top = top;
        top += row.height;
    }
    rows
}

// Binary search and one marker per screen bucket bound paint work at every zoom level.
pub fn visible_events(
    events: &[f32],
    start: f64,
    pps: f64,
    width: f64,
) -> impl Iterator<Item = (usize, f64)> + '_ {
    let left = events.partition_point(|t| f64::from(*t) < start);
    let right = events.partition_point(|t| f64::from(*t) <= start + width / pps);
    let mut last_bucket = None;
    events[left..right]
        .iter()
        .enumerate()
        .filter_map(move |(i, t)| {
            let x = (f64::from(*t) - start) * pps;
            let bucket = (x / 4.0).floor() as i64;
            if last_bucket == Some(bucket) {
                return None;
            }
            last_bucket = Some(bucket);
            Some((i + left, x))
        })
}
