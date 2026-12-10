use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueColor {
    #[default]
    Slate,
    Mint,
    Sky,
    Amber,
    Coral,
    Violet,
}
impl CueColor {
    pub const ALL: [Self; 6] = [
        Self::Slate,
        Self::Mint,
        Self::Sky,
        Self::Amber,
        Self::Coral,
        Self::Violet,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Slate => "Slate",
            Self::Mint => "Mint",
            Self::Sky => "Sky",
            Self::Amber => "Amber",
            Self::Coral => "Coral",
            Self::Violet => "Violet",
        }
    }
    pub fn rgb(self) -> u32 {
        match self {
            Self::Slate => 0x9a9aa6,
            Self::Mint => 0x75d5aa,
            Self::Sky => 0x78bce8,
            Self::Amber => 0xe9bf68,
            Self::Coral => 0xea9182,
            Self::Violet => 0xbba0e5,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueCopy {
    pub name: String,
    pub color: CueColor,
    pub duration_frames: u64,
    pub rate: u32,
    #[serde(default)]
    pub point: bool,
    #[serde(default)]
    pub provenance: Option<CueProvenance>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CueProvenance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_input: Option<Arc<crate::document::provenance::audio::AudioInputProvenance>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve_event: Option<CurveEventProvenance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_filter: Option<EventFilterProvenance>,
    pub processor: Arc<str>,
    pub source: Arc<str>,
    pub event: String,
    pub detected_seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_end_seconds: Option<f64>,
    pub analysis_run: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Arc<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CurveEventProvenance {
    pub input: Arc<crate::document::provenance::curves::CurveInput>,
    pub settings: autolight_analysis::event_detection::DetectorSettings,
    pub kind: autolight_analysis::event_detection::EventKind,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum EventFilterStage {
    BeatFilter {
        layer: crate::document::layers::LayerId,
        input: Arc<crate::document::provenance::events::EventInput>,
        parent_index: usize,
        settings: autolight_analysis::event_detection::BeatFilterSettings,
        grid: BeatGrid,
    },
    RegionFilter {
        layer: crate::document::layers::LayerId,
        input: Arc<crate::document::provenance::events::EventInput>,
        parent_index: usize,
        mode: autolight_analysis::event_detection::RegionFilterMode,
        regions: Arc<crate::document::provenance::regions::RegionInput>,
    },
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventFilterProvenance {
    pub strength: f32,
    pub stages: Vec<EventFilterStage>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub id: u64,
    pub name: String,
    pub color: CueColor,
    pub start_frame: u64,
    pub end_frame: u64,
    pub provenance: Option<CueProvenance>,
}
impl Cue {
    // Equal edges represent an instant; range creation always requires at least one frame.
    pub fn is_point(&self) -> bool {
        self.start_frame == self.end_frame
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CuePart {
    Move,
    Start,
    End,
}
