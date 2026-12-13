//! Curve events, sustained regions, changes and beat filtering.
pub mod beat_filter;
mod changes;
pub mod dsp;
mod prepared;
pub mod region_filter;
mod regions;
pub use prepared::Prepared;
mod settings;
pub use settings::{
    AdaptivePeakSettings, BeatFilterSettings, BeatGroup, ChangeSettings, CrossingSettings,
    DetectorKind, DetectorSettings, Direction, PeakSettings, RegionMode, RegionSettings,
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RegionFilterMode {
    #[default]
    Inside,
    Outside,
}
#[derive(Debug)]
pub struct FilteredEvents {
    pub events: DetectedEvents,
    pub parent_indices: Vec<usize>,
}

impl FilteredEvents {
    fn scored_points() -> Self {
        Self {
            events: DetectedEvents::scored_points(),
            parent_indices: Vec::new(),
        }
    }

    // Filters retain an ordered subset of already checked rows.
    fn retain_point(&mut self, parent: &DetectedEvents, index: usize, strength: f32) {
        debug_assert!(self.parent_indices.last().is_none_or(|&last| last < index));
        self.events.append_time(parent.times[index]);
        self.events.kinds.push(parent.kinds[index]);
        self.events.strengths.get_or_insert_default().push(strength);
        self.parent_indices.push(index);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EventKind {
    AdaptivePeak,
    Peak,
    RisingCrossing,
    FallingCrossing,
    EnergyRise,
    EnergyFall,
    LowEnergyStart,
    LowEnergyEnd,
    AboveThresholdRegion,
    BelowThresholdRegion,
}
impl EventKind {
    pub fn color(self, fallback: u32) -> u32 {
        match self {
            Self::EnergyRise => 0xe6bf70,
            Self::EnergyFall => 0xd88aa0,
            Self::LowEnergyStart => 0x9b9ba8,
            Self::LowEnergyEnd => 0x8ed7bf,
            _ => fallback,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::EnergyRise => "Energy rise",
            Self::EnergyFall => "Energy fall",
            Self::LowEnergyStart => "Low energy start",
            Self::LowEnergyEnd => "Low energy end",
            Self::AboveThresholdRegion => "Above threshold",
            Self::BelowThresholdRegion => "Below threshold",
            Self::AdaptivePeak => "Adaptive peak",
            Self::Peak => "Peak",
            Self::RisingCrossing => "Rising crossing",
            Self::FallingCrossing => "Falling crossing",
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetectedEvents {
    times: Vec<f32>,
    kinds: Vec<EventKind>,
    ends: Option<Vec<f32>>,
    strengths: Option<Vec<f32>>,
    // Only decreasing ends can hide an earlier span behind an expired one.
    nested_ends: bool,
    equal_times: bool,
}
impl DetectedEvents {
    /// Constructs aligned columns with finite, nonnegative, nondecreasing times.
    /// Equal timestamps are retained. Region ends and normalized point strengths are
    /// exclusive capabilities, including when their columns are empty.
    pub fn from_columns(
        times: Vec<f32>,
        kinds: Vec<EventKind>,
        ends: Option<Vec<f32>>,
        strengths: Option<Vec<f32>>,
    ) -> Result<Self, String> {
        let count = times.len();
        if kinds.len() != count
            || ends.as_ref().is_some_and(|v| v.len() != count)
            || strengths.as_ref().is_some_and(|v| v.len() != count)
            || (ends.is_some() && strengths.is_some())
        {
            return Err("Invalid event columns".into());
        }
        if times.iter().any(|t| !t.is_finite() || *t < 0.0)
            || !times.is_sorted()
            || ends.as_ref().is_some_and(|v| {
                v.iter()
                    .zip(&times)
                    .any(|(end, start)| !end.is_finite() || end <= start)
            })
            || strengths
                .as_ref()
                .is_some_and(|v| v.iter().any(|s| !(0.0..=1.0).contains(s)))
        {
            return Err("Invalid event row".into());
        }
        Ok(Self {
            equal_times: times.windows(2).any(|w| w[0] == w[1]),
            nested_ends: ends.as_ref().is_some_and(|v| !v.is_sorted()),
            times,
            kinds,
            ends,
            strengths,
        })
    }
    /// Empty scored points retain their strength capability.
    pub fn scored_points() -> Self {
        Self {
            strengths: Some(Vec::new()),
            ..Self::default()
        }
    }
    /// Empty regions retain their end column.
    pub fn regions() -> Self {
        Self {
            ends: Some(Vec::new()),
            ..Self::default()
        }
    }
    pub fn has_equal_times(&self) -> bool {
        self.equal_times
    }
    fn append_time(&mut self, time: f32) {
        self.equal_times |= self.times.last() == Some(&time);
        self.times.push(time);
    }
    pub fn times(&self) -> &[f32] {
        &self.times
    }
    pub fn kinds(&self) -> &[EventKind] {
        &self.kinds
    }
    pub fn ends(&self) -> Option<&[f32]> {
        self.ends.as_deref()
    }
    pub fn strengths(&self) -> Option<&[f32]> {
        self.strengths.as_deref()
    }

    fn accepts_time(&self, time: f32) -> bool {
        time.is_finite() && time >= 0.0 && self.times.last().is_none_or(|last| *last <= time)
    }
    fn point_time(&self, time: f64, duration: f64) -> Option<f32> {
        let time = time as f32;
        (self.accepts_time(time) && f64::from(time) < duration).then_some(time)
    }
    /// Appends an unscored point after the detector's f64-to-f32 domain check.
    /// Rejected rows leave every column unchanged.
    pub fn push_point(&mut self, time: f64, duration: f64, kind: EventKind) -> bool {
        if self.ends.is_some() || self.strengths.is_some() {
            return false;
        }
        let Some(time) = self.point_time(time, duration) else {
            return false;
        };
        self.append_time(time);
        self.kinds.push(kind);
        true
    }
    /// Appends time, kind and normalized strength together on a scored-point output.
    pub fn push_scored_point(
        &mut self,
        time: f64,
        duration: f64,
        kind: EventKind,
        strength: f32,
    ) -> bool {
        if !(0.0..=1.0).contains(&strength) {
            return false;
        }
        let Some(time) = self.point_time(time, duration) else {
            return false;
        };
        let Some(strengths) = &mut self.strengths else {
            return false;
        };
        strengths.push(strength);
        self.append_time(time);
        self.kinds.push(kind);
        true
    }
    /// Appends the producer's already-rounded/clipped region edges as one row.
    pub fn push_region(&mut self, start: f32, end: f32, kind: EventKind) -> bool {
        if !self.accepts_time(start) || !end.is_finite() || end <= start {
            return false;
        }
        let Some(ends) = &mut self.ends else {
            return false;
        };
        self.nested_ends |= ends.last().is_some_and(|&previous| previous > end);
        ends.push(end);
        self.append_time(start);
        self.kinds.push(kind);
        true
    }

    pub fn range(&self, index: usize) -> Option<(f64, f64)> {
        let end = *self.ends.as_ref()?.get(index)?;
        Some((f64::from(self.times[index]), f64::from(end)))
    }
    /// Last region in start order containing this time, with exclusive ends.
    pub fn region_at(&self, time: f64) -> Option<usize> {
        if !time.is_finite() || time < 0.0 {
            return None;
        }
        let index = self
            .times
            .partition_point(|t| f64::from(*t) <= time)
            .checked_sub(1)?;
        let ends = self.ends.as_ref()?;
        if time < f64::from(ends[index]) {
            Some(index)
        } else if self.nested_ends {
            ends[..index].iter().rposition(|&end| time < f64::from(end))
        } else {
            None
        }
    }
}
