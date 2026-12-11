use super::{Basis, Dispatch, EqSubmission, Intent, Request, Submission};
use crate::processing::jobs::state::{Reuse, Revision};
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::{DetectorSettings, EventSource},
};
use gpui_kit::Context;
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

impl Workspace {
    pub(crate) fn enqueue_eq(
        &mut self,
        id: LayerId,
        input: Result<crate::processing::inputs::audio::InputSnapshot, String>,
        settings: &crate::processing::eq::settings::EqSettings,
        flush: bool,
        cx: &mut Context<Self>,
    ) -> Result<EqSubmission, String> {
        self.job(id).ok_or("Missing filter state")?;
        let requested_at = {
            let metrics = self.perf.borrow();
            (metrics.capture.enabled && !metrics.capture.paused).then(std::time::Instant::now)
        };
        let request = input.map(|input| Request {
            origin: None,
            input,
            diagnostic: None,
            basis: Basis::Eq {
                settings: settings.clone(),
                requested_at,
            },
        });
        if self.layers.eq(id) == Some(settings)
            && request.as_ref().is_ok_and(|request| {
                self.reuse_live_request(id, request, Dispatch::from_flush(flush), cx)
            })
        {
            return Ok(EqSubmission::Reused);
        }
        let (request, error) = match request {
            Ok(request) => (Some(request), None),
            Err(error) => (None, Some(error)),
        };
        self.enqueue_live(id, request, Dispatch::from_flush(flush), cx);
        self.job_mut(id).unwrap().message = error;
        Ok(EqSubmission::ApplyEdit)
    }

    pub fn request_event_filter(
        &mut self,
        id: LayerId,
        settings: crate::processing::event_detection::BeatFilterSettings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if id.kind() != LayerKind::BeatFilter {
            return Err("This layer is not a Beat Filter".into());
        }
        if self.detector_settings(id).ok() != Some(DetectorSettings::BeatFilter(settings)) {
            self.layers.edit_settings(id, |draft| {
                if let crate::document::settings::Settings::Detector(config) = draft {
                    *config = crate::processing::event_detection::Config::new(
                        DetectorSettings::BeatFilter(settings),
                    );
                }
            });
        }
        self.request_live_update(id, Dispatch::Flush, Submission::ExplicitAnalysis, cx)
    }
    #[cfg(test)]
    fn curve_preparation(
        &self,
        id: LayerId,
        curve: &Arc<autolight_analysis::signal_curve::SignalCurve>,
        settings: DetectorSettings,
    ) -> Option<Arc<crate::processing::event_detection::Prepared>> {
        self.jobs.preparation(id, curve, settings)
    }

    pub(crate) fn live_settings_error(&self, id: LayerId) -> Option<String> {
        self.jobs.get(&id)?;
        self.live_demand(id).err()
    }

    fn live_request(&self, id: LayerId) -> Result<Option<Request>, String> {
        let Some(demand) = self.live_demand(id)? else {
            return Ok(None);
        };
        #[cfg(test)]
        {
            self.perf.borrow_mut().signal_snapshot_builds += demand.snapshot_count();
        }
        let (input, basis) = demand.capture(&self.jobs, id);
        Ok(Some(Request {
            origin: Some(self.input_queries().origin_for_input(id, &input)?),
            input,
            basis,
            diagnostic: None,
        }))
    }
    /// The layer job owns its worker token, including queued work awaiting completion.
    pub(crate) fn analysis_token(&self, id: LayerId) -> Option<&Arc<AtomicBool>> {
        self.job(id)?.token()
    }

    pub(crate) fn cancel_all_live_updates(&mut self) -> Vec<crate::diagnostics::capture::Span> {
        self.jobs.retire_live()
    }

