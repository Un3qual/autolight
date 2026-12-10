pub fn db(amplitude: f32) -> f32 {
    if amplitude.is_finite() && amplitude > 0.0 {
        (20.0 * amplitude.log10()).clamp(-60.0, 0.0)
    } else {
        -60.0
    }
}
pub struct Ballistics {
    pub level_db: f32,
    pub peak_db: f32,
    hold: f32,
}
impl Default for Ballistics {
    fn default() -> Self {
        Self {
            level_db: -60.0,
            peak_db: -60.0,
            hold: 0.0,
        }
    }
}
impl Ballistics {
    pub fn advance(&mut self, rms: f32, peak: f32, seconds: f32) {
        let seconds = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let target = db(rms);
        let time = if target > self.level_db { 0.015 } else { 0.180 };
        let alpha = -(-seconds / time).exp_m1();
        self.level_db += (target - self.level_db) * alpha;
        let peak = db(peak);
        if peak >= self.peak_db {
            self.peak_db = peak;
            self.hold = 0.5;
        } else {
            let release = (seconds - self.hold).max(0.0);
            self.hold = (self.hold - seconds).max(0.0);
            self.peak_db = (self.peak_db - 20.0 * release).max(peak);
        }
    }
}
