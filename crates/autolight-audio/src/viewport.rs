#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub start_seconds: f64,
    pub pixels_per_second: f64,
    pub duration_seconds: f64,
}

impl Viewport {
    pub fn new(duration_seconds: f64, width: f64) -> Self {
        let duration_seconds = if duration_seconds.is_finite() {
            duration_seconds.max(0.0)
        } else {
            0.0
        };
        Self {
            start_seconds: 0.0,
            pixels_per_second: Self::fit_scale(duration_seconds, width),
            duration_seconds,
        }
    }

    fn fit_scale(duration: f64, width: f64) -> f64 {
        if duration > 0.0 {
            Self::width(width) / duration
        } else {
            1.0
        }
    }

    fn width(width: f64) -> f64 {
        if width.is_finite() {
            width.max(1.0)
        } else {
            1.0
        }
    }

    pub fn resize(&mut self, width: f64) {
        self.pixels_per_second = self
            .pixels_per_second
            .max(Self::fit_scale(self.duration_seconds, width));
        self.clamp_start(width);
    }

    fn clamp_start(&mut self, width: f64) {
        let end = (self.duration_seconds - Self::width(width) / self.pixels_per_second).max(0.0);
        self.start_seconds = self.start_seconds.clamp(0.0, end);
    }

    pub fn pan(&mut self, delta: f64, width: f64) {
        if delta.is_finite() {
            self.start_seconds += delta / self.pixels_per_second;
        }
        self.clamp_start(width);
    }

    pub fn zoom(&mut self, factor: f64, anchor: f64, width: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let anchor = if anchor.is_finite() {
            anchor.clamp(0.0, Self::width(width))
        } else {
            0.0
        };
        let time = self.time_at_x(anchor);
        let fit = Self::fit_scale(self.duration_seconds, width);
        self.pixels_per_second = (self.pixels_per_second * factor).clamp(fit, fit.max(4096.0));
        self.start_seconds = time - anchor / self.pixels_per_second;
        self.clamp_start(width);
    }

    pub fn follow(&mut self, seconds: f64, width: f64) {
        if !seconds.is_finite() {
            return;
        }
        let span = Self::width(width) / self.pixels_per_second;
        if seconds < self.start_seconds {
            self.start_seconds = seconds - span * 0.2;
        } else if seconds > self.start_seconds + span * 0.8 {
            self.start_seconds = seconds - span * 0.8;
        }
        self.clamp_start(width);
    }

    pub fn time_at_x(&self, x: f64) -> f64 {
        let x = if x.is_nan() { 0.0 } else { x };
        (self.start_seconds + x / self.pixels_per_second).clamp(0.0, self.duration_seconds)
    }
}

#[cfg(test)]
#[path = "tests/viewport.rs"]
mod tests;