    pub(crate) fn capture_analysis_intent(&mut self, id: LayerId) {
        let intent = if id.is_energy() {
            self.energy_config(id).map(Intent::Energy)
        } else if id.is_event_processor() {
            self.detector_settings(id).map(Intent::Events)
        } else if id.kind().is_descriptor() {
            self.descriptor_settings(id).map(Intent::Descriptor)
        } else {
            return;
        };
        self.jobs
            .capture_intent(id, intent.unwrap_or(Intent::Invalid));
    }
    pub fn live_running(&self, id: LayerId) -> bool {
        self.jobs.live_running(id)
    }
    pub fn full_scan_running(&self, id: LayerId) -> bool {
        self.jobs.full_scan_running(id)
    }
    pub(crate) fn refresh_live_after_scan(
        &mut self,
        id: LayerId,
        published: bool,
        cx: &mut Context<Self>,
    ) {
        // A full scan restores reuse only when no newer request is waiting.
        self.jobs.scan_finished(id, published);
        let pending = self.jobs.get(&id).and_then(|s| s.queue().pending.as_ref());
        if let Some(pending) = pending {
            if self.input_is_current(id, &pending.input) {
                let _ = self.queue_live_update(id, true, cx);
            } else {
                self.cancel_live_update(id);
            }
        } else {
            self.start_queued(id, cx);
        }
    }
    pub fn queue_live_update(
        &mut self,
        id: LayerId,
        flush: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.request_live_update(id, Dispatch::from_flush(flush), Submission::LiveEdit, cx)
    }
    fn request_live_update(
        &mut self,
        id: LayerId,
        dispatch: Dispatch,
        submission: Submission,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.history.changed();
        if self.import.loading {
            return Ok(());
        }
        self.layers.constrain_settings(id);
        self.reconfigure_numeric_controls(id, cx);
        self.capture_analysis_intent(id);
        let request = match self.live_request(id) {
            Ok(r) => r,
            Err(error) => {
                self.reconcile_processing(id, crate::processing::graph::Change::Requested, cx);
                if submission == Submission::ExplicitAnalysis && id.is_curve_event() {
                    return Err(error);
                }
                self.jobs.ensure(id);
                self.cancel_live_update(id);
                if id.kind().is_event_filter()
                    && let Some(s) = self.layers.events_result_mut(&id)
                {
                    s.output = None;
                }
                self.live_error(id, Some(error.clone()));
                cx.notify();
                return Err(error);
            }
        };
        if submission == Submission::LiveEdit
            && request
                .as_ref()
                .is_some_and(|request| self.reuse_live_request(id, request, dispatch, cx))
        {
            self.live_error(id, None);
            return Ok(());
        }
        self.enqueue_live(id, request, dispatch, cx);
        self.live_error(id, None);
        Ok(())
    }
    pub fn request_curve_events(
        &mut self,
        id: LayerId,
        settings: DetectorSettings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let settings = settings.validate()?;
        if !id.is_curve_event() || !self.detector_supported(id, settings.kind()) {
            return Err("Detector is incompatible with this layer".into());
        }
        if self.detector_settings(id).ok() != Some(settings) {
            self.layers.edit_settings(id, |draft| {
                if let crate::document::settings::Settings::Detector(config) = draft {
                    *config = crate::processing::event_detection::Config::new(settings);
                }
            });
        }
        self.request_live_update(id, Dispatch::Flush, Submission::ExplicitAnalysis, cx)
    }
    // Only slider/selection updates deduplicate; explicit analysis requests still derive.
    fn reuse_live_request(
        &mut self,
        id: LayerId,
        request: &Request,
        dispatch: Dispatch,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.jobs.reuse(id, request, dispatch) {
            Reuse::Pending => {
                if dispatch == Dispatch::Flush {
                    self.start_queued(id, cx);
                }
                true
            }
            Reuse::Active => true,
            Reuse::Submit => false,
            Reuse::CheckApplied => {
                !self.full_scan_running(id) && request.matches_applied(&self.input_queries(), id)
            }
        }
    }

