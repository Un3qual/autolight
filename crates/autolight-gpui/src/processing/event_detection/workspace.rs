use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::Context;
impl Workspace {
    pub fn analyze_selected_events(&mut self, cx: &mut Context<Self>) {
        let id = self.layers.selected;
        if self.import.loading || !id.is_event_processor() {
            return;
        }
        self.analyze_events_for(id, cx);
    }
    pub(crate) fn analyze_events_for(&mut self, id: LayerId, cx: &mut Context<Self>) {
        let result = self.detector_settings(id).and_then(|settings| {
            if let crate::processing::event_detection::DetectorSettings::BeatFilter(s) = settings {
                self.request_event_filter(id, s, cx)
            } else if id.kind() == crate::layers::LayerKind::RegionFilter {
                self.queue_live_update(id, true, cx)
            } else {
                self.request_curve_events(id, settings, cx)
            }
        });
        if let Err(error) = result
            && let Some(editor) = self.numeric_controls_mut(id)
        {
            editor.error = Some(error);
            cx.notify();
        }
    }

    pub fn detector_supported(&self, id: LayerId, detector: super::DetectorKind) -> bool {
        self.input_queries().detector_supported(id, detector)
    }
    pub fn can_add_child(&self, kind: crate::layers::LayerKind, parent: LayerId) -> bool {
        self.input_queries().can_add_child(kind, parent)
    }
    pub fn set_beat_filter_group(
        &mut self,
        id: LayerId,
        group: super::BeatGroup,
        cx: &mut Context<Self>,
    ) {
        if id.kind() != crate::layers::LayerKind::BeatFilter {
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings {
                c.beat_group = group;
            }
        });
    }
    pub fn set_region_mode(
        &mut self,
        id: LayerId,
        mode: super::RegionMode,
        _window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        if id.kind() != crate::layers::LayerKind::Regions {
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings
                && c.region_mode != mode
            {
                c.exit = (2.0 * c.entry - c.exit).clamp(0.0, 100.0);
                c.region_mode = mode;
            }
        });
    }
    pub fn set_event_detector(
        &mut self,
        id: LayerId,
        detector: super::DetectorKind,
        cx: &mut Context<Self>,
    ) {
        if id.kind() != crate::layers::LayerKind::Events || !self.detector_supported(id, detector) {
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings {
                c.detector = detector;
            }
        });
    }
    pub fn set_event_direction(
        &mut self,
        id: LayerId,
        direction: super::Direction,
        cx: &mut Context<Self>,
    ) {
        if id.kind() != crate::layers::LayerKind::Events {
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings {
                c.direction = direction;
            }
        });
    }
    #[cfg(test)]
    pub fn curve_input(
        &self,
        id: LayerId,
    ) -> Result<crate::processing::inputs::curves::CurveSnapshot, String> {
        self.perf.borrow_mut().signal_snapshot_builds += 1;
        self.input_queries().curve_input(id)
    }

    pub fn cancel_curve_events(&mut self, id: LayerId, cx: &mut Context<Self>) {
        let discard_retained = matches!(
            id.kind(),
            crate::layers::LayerKind::Regions
                | crate::layers::LayerKind::BeatFilter
                | crate::layers::LayerKind::RegionFilter
        ) && self
            .layers
            .events_result(&id)
            .and_then(|s| s.output.as_ref())
            .is_some_and(|o| {
                self.detector_settings(id).ok() != Some(o.settings)
                    || (!matches!(o.source, super::EventSource::Curve { .. })
                        && !self
                            .layers
                            .record(id)
                            .and_then(|r| r.computation.origin.as_ref())
                            .is_some_and(|o| self.origin_inputs_current(id, o)))
            });
        self.reconcile_processing(id, crate::processing::graph::Change::Requested, cx);
        self.cancel_live_update(id);
        if let Some(job) = self.jobs.get_mut(&id) {
            job.cancel();
        }
        if let Some(state) = self.layers.events_result_mut(&id)
            && discard_retained
        {
            state.output = None;
        }
        self.reconcile_processing(
            id,
            crate::processing::graph::Change::Completed {
                published: false,
                queued: true,
            },
            cx,
        );
        self.discard_stale_event_selection();
        self.history_changed(cx);
    }
}
