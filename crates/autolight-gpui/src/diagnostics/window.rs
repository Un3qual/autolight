use super::{
    chart::{ChartId, TrendChart},
    process,
    snapshot::{Readings, Report, collect},
};
use crate::{app::workspace::Workspace, diagnostics::perf::Metrics};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonGroup, ButtonVariants},
};
use gpui_kit::{
    AnyWindowHandle, Context, FocusHandle, IntoElement, Render, TestSupportExt, WeakEntity, Window,
    div, prelude::*, px, rgb, rgba,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    time::{Duration, Instant},
};
pub struct DiagnosticsWindow {
    pub(super) charts: BTreeMap<ChartId, gpui_kit::Entity<TrendChart>>,
    pub(super) selected_processing: Option<(String, String, String)>,
    focus: FocusHandle,
    owner: WeakEntity<Workspace>,
    main: AnyWindowHandle,
    pub(super) metrics: Rc<RefCell<Metrics>>,
    tab: usize,
    pub(super) readings: Readings,
    pub(super) active: Vec<super::capture::ActiveJob>,
    process: process::Sampler,
    pub(super) fps: Option<f64>,
    #[cfg(feature = "profile")]
    profile_enabled: bool,
    audio_baseline: autolight_playback::Diagnostics,
    eq_seen: u64,
    export_status: Option<String>,
}
impl DiagnosticsWindow {
    pub fn new(
        owner: WeakEntity<Workspace>,
        main: AnyWindowHandle,
        metrics: Rc<RefCell<Metrics>>,
        audio_baseline: autolight_playback::Diagnostics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(feature = "profile")]
        let profile_enabled = metrics.borrow().enabled;
        metrics.borrow_mut().reset_frame_activity(main.window_id());
        metrics.borrow_mut().capture.start();
        #[cfg(feature = "profile")]
        gpui_kit::profiler::set_trace_enabled(true);
        crate::processing::eq::live::reset_diagnostic_max();
        crate::processing::eq::live::set_diagnostics(true);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let view = Self {
            charts: Default::default(),
            selected_processing: None,
            focus,
            owner,
            main,
            metrics,
            tab: 0,
            readings: Default::default(),
            active: Vec::new(),
            process: Default::default(),
            fps: None,
            #[cfg(feature = "profile")]
            profile_enabled,
            eq_seen: audio_baseline.eq_controls,
            audio_baseline,
            export_status: None,
        };
        let entity = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = entity.update(cx, |view, cx| {
                view.tick(cx);
                cx.notify();
            });
        });
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                if view
                    .update(cx, |v, cx| {
                        v.tick(cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_nanos(1_000_000_000 / 60))
                    .await;
                if view.update(cx, |v, cx| v.refresh_live_charts(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        view
    }
    fn refresh_live_charts(&mut self, cx: &mut Context<Self>) {
        if self.metrics.borrow().capture.paused {
            return;
        }
        self.metrics
            .borrow_mut()
            .collect_frames(self.main.window_id());
        let metrics = self.metrics.borrow();
        let now = Instant::now();
        for (key, chart) in &self.charts {
            let ChartId::Series(series) = key else {
                continue;
            };
            let Some(values) = metrics.capture.series.get(*series) else {
                continue;
            };
            let current = &chart.read(cx).motion.data;
            // Series only append and evict from the front; avoid copying unchanged data.
            if current.len() == values.len() && current.last() == values.back() {
                continue;
            }
            chart.update(cx, |v, cx| {
                if v.set_values(values.iter().cloned().collect(), now) {
                    cx.notify();
                }
            });
        }
    }
    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.metrics.borrow().capture.paused {
            self.metrics
                .borrow_mut()
                .collect_frames(self.main.window_id());
            let now = Instant::now();
            self.fps = self.metrics.borrow_mut().fps(now);
            if let Some(fps) = self.fps {
                self.metrics.borrow_mut().capture.sample("Main FPS", fps);
            }
            let reading = self.process.sample();
            if let Some(cpu) = reading.cpu_percent {
                self.metrics
                    .borrow_mut()
                    .capture
                    .sample("CPU % (one core = 100%)", cpu);
            }
            if let Some(bytes) = reading.resident_bytes {
                self.metrics
                    .borrow_mut()
                    .capture
                    .sample("Resident memory MiB", bytes as f64 / 1048576.0);
            }
            let data = self.owner.read_with(cx, |v, cx| collect(v, reading, cx));
            if let Ok(mut report) = data {
                let audio = &mut report.audio;
                if audio.eq_controls != self.eq_seen {
                    if let Some(us) = audio.eq_last_us {
                        self.metrics
                            .borrow_mut()
                            .capture
                            .sample("EQ control to DSP ms", us as f64 / 1000.0);
                    }
                    self.eq_seen = audio.eq_controls;
                }
                audio.stream_errors = audio
                    .stream_errors
                    .saturating_sub(self.audio_baseline.stream_errors);
                audio.capture_drops = audio
                    .capture_drops
                    .saturating_sub(self.audio_baseline.capture_drops);
                audio.eq_capture_drops = audio
                    .eq_capture_drops
                    .saturating_sub(self.audio_baseline.eq_capture_drops);
                audio.eq_controls = audio
                    .eq_controls
                    .saturating_sub(self.audio_baseline.eq_controls);
                if audio.eq_controls == 0 {
                    audio.eq_last_us = None;
                    audio.eq_max_us = None;
                }
                self.active = self.metrics.borrow().capture.active_jobs();
                self.readings = report;
            }
        }
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.metrics
            .borrow_mut()
            .reset_frame_activity(self.main.window_id());
        self.metrics.borrow_mut().capture.reset();
        self.process.reset();
        self.charts.clear();
        self.fps = None;
        self.audio_baseline = self
            .owner
            .read_with(cx, |v, _| v.playback.diagnostics())
            .unwrap_or_default();
        self.eq_seen = self.audio_baseline.eq_controls;
        crate::processing::eq::live::reset_diagnostic_max();
        self.active.clear();
        self.readings.audio = self.audio_baseline.clone();
        self.readings.audio.eq_controls = 0;
        self.readings.audio.eq_last_us = None;
        self.readings.audio.eq_max_us = None;
        self.readings.audio.stream_errors = 0;
        self.readings.audio.capture_drops = 0;
        self.readings.audio.eq_capture_drops = 0;
        self.readings.audio.last_error = None;
        self.tick(cx);
        cx.notify();
    }
    fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        self.metrics
            .borrow_mut()
            .reset_frame_activity(self.main.window_id());
        self.metrics.borrow_mut().capture.pause(paused);
        for chart in self.charts.values() {
            chart.update(cx, |v, cx| {
                v.motion.pause(paused, Instant::now());
                cx.notify();
            });
        }
        #[cfg(feature = "profile")]
        {
            gpui_kit::profiler::set_trace_enabled(self.profile_enabled || !paused);
        }
        crate::processing::eq::live::set_diagnostics(!paused);
        self.fps = None;
        self.process.reset();
        self.tick(cx);
        cx.notify();
    }
    fn report(&self) -> Report {
        Report::new(
            self.readings.clone(),
            self.metrics.borrow().capture.snapshot(),
        )
    }
    fn export(&mut self, cx: &mut Context<Self>) {
        self.tick(cx);
        let report = self.report();
        let directory = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let path = cx.prompt_for_new_path(&directory, Some("autolight-performance.json"));
        cx.spawn(async move |view, cx| {
            let selected = path.await;
            let Ok(Ok(Some(path))) = selected else {
                return;
            };
            let work = cx.background_executor().spawn(async move {
                serde_json::to_vec_pretty(&report)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
            });
            let result = work.await;
            let _ = view.update(cx, |v, cx| {
                v.export_status = Some(match result {
                    Ok(()) => "Report exported".into(),
                    Err(e) => format!("Export failed: {e}"),
                });
                cx.notify();
            });
        })
        .detach();
    }
}
impl Drop for DiagnosticsWindow {
    fn drop(&mut self) {
        if let Ok(mut metrics) = self.metrics.try_borrow_mut() {
            metrics.capture.enabled = false;
            metrics.capture.reset();
        }
        crate::processing::eq::live::set_diagnostics(false);
        #[cfg(feature = "profile")]
        gpui_kit::profiler::set_trace_enabled(self.profile_enabled);
    }
}
impl Render for DiagnosticsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paused = self.metrics.borrow().capture.paused;
        div()
            .id("performance-window")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgba(0x17171dee))
            .text_color(rgb(0xe4e4e9))
            .text_size(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(4.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(rgba(0xffffff12))
                    .child(
                        ButtonGroup::new("performance-tabs")
                            .secondary()
                            .small()
                            .compact()
                            .children(
                                ["Overview", "Processing", "Audio", "Diagnostics"]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(tab, name)| {
                                        Button::new(format!("performance-tab-{tab}"))
                                            .ghost()
                                            .small()
                                            .label(name)
                                            .selected(self.tab == tab)
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                v.tab = tab;
                                                cx.notify();
                                            }))
                                    }),
                            ),
                    )
                    .child(
                        Button::new("performance-pause")
                            .secondary()
                            .small()
                            .icon(if paused {
                                IconName::Play
                            } else {
                                IconName::Pause
                            })
                            .accessibility_label(if paused {
                                "Resume capture"
                            } else {
                                "Pause capture"
                            })
                            .tooltip(if paused {
                                "Resume capture"
                            } else {
                                "Pause capture"
                            })
                            .on_click(cx.listener(|v, _, _, cx| {
                                let paused = !v.metrics.borrow().capture.paused;
                                v.set_paused(paused, cx);
                            })),
                    )
                    .child(
                        Button::new("performance-reset")
                            .ghost()
                            .small()
                            .icon(IconName::RotateCcw)
                            .accessibility_label("Reset")
                            .tooltip("Reset capture")
                            .on_click(cx.listener(|v, _, _, cx| v.reset(cx))),
                    )
                    .child(
                        Button::new("performance-export")
                            .ghost()
                            .small()
                            .icon(IconName::Download)
                            .accessibility_label("Export report")
                            .tooltip("Export JSON report")
                            .on_click(cx.listener(|v, _, _, cx| v.export(cx))),
                    ),
            )
            .child(
                div()
                    .id("performance-content")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .p(px(12.0))
                    .child(match self.tab {
                        0 => self.overview(cx),
                        1 => self.processing(cx),
                        2 => self.audio(cx),
                        _ => self.diagnostics(cx),
                    }),
            )
            .when_some(self.export_status.clone(), |el, status| {
                el.child(small(status))
            })
            .on_action(
                cx.listener(|v, _: &super::workspace::OpenDiagnostics, w, cx| {
                    let _ = v.owner.update(cx, |v, cx| v.open_diagnostics(w, cx));
                }),
            )
    }
}
fn small(text: impl Into<gpui_kit::SharedString>) -> impl IntoElement {
    div()
        .text_size(px(11.0))
        .text_color(rgb(0x9a9aa6))
        .child(text.into())
}

#[cfg(test)]
#[path = "../tests/diagnostics/diagnostics_ui.rs"]
mod tests;
