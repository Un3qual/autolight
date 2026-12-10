use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeatGroup {
    HalfBeat,
    Beat,
    Bar,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeatFilterSettings {
    pub group: BeatGroup,
    pub minimum_strength_percent: f32,
}
impl Default for BeatFilterSettings {
    fn default() -> Self {
        Self {
            group: BeatGroup::Beat,
            minimum_strength_percent: 0.0,
        }
    }
}
impl BeatFilterSettings {
    pub fn validate(self) -> Result<Self, String> {
        if self.minimum_strength_percent.is_finite()
            && DetectorSettings::PERCENT.contains(&self.minimum_strength_percent)
        {
            Ok(self)
        } else {
            Err("Minimum strength must be between 0 and 100%.".into())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DetectorKind {
    AdaptivePeaks,
    Changes,
    Regions,
    Peaks,
    Crossings,
    BeatFilter,
    RegionFilter,
}
impl DetectorKind {
    /// Changes uses seconds; other controls use milliseconds, including unused fallback controls.
    pub fn spacing_range(self) -> RangeInclusive<f32> {
        match self {
            Self::AdaptivePeaks => AdaptivePeakSettings::SPACING_MS,
            Self::Changes => ChangeSettings::SPACING_SECONDS,
            _ => DetectorSettings::POINT_SPACING_MS,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::AdaptivePeaks => "Adaptive Peaks",
            Self::Peaks => "Peaks",
            Self::Crossings => "Threshold Crossings",
            Self::Changes => "Changes",
            Self::Regions => "Regions",
            Self::BeatFilter => "Beat Filter",
            Self::RegionFilter => "Region Filter",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Rising,
    Falling,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionMode {
    Above,
    Below,
}
impl RegionMode {
    /// Exit thresholds stay on the hysteresis side of the entry threshold, in percent.
    pub fn exit_range(self, entry: f32) -> RangeInclusive<f32> {
        match self {
            Self::Above => *DetectorSettings::PERCENT.start()..=entry,
            Self::Below => entry..=*DetectorSettings::PERCENT.end(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionSettings {
    pub mode: RegionMode,
    pub entry: f32,
    pub exit: f32,
    pub minimum_duration_seconds: f32,
    pub join_gap_seconds: f32,
}
impl RegionSettings {
    pub const MINIMUM_DURATION_SECONDS: RangeInclusive<f32> = 0.05..=120.0;
    pub const JOIN_GAP_SECONDS: RangeInclusive<f32> = 0.0..=10.0;
}
impl Default for RegionSettings {
    fn default() -> Self {
        Self {
            mode: RegionMode::Above,
            entry: 50.0,
            exit: 45.0,
            minimum_duration_seconds: 1.0,
            join_gap_seconds: 0.2,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdaptivePeakSettings {
    pub sensitivity: f32,
    pub spacing_ms: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeakSettings {
    pub minimum_height: f32,
    pub prominence: f32,
    pub spacing_ms: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrossingSettings {
    pub threshold: f32,
    pub rearm: f32,
    pub direction: Direction,
    pub spacing_ms: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChangeSettings {
    pub sensitivity: f32,
    pub window_seconds: f32,
    pub spacing_seconds: f32,
}
impl ChangeSettings {
    pub const WINDOW_SECONDS: RangeInclusive<f32> = 0.1..=10.0;
    pub const SPACING_SECONDS: RangeInclusive<f32> = 0.25..=30.0;
}
impl Default for ChangeSettings {
    fn default() -> Self {
        Self {
            sensitivity: 50.0,
            window_seconds: 1.0,
            spacing_seconds: 2.0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum DetectorSettings {
    BeatFilter(BeatFilterSettings),
    RegionFilter(super::RegionFilterMode),
    Regions(RegionSettings),
    AdaptivePeaks(AdaptivePeakSettings),
    Changes(ChangeSettings),
    Peaks(PeakSettings),
    Crossings(CrossingSettings),
}
impl Default for AdaptivePeakSettings {
    fn default() -> Self {
        Self {
            sensitivity: 50.0,
            spacing_ms: 80.0,
        }
    }
}
impl AdaptivePeakSettings {
    pub const SPACING_MS: RangeInclusive<f32> = 20.0..=2000.0;

    pub fn new(sensitivity: f32, spacing_ms: f32) -> Result<Self, String> {
        let value = Self {
            sensitivity,
            spacing_ms,
        };
        DetectorSettings::AdaptivePeaks(value).validate()?;
        Ok(value)
    }
    pub fn description(self) -> String {
        format!(
            "Adaptive Peaks · Sensitivity {} · Minimum spacing {} ms",
            self.sensitivity, self.spacing_ms
        )
    }
}
impl Default for PeakSettings {
    fn default() -> Self {
        Self {
            minimum_height: 50.0,
            prominence: 10.0,
            spacing_ms: 500.0,
        }
    }
}
impl CrossingSettings {
    /// Maximum rearm distance in percentage points, constrained by the threshold's edges.
    pub fn maximum_rearm(threshold: f32) -> f32 {
        threshold
            .min(*DetectorSettings::PERCENT.end() - threshold)
            .min(50.0)
    }
}
impl Default for CrossingSettings {
    fn default() -> Self {
        Self {
            threshold: 50.0,
            rearm: 5.0,
            direction: Direction::Rising,
            spacing_ms: 500.0,
        }
    }
}
impl Default for DetectorSettings {
    fn default() -> Self {
        Self::Peaks(PeakSettings::default())
    }
}
impl DetectorSettings {
    pub const PERCENT: RangeInclusive<f32> = 0.0..=100.0;
    pub const POINT_SPACING_MS: RangeInclusive<f32> = 20.0..=30000.0;

    pub fn description(self) -> String {
        match self {
            Self::BeatFilter(v) => format!(
                "{:?} · Minimum strength {}%",
                v.group, v.minimum_strength_percent
            ),
            Self::RegionFilter(mode) => format!("Keep {mode:?}"),
            Self::Regions(v) => format!(
                "{:?} threshold · Entry {}% · Exit {}% · Minimum duration {} s · Join gaps {} s",
                v.mode, v.entry, v.exit, v.minimum_duration_seconds, v.join_gap_seconds
            ),
            Self::AdaptivePeaks(v) => v.description(),
            Self::Changes(v) => format!(
                "Changes · Sensitivity {} · Window {} s · Minimum spacing {} s",
                v.sensitivity, v.window_seconds, v.spacing_seconds
            ),
            Self::Peaks(v) => format!(
                "Peaks · Height {}% · Prominence {}% · Minimum spacing {} ms",
                v.minimum_height, v.prominence, v.spacing_ms
            ),
            Self::Crossings(v) => format!(
                "Threshold crossings · Threshold {}% · {:?} · Rearm {} points · Minimum spacing {} ms",
                v.threshold, v.direction, v.rearm, v.spacing_ms
            ),
        }
    }
    pub fn kind(&self) -> DetectorKind {
        match self {
            Self::BeatFilter(_) => DetectorKind::BeatFilter,
            Self::RegionFilter(_) => DetectorKind::RegionFilter,
            Self::Regions(_) => DetectorKind::Regions,
            Self::AdaptivePeaks(_) => DetectorKind::AdaptivePeaks,
            Self::Changes(_) => DetectorKind::Changes,
            Self::Peaks(_) => DetectorKind::Peaks,
            Self::Crossings(_) => DetectorKind::Crossings,
        }
    }
    pub fn validate(self) -> Result<Self, String> {
        let bounded = |v: f32, range: RangeInclusive<f32>| v.is_finite() && range.contains(&v);
        let valid = match self {
            Self::BeatFilter(v) => v.validate().is_ok(),
            Self::RegionFilter(_) => true,
            Self::Regions(v) => {
                bounded(v.entry, Self::PERCENT)
                    && bounded(v.exit, Self::PERCENT)
                    && v.mode.exit_range(v.entry).contains(&v.exit)
                    && bounded(
                        v.minimum_duration_seconds,
                        RegionSettings::MINIMUM_DURATION_SECONDS,
                    )
                    && bounded(v.join_gap_seconds, RegionSettings::JOIN_GAP_SECONDS)
            }
            Self::AdaptivePeaks(v) => {
                bounded(v.sensitivity, Self::PERCENT)
                    && bounded(v.spacing_ms, AdaptivePeakSettings::SPACING_MS)
            }
            Self::Changes(v) => {
                bounded(v.sensitivity, Self::PERCENT)
                    && bounded(v.window_seconds, ChangeSettings::WINDOW_SECONDS)
                    && bounded(v.spacing_seconds, ChangeSettings::SPACING_SECONDS)
            }
            Self::Peaks(v) => {
                bounded(v.minimum_height, Self::PERCENT)
                    && bounded(v.prominence, Self::PERCENT)
                    && bounded(v.spacing_ms, Self::POINT_SPACING_MS)
            }
            Self::Crossings(v) => {
                bounded(v.threshold, Self::PERCENT)
                    && bounded(v.rearm, 0.0..=CrossingSettings::maximum_rearm(v.threshold))
                    && bounded(v.spacing_ms, Self::POINT_SPACING_MS)
            }
        };
        if valid {
            Ok(self)
        } else {
            Err("Detector parameters are outside their supported ranges.".into())
        }
    }
}
