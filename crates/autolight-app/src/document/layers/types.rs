use crate::document::results::beats::BeatAnalysis;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalType {
    Audio,
    Curve,
    Events,
    Regions,
    Annotations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InputBinding {
    pub parent: Option<LayerId>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub parent: Option<LayerId>,
    pub before: Option<LayerId>,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum LayerKind {
    Audio,
    Harmonic,
    Percussive,
    FrequencyFilter,
    Stem,
    Beats,
    Downbeats,
    Annotations,
    OnsetStrength,
    Events,
    Energy,
    Changes,
    Sections,
    Regions,
    BeatFilter,
    RegionFilter,
    Density,
    FrequencyBalance,
}
impl LayerKind {
    pub fn input_type(self) -> Option<SignalType> {
        match self {
            Self::Audio | Self::Annotations => None,
            Self::BeatFilter | Self::RegionFilter | Self::Density => Some(SignalType::Events),
            Self::Events | Self::Changes | Self::Regions => Some(SignalType::Curve),
            _ => Some(SignalType::Audio),
        }
    }
    pub fn output_type(self) -> SignalType {
        match self {
            Self::Audio
            | Self::Harmonic
            | Self::Percussive
            | Self::FrequencyFilter
            | Self::Stem => SignalType::Audio,
            Self::Energy | Self::OnsetStrength | Self::Density | Self::FrequencyBalance => {
                SignalType::Curve
            }
            Self::Sections | Self::Regions => SignalType::Regions,
            Self::Annotations => SignalType::Annotations,
            _ => SignalType::Events,
        }
    }
    pub fn accepts_parent(self, parent: Option<Self>) -> bool {
        match (self, parent) {
            (Self::BeatFilter | Self::RegionFilter | Self::Density, parent) => {
                matches!(
                    parent,
                    Some(Self::Events | Self::BeatFilter | Self::RegionFilter)
                )
            }
            (Self::Changes, parent) => matches!(
                parent,
                Some(Self::Energy | Self::Density | Self::FrequencyBalance)
            ),
            (Self::Events | Self::Regions, parent) => {
                parent.is_some_and(|p| p.output_type() == SignalType::Curve)
            }
            (Self::Audio, None) | (Self::Annotations, _) => true,
            (_, None) => false,
            (Self::Audio, Some(_)) => false,
            (_, Some(parent)) => self.input_type() == Some(parent.output_type()),
        }
    }
    pub(super) fn parent_error(self) -> &'static str {
        match self {
            Self::Audio => "Original audio views must stay at root",
            Self::Regions => "Regions requires a curve parent",
            Self::Events => "Events requires a curve parent",
            Self::Changes => "Changes requires an Energy, Density or Frequency Balance parent",
            Self::Density | Self::BeatFilter | Self::RegionFilter => {
                "Choose an Events or event filter parent"
            }
            _ => "This layer requires an audio parent",
        }
    }
    pub const ALL: [Self; 18] = [
        Self::Audio,
        Self::Harmonic,
        Self::Percussive,
        Self::FrequencyFilter,
        Self::Stem,
        Self::Beats,
        Self::Downbeats,
        Self::Annotations,
        Self::OnsetStrength,
        Self::Events,
        Self::Energy,
        Self::Changes,
        Self::Sections,
        Self::Regions,
        Self::BeatFilter,
        Self::RegionFilter,
        Self::Density,
        Self::FrequencyBalance,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Harmonic => "harmonic",
            Self::Percussive => "percussive",
            Self::FrequencyFilter => "frequency-filter",
            Self::Stem => "stem",
            Self::Beats => "beats",
            Self::Downbeats => "downbeats",
            Self::Annotations => "annotations",
            Self::OnsetStrength => "onset-strength",
            Self::Events => "events",
            Self::Energy => "energy",
            Self::Changes => "changes",
            Self::Sections => "sections",
            Self::Regions => "regions",
            Self::BeatFilter => "beat-filter",
            Self::RegionFilter => "region-filter",
            Self::Density => "density",
            Self::FrequencyBalance => "frequency-balance",
        }
    }
    pub const fn title(self) -> &'static str {
        match self {
            Self::Audio => "Original audio",
            Self::Harmonic => "Harmonic audio",
            Self::Percussive => "Percussive audio",
            Self::FrequencyFilter => "EQ",
            Self::Stem => "Stem audio",
            Self::Beats => "Beats",
            Self::Downbeats => "Downbeats",
            Self::Annotations => "Annotations",
            Self::OnsetStrength => "Onset strength",
            Self::Events => "Events",
            Self::Energy => "Energy",
            Self::Changes => "Changes",
            Self::Sections => "Sections",
            Self::Regions => "Regions",
            Self::BeatFilter => "Beat Filter",
            Self::RegionFilter => "Region Filter",
            Self::Density => "Rhythmic density",
            Self::FrequencyBalance => "Frequency balance",
        }
    }
    pub fn is_descriptor(self) -> bool {
        matches!(self, Self::Density | Self::FrequencyBalance)
    }
    pub fn is_audio(self) -> bool {
        matches!(
            self,
            Self::Audio | Self::Harmonic | Self::Percussive | Self::FrequencyFilter | Self::Stem
        )
    }
    pub fn component(self) -> Option<autolight_analysis::hpss::Component> {
        match self {
            Self::Harmonic => Some(autolight_analysis::hpss::Component::Harmonic),
            Self::Percussive => Some(autolight_analysis::hpss::Component::Percussive),
            _ => None,
        }
    }
    pub fn is_onset(self) -> bool {
        self == Self::OnsetStrength
    }
    pub fn is_curve_event(self) -> bool {
        matches!(self, Self::Events | Self::Changes | Self::Regions)
    }
    pub fn is_energy(self) -> bool {
        self == Self::Energy
    }
    pub fn is_event_filter(self) -> bool {
        matches!(self, Self::BeatFilter | Self::RegionFilter)
    }
    pub fn is_event_processor(self) -> bool {
        self.is_curve_event() || self.is_event_filter()
    }
    pub const fn processor(self) -> &'static str {
        match self {
            Self::Density | Self::FrequencyBalance | Self::BeatFilter | Self::RegionFilter => {
                self.title()
            }
            Self::Events | Self::Changes | Self::Regions => "Curve events",
            Self::Sections => "Timbre / harmony novelty",
            Self::Energy => "Windowed energy",
            Self::OnsetStrength => "SuperFlux",
            _ => "Beat This! full",
        }
    }
    pub fn event_name(self) -> &'static str {
        match self {
            Self::Downbeats => "Downbeat",
            Self::Events | Self::BeatFilter | Self::RegionFilter => "Event",
            Self::Changes => "Change",
            Self::Sections => "Section",
            Self::Regions => "Region",
            _ => "Beat",
        }
    }
    pub fn events(self, output: &BeatAnalysis) -> &[f32] {
        match self {
            Self::Beats => &output.beats,
            Self::Downbeats => &output.downbeats,
            _ => &[],
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::Beats => 0x75d5aa,
            Self::Downbeats => 0xe9bf68,
            Self::OnsetStrength => 0xe0a3bd,
            Self::Events => 0xe6bf70,
            Self::Energy | Self::Changes => 0xe6bf70,
            Self::Density => 0x85c5d5,
            Self::FrequencyBalance => 0xb6a6dd,
            Self::Sections => 0xb6a6dd,
            Self::Regions => 0x8ec8bb,
            _ => 0x9a9aa6,
        }
    }
}
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct LayerId {
    kind: LayerKind,
    instance: u64,
}
#[allow(non_upper_case_globals)]
impl LayerId {
    pub const Audio: Self = Self::new(LayerKind::Audio, 0);
    pub const Beats: Self = Self::new(LayerKind::Beats, 0);
    pub const Downbeats: Self = Self::new(LayerKind::Downbeats, 0);
    pub const Annotations: Self = Self::new(LayerKind::Annotations, 0);
    pub const OnsetStrength: Self = Self::new(LayerKind::OnsetStrength, 0);
    pub const Events: Self = Self::new(LayerKind::Events, 0);
    pub const Energy: Self = Self::new(LayerKind::Energy, 0);
    pub const Changes: Self = Self::new(LayerKind::Changes, 0);
    pub const Sections: Self = Self::new(LayerKind::Sections, 0);
    pub const fn new(kind: LayerKind, instance: u64) -> Self {
        Self { kind, instance }
    }
    pub fn kind(self) -> LayerKind {
        self.kind
    }
    pub fn key(self) -> String {
        if self.instance == 0 {
            self.kind.key().into()
        } else {
            format!("{}-{}", self.kind.key(), self.instance)
        }
    }
    pub const fn title(self) -> &'static str {
        self.kind.title()
    }
    pub fn label(self) -> String {
        if self.instance == 0 {
            self.title().into()
        } else {
            format!("{} {}", self.title(), self.instance + 1)
        }
    }
    pub fn is_onset(self) -> bool {
        self.kind.is_onset()
    }
    pub fn is_curve_event(self) -> bool {
        self.kind.is_curve_event()
    }
    pub fn is_event_processor(self) -> bool {
        self.kind.is_event_processor()
    }
    pub fn is_energy(self) -> bool {
        self.kind.is_energy()
    }
    pub fn processor(self) -> &'static str {
        self.kind.processor()
    }
    pub fn event_name(self) -> &'static str {
        self.kind.event_name()
    }
    pub fn events(self, output: &BeatAnalysis) -> &[f32] {
        self.kind.events(output)
    }
    pub fn color(self) -> u32 {
        self.kind.color()
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub id: LayerId,
    pub parent: Option<LayerId>,
    pub input_revision: u64,
    pub visible: bool,
    pub collapsed: bool,
    pub height: Option<f32>,
    pub color: u32,
}

impl Layer {
    pub(crate) fn binding(&self) -> InputBinding {
        InputBinding {
            parent: self.parent,
            revision: self.input_revision,
        }
    }
}
