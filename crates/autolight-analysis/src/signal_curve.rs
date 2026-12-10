#[derive(Debug)]
/// Immutable normalized samples and a matching maximum pyramid for timeline drawing.
///
/// Samples cannot be mutated independently of the pyramid:
/// ```compile_fail
/// use autolight_analysis::signal_curve::SignalCurve;
/// let mut curve = SignalCurve::new(vec![0.0], 0.1, 0.1).unwrap();
/// curve.values[0] = 1.0;
/// ```
pub struct SignalCurve {
    values: Vec<f32>,
    levels: Vec<Vec<f32>>,
    step_seconds: f64,
    duration: f64,
}

#[cfg(test)]
#[path = "tests/signal_curve.rs"]
mod tests;
impl SignalCurve {
    /// Samples must be finite and in 0–1, with a positive finite hop and a
    /// nonnegative finite duration. Samples beyond duration are not events.
    pub fn new(values: Vec<f32>, step_seconds: f64, duration: f64) -> Result<Self, String> {
        if !step_seconds.is_finite()
            || step_seconds <= 0.0
            || !duration.is_finite()
            || duration < 0.0
        {
            return Err("Signal curve has invalid timing.".into());
        }
        if values
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err("Signal curve samples must be finite and normalized to 0–1.".into());
        }
        let mut levels = Vec::new();
        let mut previous = values.as_slice();
        while previous.len() > 1 {
            let next: Vec<f32> = previous
                .chunks(2)
                .map(|pair| pair.iter().copied().fold(0.0_f32, f32::max))
                .collect();
            levels.push(next);
            previous = levels.last().unwrap();
        }
        Ok(Self {
            values,
            levels,
            step_seconds,
            duration,
        })
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn step_seconds(&self) -> f64 {
        self.step_seconds
    }
    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn value_at(&self, seconds: f64) -> f32 {
        if !seconds.is_finite() || seconds < 0.0 || seconds >= self.duration {
            return 0.0;
        }
        let frame = seconds / self.step_seconds;
        let index = frame.floor() as usize;
        if index >= self.values.len() {
            return 0.0;
        }
        let a = self.values.get(index).copied().unwrap_or(0.0);
        let b = index
            .checked_add(1)
            .and_then(|i| self.values.get(i))
            .copied()
            .unwrap_or(0.0);
        a + (b - a) * frame.fract() as f32
    }
    // A maximum pyramid keeps sharp attacks visible and bounds paint work by screen pixels.
    pub fn visible(
        &self,
        start: f64,
        pps: f64,
        width: f64,
    ) -> impl Iterator<Item = (f64, f32)> + '_ {
        let valid =
            start.is_finite() && pps.is_finite() && pps > 0.0 && width.is_finite() && width > 0.0;
        let level = (1.0 / (pps * self.step_seconds)).log2().floor().max(0.0) as usize;
        let level = level.min(self.levels.len());
        let values = if level == 0 {
            &self.values
        } else {
            &self.levels[level - 1]
        };
        let step = self.step_seconds * (1_usize << level) as f64;
        let left = (start / step).floor() as usize;
        let right = ((start + width / pps) / step).ceil() as usize;
        let left = left.min(values.len());
        let right = if valid {
            right.min(values.len()).max(left)
        } else {
            left
        };
        values[left..right]
            .iter()
            .enumerate()
            .map(move |(i, v)| (((i + left) as f64 * step - start) * pps, *v))
    }
}
