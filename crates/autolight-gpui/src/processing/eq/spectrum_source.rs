use super::{dsp::CompiledEq, settings::EqSettings, spectrum::Settings, spectrum_display::Pair};
use crate::{app::workspace::Workspace, layers::LayerId, processing::inputs::audio::SourceKey};
use autolight_audio::{eq::spectrum_source::SourceAnalyzer, source::WaveformSource};
use gpui_kit::Context;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    layer: LayerId,
    input: SourceKey,
    seek: u64,
    settings: EqSettings,
    display: Settings,
}
impl Stamp {
    fn same_input(&self, other: &Self) -> bool {
        (self.layer, self.input, self.seek) == (other.layer, other.input, other.seek)
    }
}
#[derive(Clone)]
struct Request {
    requested: Instant,
    stamp: Stamp,
    source: Arc<WaveformSource>,
    seconds: f64,
    playing: bool,
}
struct Worker {
    layer: LayerId,
    input: SourceKey,
    settings: EqSettings,
    plan: CompiledEq,
    analyzer: SourceAnalyzer,
}
#[derive(Default)]
pub(crate) struct State {
    request: Option<Request>,
    reading: Option<(Stamp, Pair)>,
    failed: Option<Stamp>,
    running: bool,
    timed_target: Option<Stamp>,
    #[cfg(test)]
    pub(crate) gate: Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>,
}
impl Request {
    fn read(self, worker: Option<Worker>, elapsed: Duration) -> Result<(Worker, Pair), String> {
        let stamp = self.stamp;
        let mut current = if let Some(mut worker) =
            worker.filter(|w| w.layer == stamp.layer && w.input == stamp.input)
        {
            if worker.settings != stamp.settings {
                worker.plan = stamp.settings.compile(self.source.sample_rate)?;
                worker.settings = stamp.settings;
            }
            worker
        } else {
            let plan = stamp.settings.compile(self.source.sample_rate)?;
            Worker {
                layer: stamp.layer,
                input: stamp.input,
                settings: stamp.settings,
                analyzer: SourceAnalyzer::new(self.source, &plan)?,
                plan,
            }
        };
        let pair = current.analyzer.read_at(
            self.seconds,
            stamp.seek,
            &current.plan,
            stamp.display,
            elapsed,
        )?;
        Ok((current, pair))
    }
}

impl State {
    fn set_request(&mut self, mut request: Option<Request>) {
        if let Some(next) = &mut request {
            if let Some(previous) = &self.request
                && next.stamp == previous.stamp
            {
                next.requested = previous.requested;
            }
            if self
                .reading
                .as_ref()
                .is_some_and(|(old, _)| !old.same_input(&next.stamp))
            {
                self.reading = None;
            }
        } else {
            self.reading = None;
        }
        self.request = request;
    }

    fn needs_worker(&self) -> bool {
        let Some(request) = &self.request else {
            return false;
        };
        if self.running || self.failed.as_ref() == Some(&request.stamp) {
            return false;
        }
        // During pause, keep ticking only until both traces have faded.
        request.playing
            || self
                .reading
                .as_ref()
                .is_some_and(|(_, (a, b))| a.is_some() || b.is_some())
    }
}

impl Workspace {
    pub(crate) fn eq_spectrum_pair(&self, id: LayerId, cx: &gpui_kit::App) -> Pair {
        if self.live_eq.is_some_and(|(layer, _, _)| layer == id) {
            self.output_monitor
                .read(cx)
                .eq_spectra(self.eq_band_audition.is_some_and(|(layer, _)| layer == id))
        } else {
            self.eq_spectrum_source
                .reading
                .as_ref()
                .filter(|(stamp, _)| {
                    stamp.layer == id
                        && stamp.seek == self.playback.desired().seek_revision
                        && self
                            .analysis_source_ref(id)
                            .is_ok_and(|(_, audio)| audio.key == stamp.input)
                })
                .map_or((None, None), |(_, pair)| pair.clone())
        }
    }
    fn eq_spectrum_request(&self) -> Option<Request> {
        let id = self.layers.selected;
        if !self.inspector_open
            || id.kind() != crate::layers::LayerKind::FrequencyFilter
            || self.import.loading
            || self.live_eq.is_some_and(|(layer, _, _)| layer == id)
        {
            return None;
        }
        let (_, audio) = self.analysis_source_ref(id).ok()?;
        let desired = self.playback.desired();
        Some(Request {
            requested: Instant::now(),
            stamp: Stamp {
                layer: id,
                input: audio.key,
                seek: desired.seek_revision,
                settings: self.layers.eq(id)?.clone(),
                display: self
                    .layers
                    .appearance(id)
                    .map_or_else(Settings::default, |a| a.spectrum),
            },
            source: audio.source.clone(),
            playing: desired.playing,
            seconds: if self.audio.source_revision == desired.source_revision
                && self.audio.seek_revision == desired.seek_revision
            {
                self.audio.seconds
            } else {
                desired.seconds
            },
        })
    }

