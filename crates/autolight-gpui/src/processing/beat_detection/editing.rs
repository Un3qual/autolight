//! Per-consumer detector timing controls; the global grid is a separate feature.
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Window};

pub(crate) fn offset_limit(duration: f64) -> f32 {
    let limit = (duration * 1000.0) as f32;
    // Round milliseconds inward so the control endpoints remain valid seconds,
    // including fractional durations and clips shorter than 1 ms.
    if f64::from(limit) / 1000.0 > duration {
        limit.next_down()
    } else {
        limit
    }
}

impl Workspace {
    pub(crate) fn new_beat_offset(
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> crate::controls::numeric_parameter::NumericParameter {
        let input = crate::controls::numeric_parameter::NumericParameter::new(
            0.0,
            -3_600_000.0,
            3_600_000.0,
            1.0,
            gpui_kit::component::slider::SliderScale::Linear,
            cx,
        );
        Self::watch_history_parameter(&input, cx);
        input.watch(
            window,
            cx,
            move |v, value, _, cx| v.apply_beat_offset_for(id, value, cx),
            |_, _, _| {},
        );
        input
    }
    pub(crate) fn apply_beat_offset_for(
        &mut self,
        id: LayerId,
        offset_ms: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.sources.original_source() else {
            return;
        };
        self.layers.edit_settings(id, |settings| {
            *settings = crate::document::settings::Settings::Beat { offset_ms };
        });
        let value = f64::from(offset_ms) / 1000.0;
        let Some(state) = self.layers.analysis_result_mut(&id) else {
            return;
        };
        self.jobs.get_mut(&id).unwrap().message = Some(
            state
                .set_offset_seconds(value, source.duration_seconds())
                .map_or_else(|e| e, |_| "Timing offset applied.".into()),
        );
        self.discard_stale_event_selection();
        self.history_changed(cx);
    }
}
