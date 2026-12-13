use autolight_playback::{
    Playback,
    audio_monitor::{Ballistics, EqReading, POINTS, Reading},
};
use gpui_kit::{
    Bounds, Context, IntoElement, PathBuilder, Render, TestSupportExt, Window, canvas, div, fill,
    point, prelude::*, px, relative, rgb, rgba, size,
};
use std::time::{Duration, Instant};

pub struct OutputMonitor {
    pub metrics: Option<std::rc::Rc<std::cell::RefCell<crate::diagnostics::perf::Metrics>>>,
    eq_reading: EqReading,
    last_transport: (u64, u64),
    last_audition: bool,
    fading: bool,
    fade_generation: u64,
    reading: Reading,
    meter: Ballistics,
    updated: Instant,
}
impl Default for OutputMonitor {
    fn default() -> Self {
        Self {
            metrics: None,
            eq_reading: EqReading::default(),
            last_transport: (0, 0),
            last_audition: false,
            fading: false,
            fade_generation: 0,
            reading: Reading::default(),
            meter: Ballistics::default(),
            updated: Instant::now(),
        }
    }
}
impl OutputMonitor {
    pub fn eq_spectra(
        &self,
        audition: bool,
    ) -> (
        Option<std::sync::Arc<crate::processing::eq::spectrum::SpectrumReading>>,
        Option<std::sync::Arc<crate::processing::eq::spectrum::SpectrumReading>>,
    ) {
        if audition != self.last_audition {
            return (None, None);
        }
        (
            self.eq_reading.pre_spectrum.clone(),
            self.eq_reading.spectrum.clone(),
        )
    }
    pub fn level(&self) -> f32 {
        if self.reading.active {
            self.reading.rms.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
    pub fn poll(&mut self, playback: &Playback, force: bool, cx: &mut Context<Self>) {
        let elapsed = self.updated.elapsed();
        if !force && elapsed < Duration::from_millis(16) {
            return;
        }
        self.updated = Instant::now();
        let started = self
            .metrics
            .as_ref()
            .filter(|m| m.borrow().capture.enabled && !m.borrow().capture.paused)
            .map(|_| Instant::now());
        let reading = playback.output_reading();
        let eq_reading = playback.eq_reading();
        if let (Some(started), Some(metrics)) = (started, &self.metrics) {
            metrics.borrow_mut().capture.sample(
                "Live output monitor read ms",
                started.elapsed().as_secs_f64() * 1000.0,
            );
        }
        let desired = playback.desired();
        let transport = (desired.source_revision, desired.seek_revision);
        if transport != self.last_transport {
            self.eq_reading = EqReading::default();
            self.fading = false;
            self.fade_generation = self.fade_generation.wrapping_add(1);
            self.last_transport = transport;
        }
        let audition = playback.eq_audition_active();
        if audition != self.last_audition {
            self.eq_reading = EqReading::default();
            self.last_audition = audition;
        }
        let eq_changed = eq_reading != self.eq_reading;
        if eq_reading.active {
            self.eq_reading = eq_reading;
        }
        if reading.active {
            self.fading = false;
            self.fade_generation = self.fade_generation.wrapping_add(1);
        } else if (self.eq_reading.spectrum.is_some() || self.eq_reading.pre_spectrum.is_some())
            && !self.fading
        {
            self.fading = true;
            self.fade_generation = self.fade_generation.wrapping_add(1);
            let generation = self.fade_generation;
            cx.spawn(async move |monitor, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                    let running = monitor.update(cx, |v, cx| {
                        if !v.fading || v.fade_generation != generation {
                            return false;
                        }
                        v.eq_reading.spectrum =
                            v.eq_reading.spectrum.as_ref().and_then(|s| s.faded(0.016));
                        v.eq_reading.pre_spectrum = v
                            .eq_reading
                            .pre_spectrum
                            .as_ref()
                            .and_then(|s| s.faded(0.016));
                        v.fading =
                            v.eq_reading.spectrum.is_some() || v.eq_reading.pre_spectrum.is_some();
                        cx.notify();
                        v.fading
                    });
                    if !matches!(running, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }

        let previous = (self.meter.level_db, self.meter.peak_db);
        if !reading.active || reading.generation != self.reading.generation {
            self.meter = Ballistics::default();
        }
        if reading.active {
            self.meter
                .advance(reading.rms, reading.peak, elapsed.as_secs_f32());
        }
        if eq_changed
            || reading != self.reading
            || previous != (self.meter.level_db, self.meter.peak_db)
        {
            self.reading = reading;
            cx.notify();
        }
    }
}
impl Render for OutputMonitor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let scope = self.reading.scope;
        let active = self.reading.active;
        let level = (self.meter.level_db + 60.0) / 60.0;
        let peak = (self.meter.peak_db + 60.0) / 60.0;
        let peak_color = rgb(if self.meter.peak_db > -1.0 {
            0xff4b4b
        } else if self.meter.peak_db > -6.0 {
            0xffca38
        } else {
            0xd9ddd9
        });
        let label = if active && self.meter.peak_db > -59.9 {
            format!("{:>5.1} dBFS", self.meter.peak_db)
        } else {
            format!("{:>5} dBFS", "−∞")
        };
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .flex_shrink_0()
            .child(
                div()
                    .id("output-scope")
                    .w(px(128.0))
                    .h(px(32.0))
                    .relative()
                    .rounded(px(5.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgba(0xffffff0c))
                    .bg(rgba(0x00000022))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                for fraction in [0.25, 0.5, 0.75] {
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(
                                                bounds.origin.x + bounds.size.width * fraction,
                                                bounds.origin.y,
                                            ),
                                            size(px(1.0), bounds.size.height),
                                        ),
                                        rgba(0xffffff06),
                                    ));
                                }
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            bounds.origin.x,
                                            bounds.origin.y + bounds.size.height / 2.0,
                                        ),
                                        size(bounds.size.width, px(1.0)),
                                    ),
                                    rgba(0xffffff0d),
                                ));
                                for channel in (0..if active { 2 } else { 1 }).rev() {
                                    let mut path = PathBuilder::stroke(px(1.0));
                                    for (i, frame) in scope.iter().enumerate() {
                                        let p = point(
                                            bounds.origin.x
                                                + bounds.size.width
                                                    * (i as f32 / (POINTS - 1) as f32),
                                            bounds.origin.y + bounds.size.height / 2.0
                                                - (bounds.size.height / 2.0 - px(3.0))
                                                    * frame[channel].clamp(-1.0, 1.0),
                                        );
                                        if i == 0 {
                                            path.move_to(p);
                                        } else {
                                            path.line_to(p);
                                        }
                                    }
                                    if let Ok(path) = path.build() {
                                        window.paint_path(
                                            path,
                                            if !active {
                                                rgb(0x62666a)
                                            } else if channel == 0 {
                                                rgb(0xc4d8cd)
                                            } else {
                                                rgb(0x8e9699)
                                            },
                                        );
                                    }
                                }
                            },
                        )
                        .size_full(),
                    )
                    .test_support(),
            )
            .child(
                div()
                    .id("output-meter")
                    .w(px(112.0))
                    .h(px(32.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(11.0))
                            .line_height(px(12.0))
                            .text_color(rgb(0x999da0))
                            .child("Peak")
                            .child(
                                div()
                                    .id("output-meter-readout")
                                    .w(px(76.0))
                                    .flex_shrink_0()
                                    .font_family(".AppleSystemUIFontMonospaced")
                                    .text_right()
                                    .child(label)
                                    .test_support(),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(7.0))
                            .flex_shrink_0()
                            .children(
                                [
                                    (0.0_f32, 0.8_f32, 0x41ed78),
                                    (0.8, 0.95, 0xffca38),
                                    (0.95, 1.0, 0xff4b4b),
                                ]
                                .into_iter()
                                .filter_map(|(from, to, color)| {
                                    let amount = (level.min(to) - from).max(0.0);
                                    (active && amount > 0.0).then(|| {
                                        div()
                                            .absolute()
                                            .left(relative(from))
                                            .w(relative(amount))
                                            .h_full()
                                            .rounded(px(2.0))
                                            .shadow(vec![
                                                gpui_kit::BoxShadow::new(
                                                    px(0.0),
                                                    px(0.0),
                                                    rgb(color).opacity(0.28).into(),
                                                )
                                                .blur_radius(px(5.0))
                                                .spread_radius(px(1.0)),
                                            ])
                                    })
                                }),
                            )
                            .child(
                                div()
                                    .id("output-meter-rail")
                                    .w_full()
                                    .h(px(7.0))
                                    .flex_shrink_0()
                                    .overflow_hidden()
                                    .rounded(px(2.0))
                                    .child(
                                        canvas(
                                            |_, _, _| (),
                                            move |bounds, _, window, _| {
                                                window.paint_quad(fill(bounds, rgba(0xffffff12)));
                                                for (from, to, color) in [
                                                    (0.0_f32, 0.8_f32, 0x41ed78),
                                                    (0.8, 0.95, 0xffca38),
                                                    (0.95, 1.0, 0xff4b4b),
                                                ] {
                                                    let amount = (level.min(to) - from).max(0.0);
                                                    if amount > 0.0 {
                                                        window.paint_quad(fill(
                                                            Bounds::new(
                                                                point(
                                                                    bounds.origin.x
                                                                        + bounds.size.width * from,
                                                                    bounds.origin.y,
                                                                ),
                                                                size(
                                                                    bounds.size.width * amount,
                                                                    bounds.size.height,
                                                                ),
                                                            ),
                                                            rgb(color),
                                                        ));
                                                    }
                                                }
                                                if active && peak > 0.0 {
                                                    window.paint_quad(fill(
                                                        Bounds::new(
                                                            point(
                                                                bounds.origin.x
                                                                    + (bounds.size.width - px(2.0))
                                                                        * peak,
                                                                bounds.origin.y,
                                                            ),
                                                            size(px(2.0), bounds.size.height),
                                                        ),
                                                        peak_color,
                                                    ));
                                                }
                                            },
                                        )
                                        .size_full(),
                                    )
                                    .test_support(),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(10.0))
                            .line_height(px(11.0))
                            .text_color(rgb(0x707478))
                            .child("−60")
                            .child("−30")
                            .child("0"),
                    )
                    .test_support(),
            )
    }
}

#[cfg(test)]
#[path = "../tests/app/audio_monitor_ui.rs"]
mod tests;