    pub(crate) fn sync_eq_spectrum_source(&mut self, cx: &mut Context<Self>) {
        self.eq_spectrum_source
            .set_request(self.eq_spectrum_request());
        if !self.eq_spectrum_source.needs_worker() {
            return;
        }
        self.eq_spectrum_source.running = true;
        cx.spawn(async move |view, cx| {
            let mut worker: Option<Worker> = None;
            let cadence = Duration::from_nanos(1_000_000_000 / 60);
            let mut previous = Instant::now();
            loop {
                let request = view
                    .update(cx, |v, _| v.eq_spectrum_source.request.clone())
                    .ok()
                    .flatten();
                let Some(request) = request else {
                    break;
                };
                let started = Instant::now();
                let elapsed = previous.elapsed();
                previous = started;
                if !request.playing {
                    let fading = view
                        .update(cx, |v, cx| {
                            if let Some((stamp, pair)) = &mut v.eq_spectrum_source.reading
                                && stamp.same_input(&request.stamp)
                            {
                                pair.0 =
                                    pair.0.as_ref().and_then(|s| s.faded(cadence.as_secs_f32()));
                                pair.1 =
                                    pair.1.as_ref().and_then(|s| s.faded(cadence.as_secs_f32()));
                                cx.notify();
                                pair.0.is_some() || pair.1.is_some()
                            } else {
                                false
                            }
                        })
                        .unwrap_or(false);
                    if !fading {
                        break;
                    }
                    cx.background_executor()
                        .timer(cadence.saturating_sub(started.elapsed()))
                        .await;
                    continue;
                }
                let stamp = request.stamp.clone();
                let requested = request.requested;
                #[cfg(test)]
                let gate = view
                    .update(cx, |v, _| v.eq_spectrum_source.gate.take())
                    .ok()
                    .flatten();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        #[cfg(test)]
                        if let Some(gate) = gate {
                            gate.await;
                        }
                        request.read(worker, elapsed)
                    })
                    .await;
                let (next, pair) = match result {
                    Ok(result) => result,
                    Err(_) => {
                        let _ = view.update(cx, |v, cx| {
                            if v.eq_spectrum_source
                                .request
                                .as_ref()
                                .is_some_and(|r| r.stamp == stamp)
                            {
                                v.eq_spectrum_source.failed = Some(stamp.clone());
                                v.eq_spectrum_source.reading = None;
                                cx.notify();
                            }
                        });
                        break;
                    }
                };
                worker = Some(next);
                let _ = view.update(cx, |v, cx| {
                    // Keep the stream moving while its next EQ/display target is queued.
                    // Source or seek changes still invalidate the completed frame.
                    if let Some(target) = &v.eq_spectrum_source.request
                        && target.playing
                        && target.stamp.same_input(&stamp)
                    {
                        let mut metrics = v.perf.borrow_mut();
                        if metrics.capture.enabled && !metrics.capture.paused {
                            let elapsed = metrics.capture.elapsed_in_epoch(started);
                            metrics.capture.sample(
                                "Spectrum preview work + queue ms",
                                elapsed.as_secs_f64() * 1000.0,
                            );
                            if target.stamp == stamp
                                && v.eq_spectrum_source.timed_target.as_ref() != Some(&stamp)
                            {
                                let elapsed = metrics.capture.elapsed_in_epoch(requested);
                                metrics.capture.sample(
                                    "EQ edit to preview publication ms",
                                    elapsed.as_secs_f64() * 1000.0,
                                );
                                v.eq_spectrum_source.timed_target = Some(stamp.clone());
                            }
                        }
                        v.eq_spectrum_source.reading = Some((stamp, pair));
                        v.eq_spectrum_source.failed = None;
                        cx.notify();
                    }
                });
                cx.background_executor()
                    .timer(cadence.saturating_sub(started.elapsed()))
                    .await;
            }
            let _ = view.update(cx, |v, _| v.eq_spectrum_source.running = false);
        })
        .detach();
    }
}
