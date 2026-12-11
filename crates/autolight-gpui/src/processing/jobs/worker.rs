use super::*;
use crate::diagnostics::capture::Span;
use gpui_kit::{AnyWindowHandle, AppContext, Context, Window};
use std::time::Duration;

pub(crate) struct Run {
    pub id: LayerId,
    pub token: Arc<AtomicBool>,
    pub diagnostic: Option<Span>,
    pub queued: bool,
    pub window: Option<AnyWindowHandle>,
    #[cfg(test)]
    pub gate: Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>,
}
impl Run {
    pub fn new(id: LayerId, token: Arc<AtomicBool>, diagnostic: Option<Span>) -> Self {
        Self {
            id,
            token,
            diagnostic,
            queued: false,
            window: None,
            #[cfg(test)]
            gate: None,
        }
    }
}
impl Workspace {
    /// Shared worker execution and UI-thread completion for every processing policy.
    pub(crate) fn run_processing<T: Send + Sync + 'static>(
        &mut self,
        run: Run,
        work: impl FnOnce() -> T + Send + 'static,
        complete: impl FnOnce(
            &mut Self,
            T,
            Duration,
            Option<&mut Window>,
            &mut Context<Self>,
        ) -> Outcome
        + 'static,
        cx: &mut Context<Self>,
    ) {
        #[cfg(test)]
        let mut run = run;
        let measured = run.diagnostic.clone();
        #[cfg(test)]
        let gate = run.gate.take();
        let execute = move || Span::measure_timed(measured.as_ref(), work);
        // Gated UI tests use GPUI's deterministic scheduler; cpu_task has a real-pool test.
        #[cfg(test)]
        let task = cx.background_executor().spawn(async move {
            if let Some(gate) = gate {
                gate.await;
            }
            execute()
        });
        // Keep curve scans/audio renders off GPUI's pool, with bounded CPU concurrency.
        // Model admission can block; preserve its executor rather than occupying CPU workers.
        #[cfg(not(test))]
        let task = if (run.queued && !run.id.kind().is_audio())
            || matches!(
                run.id.kind(),
                crate::layers::LayerKind::Beats
                    | crate::layers::LayerKind::Downbeats
                    | crate::layers::LayerKind::Sections
            ) {
            futures::future::Either::Left(cx.background_executor().spawn(async move { execute() }))
        } else {
            futures::future::Either::Right(cpu_task(execute))
        };
        self.finish_processing(run, task, complete, cx);
    }
    pub(crate) fn finish_processing<T: 'static>(
        &mut self,
        run: Run,
        task: impl std::future::Future<Output = (T, Duration)> + 'static,
        complete: impl FnOnce(
            &mut Self,
            T,
            Duration,
            Option<&mut Window>,
            &mut Context<Self>,
        ) -> Outcome
        + 'static,
        cx: &mut Context<Self>,
    ) {
        if !run.queued {
            self.reconcile_processing(run.id, crate::processing::graph::Change::Requested, cx);
        }
        let epoch = self.jobs.epoch();
        cx.spawn(async move |view, cx| {
            let (result, elapsed) = task.await;
            let finish = |v: &mut Self, window: Option<&mut Window>, cx: &mut Context<Self>| {
                if !v.job(run.id).is_some_and(|job| job.owns(&run.token)) {
                    v.finish_diagnostic(run.diagnostic, Outcome::Discarded);
                    return;
                }
                let outcome = complete(v, result, elapsed, window, cx);
                if (run.queued
                    && (v.jobs.epoch() == epoch
                        || run.id.kind() == crate::layers::LayerKind::FrequencyFilter))
                    || (!run.queued && !run.id.kind().is_audio() && outcome != Outcome::Discarded)
                {
                    v.reconcile_processing(
                        run.id,
                        crate::processing::graph::Change::Completed {
                            published: outcome == Outcome::Published,
                            queued: run.queued,
                        },
                        cx,
                    );
                }
                v.finish_diagnostic(run.diagnostic, outcome);
            };
            if let Some(window) = run.window {
                let _ = cx.update_window(window, |_, window, cx| {
                    let _ = view.update(cx, |v, cx| finish(v, Some(window), cx));
                });
            } else {
                let _ = view.update(cx, |v, cx| finish(v, None, cx));
            }
        })
        .detach();
    }
}

/// Rayon bounds CPU workers; the foreground awaits their reply and retains panic propagation.
async fn cpu_task<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, receive) = futures::channel::oneshot::channel();
    rayon::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let _ = send.send(result);
    });
    match receive.await.expect("CPU worker dropped its reply") {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

#[cfg(test)]
#[path = "../../tests/processing/cpu_worker.rs"]
mod cpu_worker_tests;