    fn enqueue_live(
        &mut self,
        id: LayerId,
        mut request: Option<Request>,
        dispatch: Dispatch,
        cx: &mut Context<Self>,
    ) {
        if id.kind() != LayerKind::FrequencyFilter {
            if !self.full_scan_running(id)
                && let Some(job) = self.job_mut(id)
            {
                job.clear_progress();
            }
            self.reconcile_processing(id, crate::processing::graph::Change::Requested, cx);
            if self
                .layers
                .event
                .as_ref()
                .is_some_and(|selection| selection.layer == id)
            {
                self.layers.event = None;
            }
            if self
                .event_drag
                .as_ref()
                .is_some_and(|drag| drag.layer == id)
            {
                self.cancel_event_drag();
            }
            if let Some(request) = &mut request {
                request.diagnostic = self.diagnostic_span(
                    id,
                    id.kind().title(),
                    "Cached inputs",
                    || match &request.basis {
                        Basis::Events {
                            source: EventSource::RegionFiltered { regions, .. },
                            settings,
                            ..
                        } => format!(
                            "{settings:?} · Regions {}",
                            self.layers.name(regions.input.layer)
                        ),
                        Basis::Events { settings, .. } => settings.description(),
                        Basis::Curve(request) => request.description(),
                        Basis::Eq { settings, .. } => format!("{settings:?}"),
                        Basis::Sections { settings, .. } => format!("{settings:?}"),
                    },
                    Some(request.input.audio.source.duration_seconds()),
                );
            }
        }
        let enqueued = self.jobs.enqueue(id, request, dispatch);
        self.finish_diagnostic(
            enqueued.cancelled,
            crate::processing::jobs::Outcome::Cancelled,
        );
        if dispatch == Dispatch::Flush {
            self.start_queued(id, cx);
        } else if let Some(epoch) = enqueued.wakeup {
            cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let _ = view.update(cx, |v, cx| {
                    if v.jobs.wake(id, epoch) {
                        v.start_queued(id, cx);
                    }
                });
            })
            .detach();
        }
        if id.kind() != LayerKind::FrequencyFilter {
            cx.notify();
        }
    }
    pub(crate) fn start_queued(&mut self, id: LayerId, cx: &mut Context<Self>) {
        if self.import.loading || self.analysis_token(id).is_some() {
            return;
        }
        let Some(queued) = self.jobs.take_ready(id) else {
            return;
        };
        let mut request = queued.request;
        let revision = queued.revision;
        let origin = match request
            .origin
            .as_ref()
            .map_or_else(|| self.computation_origin(id), |origin| Ok(origin.clone()))
        {
            Ok(origin) => origin,
            Err(error) => {
                self.job_mut(id).unwrap().message = Some(error);
                return;
            }
        };
        if let Basis::Eq {
            settings,
            requested_at,
        } = &request.basis
        {
            request.diagnostic = self.diagnostic_span(
                id,
                "EQ render",
                "Full",
                || format!("{settings:?}"),
                Some(request.input.audio.source.duration_seconds()),
            );
            if let (Some(span), Some(requested)) = (&mut request.diagnostic, requested_at) {
                self.perf
                    .borrow_mut()
                    .capture
                    .include_queue_wait(span, *requested);
            }
        }
        let request = Arc::new(request);
        let Some(token) = self
            .jobs
            .begin_queued(id, request.clone(), origin, self.import.revision)
        else {
            return;
        };
        let captured = request.clone();
        let cancel = token.clone();
        let progress = self.begin_progress(
            id,
            id.is_event_processor() || id.kind() == LayerKind::FrequencyFilter,
            cx,
        );
        #[cfg(test)]
        let gate = if id.kind() == LayerKind::FrequencyFilter {
            self.job_mut(id).unwrap().gate.take()
        } else {
            self.jobs.gate.take()
        };
        let mut run =
            crate::processing::jobs::Run::new(id, token.clone(), request.diagnostic.clone());
        run.queued = true;
        #[cfg(test)]
        let run = crate::processing::jobs::Run { gate, ..run };
        self.run_processing(
            run,
            move || request.derive(&cancel, &progress),
            move |v, result, _, _, cx| v.finish_queued(id, revision, captured, &token, result, cx),
            cx,
        );
    }
    pub(super) fn finish_queued(
        &mut self,
        id: LayerId,
        revision: Revision,
        captured: Arc<Request>,
        token: &Arc<AtomicBool>,
        result: super::Output,
        cx: &mut Context<Self>,
    ) -> crate::diagnostics::capture::Outcome {
        let Some(completion) = self.check_completion(id, &captured.input, token) else {
            return crate::diagnostics::capture::Outcome::Discarded;
        };
        let latest = completion.inputs_current()
            && self.jobs.queued_current(id, revision, token)
            && captured.basis.is_current(&self.input_queries(), id);
        if !latest {
            token.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let outcome = super::publication::finish(result, self, id, completion, latest, cx);
        cx.notify();
        if !latest {
            crate::diagnostics::capture::Outcome::Discarded
        } else {
            outcome
        }
    }
    pub fn cancel_live_update(&mut self, id: LayerId) {
        let span = self.jobs.cancel_live(id);
        self.finish_diagnostic(span, crate::processing::jobs::Outcome::Cancelled);
    }

    fn live_error(&mut self, id: LayerId, error: Option<String>) {
        if let Some(e) = self.numeric_controls_mut(id) {
            e.error = error;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/processing/live_analysis/lookup.rs"]
mod lookup_tests;
