use autolight_analysis::signal_descriptors::{BalanceConfig, DensityConfig};
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Settings {
    Density(DensityConfig),
    Balance(BalanceConfig),
}
impl Settings {
    pub fn change_name(self, kind: autolight_analysis::event_detection::EventKind) -> &'static str {
        use autolight_analysis::event_detection::EventKind::*;
        match (self, kind) {
            (Self::Density(_), EnergyRise) => "Density rise",
            (Self::Density(_), EnergyFall) => "Density fall",
            (Self::Density(_), LowEnergyStart) => "Low density start",
            (Self::Density(_), LowEnergyEnd) => "Low density end",
            (Self::Balance(_), EnergyRise) => "Band share rise",
            (Self::Balance(_), EnergyFall) => "Band share fall",
            (Self::Balance(_), LowEnergyStart) => "Low band share start",
            (Self::Balance(_), LowEnergyEnd) => "Low band share end",
            _ => kind.name(),
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Density(c) => format!("Window {} s · 0–{} events/s", c.window_seconds, c.ceiling),
            Self::Balance(c) => format!(
                "{} · Smoothing {} s · Power share",
                c.band.name(),
                c.smoothing_seconds
            ),
        }
    }
}
