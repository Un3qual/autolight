use autolight_analysis::event_detection::{
    AdaptivePeakSettings, ChangeSettings, CrossingSettings, DetectorKind, DetectorSettings,
    Direction, PeakSettings, RegionMode, RegionSettings,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub detector: DetectorKind,
    pub beat_group: autolight_analysis::event_detection::BeatGroup,
    pub direction: Direction,
    pub region_mode: RegionMode,
    pub region_filter_mode: autolight_analysis::event_detection::RegionFilterMode,
    pub region_source: Option<crate::document::layers::LayerId>,
    pub sensitivity: f32,
    pub minimum_height: f32,
    pub prominence: f32,
    pub threshold: f32,
    pub rearm: f32,
    pub spacing: f32,
    pub window: f32,
    pub entry: f32,
    pub exit: f32,
    pub minimum_duration: f32,
    pub join_gaps: f32,
    pub minimum_strength: f32,
}
impl Config {
    pub fn new(settings: DetectorSettings) -> Self {
        let mut adaptive = AdaptivePeakSettings::default();
        let mut peaks = PeakSettings::default();
        let mut crossings = CrossingSettings::default();
        let mut changes = ChangeSettings::default();
        let mut regions = RegionSettings::default();
        let mut beat_filter = autolight_analysis::event_detection::BeatFilterSettings::default();
        let spacing = match settings {
            DetectorSettings::RegionFilter(_) => peaks.spacing_ms,
            DetectorSettings::BeatFilter(v) => {
                beat_filter = v;
                peaks.spacing_ms
            }
            DetectorSettings::Regions(v) => {
                regions = v;
                peaks.spacing_ms
            }
            DetectorSettings::Changes(v) => {
                changes = v;
                v.spacing_seconds
            }
            DetectorSettings::AdaptivePeaks(v) => {
                adaptive = v;
                v.spacing_ms
            }
            DetectorSettings::Peaks(v) => {
                peaks = v;
                v.spacing_ms
            }
            DetectorSettings::Crossings(v) => {
                crossings = v;
                v.spacing_ms
            }
        };
        Self {
            detector: settings.kind(),
            beat_group: beat_filter.group,
            direction: crossings.direction,
            region_mode: regions.mode,
            region_filter_mode: if let DetectorSettings::RegionFilter(mode) = settings {
                mode
            } else {
                Default::default()
            },
            region_source: None,
            minimum_strength: beat_filter.minimum_strength_percent,
            entry: regions.entry,
            exit: regions.exit,
            minimum_duration: regions.minimum_duration_seconds,
            join_gaps: regions.join_gap_seconds,
            sensitivity: if settings.kind() == DetectorKind::Changes {
                changes.sensitivity
            } else {
                adaptive.sensitivity
            },
            minimum_height: peaks.minimum_height,
            prominence: peaks.prominence,
            threshold: crossings.threshold,
            rearm: crossings.rearm,
            spacing,
            window: changes.window_seconds,
        }
    }
    pub fn settings(&self) -> Result<DetectorSettings, String> {
        let spacing = self.spacing;
        match self.detector {
            DetectorKind::BeatFilter => DetectorSettings::BeatFilter(
                autolight_analysis::event_detection::BeatFilterSettings {
                    group: self.beat_group,
                    minimum_strength_percent: self.minimum_strength,
                },
            ),
            DetectorKind::RegionFilter => DetectorSettings::RegionFilter(self.region_filter_mode),
            DetectorKind::Regions => DetectorSettings::Regions(RegionSettings {
                mode: self.region_mode,
                entry: self.entry,
                exit: self.exit,
                minimum_duration_seconds: self.minimum_duration,
                join_gap_seconds: self.join_gaps,
            }),
            DetectorKind::Changes => DetectorSettings::Changes(ChangeSettings {
                sensitivity: self.sensitivity,
                window_seconds: self.window,
                spacing_seconds: spacing,
            }),
            DetectorKind::AdaptivePeaks => DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
                sensitivity: self.sensitivity,
                spacing_ms: spacing,
            }),
            DetectorKind::Peaks => DetectorSettings::Peaks(PeakSettings {
                minimum_height: self.minimum_height,
                prominence: self.prominence,
                spacing_ms: spacing,
            }),
            DetectorKind::Crossings => DetectorSettings::Crossings(CrossingSettings {
                threshold: self.threshold,
                rearm: self.rearm,
                direction: self.direction,
                spacing_ms: spacing,
            }),
        }
        .validate()
    }
}
