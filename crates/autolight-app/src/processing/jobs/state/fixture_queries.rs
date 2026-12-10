//! Fixture-only projections of the real job owner.
use super::*;
use crate::processing::queue::Basis;
impl Jobs {
    pub fn generation(&self, id: LayerId) -> u64 {
        self.get(&id).map_or(0, |slot| slot.queue().generation)
    }
}
impl Jobs {
    pub fn pending_eq(
        &self,
        id: LayerId,
    ) -> Option<(&autolight_audio::eq::settings::EqSettings, bool)> {
        let slot = &self.get(&id)?.queue();
        match &slot.pending.as_ref()?.basis {
            Basis::Eq { settings, .. } => Some((settings, slot.ready)),
            _ => None,
        }
    }
}
impl Jobs {
    pub fn eq_requested_at(&self, id: LayerId) -> Option<std::time::Instant> {
        match &self.get(&id)?.queue().pending.as_ref()?.basis {
            Basis::Eq { requested_at, .. } => *requested_at,
            _ => None,
        }
    }
}
