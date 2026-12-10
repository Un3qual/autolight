use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Model {
    #[default]
    ScnetSmall,
    ScnetLarge,
    HtDemucs,
    BsRoformer,
}
#[derive(Clone, Copy, Debug)]
pub struct Stem {
    pub id: &'static str,
    pub name: &'static str,
}
const FOUR_STEMS: &[Stem] = &[
    Stem {
        id: "drums",
        name: "Drums",
    },
    Stem {
        id: "bass",
        name: "Bass",
    },
    Stem {
        id: "other",
        name: "Other",
    },
    Stem {
        id: "vocals",
        name: "Vocals",
    },
];
const OUTPUTS: &[Stem] = &[
    FOUR_STEMS[0],
    FOUR_STEMS[1],
    FOUR_STEMS[2],
    FOUR_STEMS[3],
    Stem {
        id: "instrumental",
        name: "Instrumental",
    },
];
impl Model {
    pub const ALL: [Self; 4] = [
        Self::ScnetSmall,
        Self::ScnetLarge,
        Self::HtDemucs,
        Self::BsRoformer,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::ScnetSmall => "scnet-small-musdb18-v1",
            Self::ScnetLarge => "scnet-large-starrytong-v1",
            Self::HtDemucs => "htdemucs-955717e8-v1",
            Self::BsRoformer => "bs-roformer-ep17-v1",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::ScnetSmall => "SCNet Small",
            Self::ScnetLarge => "SCNet Large",
            Self::HtDemucs => "HTDemucs",
            Self::BsRoformer => "BS-RoFormer",
        }
    }
    pub fn stems(self) -> &'static [Stem] {
        FOUR_STEMS
    }
    /// Selectable audio outputs, including mixes derived from the model's stems.
    pub fn outputs(self) -> &'static [Stem] {
        OUTPUTS
    }
    pub fn checkpoint_sha256(self) -> &'static str {
        match self {
            Self::ScnetSmall => "1bc0d1abb20bfdf966dcd07637bafd03e4bc13653d09ef18bc9b3e342eafe2aa",
            Self::ScnetLarge => "65900dfa07d6b6e5d784c0f143920200a4bd281d6e78a806c549d0b912d5885e",
            Self::HtDemucs => "8726e21a993978c7ba086d3872e7608d7d5bfca646ca4aca459ffda844faa8b4",
            Self::BsRoformer => "3e9daecd70aaed5b5a0d1f861cc4d77eaa45afb3fc6301b1cf32c1be0f5868fb",
        }
    }
    pub(super) fn file(self) -> &'static str {
        match self {
            Self::ScnetSmall => "scnet",
            Self::ScnetLarge => "scnet-large",
            Self::HtDemucs => "htdemucs",
            Self::BsRoformer => "bs-roformer",
        }
    }
    pub(super) fn chunk(self) -> usize {
        if self == Self::BsRoformer {
            485100
        } else {
            343980
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub model: Model,
    pub stem: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            model: Model::default(),
            stem: "drums".into(),
        }
    }
}
pub const ADAPTER_VERSION: &str = "stem-audio-1";
