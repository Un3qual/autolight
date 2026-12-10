//! Median-filter harmonic/percussive separation and derived PCM.
pub mod dsp;
pub(crate) mod io;
pub use io::separate;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Component {
    Harmonic,
    Percussive,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Width {
    Short,
    #[default]
    Standard,
    Long,
}
impl Width {
    pub fn bins(self) -> usize {
        match self {
            Self::Short => 15,
            Self::Standard => 31,
            Self::Long => 63,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub time: Width,
    pub frequency: Width,
}

pub const VERSION: &str = "median-hpss-1";
