use crate::document::{
    provenance::audio::InputSnapshot,
    results::{
        events::{EventAnalysis, EventSource},
        sections::SectionAnalysis,
    },
};
use autolight_analysis::{
    energy_detection::methods, event_detection::DetectorSettings,
    section_detection::dsp as sections,
};
use std::sync::Arc;
#[derive(Clone)]
pub enum Basis {
    Events {
        source: EventSource,
        settings: DetectorSettings,
        preparation: Option<Arc<autolight_analysis::event_detection::Prepared>>,
    },
    Curve(crate::processing::curves::Request),
    Eq {
        settings: autolight_audio::eq::settings::EqSettings,
        requested_at: Option<std::time::Instant>,
    },
    Sections {
        analysis: Arc<SectionAnalysis>,
        settings: sections::Settings,
    },
}
pub struct Request {
    // Cached analysis freezes dependencies on submission; EQ captures them on flush.
    pub origin: Option<Arc<crate::document::results::origin::Origin>>,
    pub diagnostic: Option<crate::diagnostics::capture::Span>,
    pub input: InputSnapshot,
    pub basis: Basis,
}
pub struct DerivedEvents {
    pub analysis: EventAnalysis,
    pub preparation: Option<Arc<autolight_analysis::event_detection::Prepared>>,
}
pub enum Output {
    CurveEvents(Result<Box<DerivedEvents>, String>),
    Curve(Result<crate::processing::curves::CurveAnalysis, String>),
    Sections(Result<SectionAnalysis, String>),
    Audio(
        Result<
            (
                Arc<autolight_audio::source::WaveformSource>,
                crate::document::provenance::audio::ProcessingMetadata,
            ),
            String,
        >,
    ),
}
/// Settings of the last submitted work, distinct from unsubmitted document edits.
#[derive(Clone, Copy, PartialEq)]
pub enum Intent {
    Energy(methods::Config),
    Events(DetectorSettings),
    Descriptor(crate::document::settings::descriptors::Settings),
    Invalid,
}
pub struct Slot {
    pub intent: Option<Intent>,
    pub generation: u64,
    pub pending: Option<Request>,
    pub prepared: Option<Arc<autolight_analysis::event_detection::Prepared>>,
    // A failed/cancelled newer intent may have invalidated dependent layers.
    pub applied_current: bool,
    pub ready: bool,
    pub timer: bool,
}
impl Default for Slot {
    fn default() -> Self {
        Self {
            intent: None,
            generation: 0,
            pending: None,
            prepared: None,
            applied_current: true,
            ready: false,
            timer: false,
        }
    }
}
impl Slot {
    pub(crate) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
        self.ready = false;
    }
}
/// Cached edits debounce; rendered EQ is dispatched only when explicitly flushed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dispatch {
    Deferred,
    Flush,
}
impl Dispatch {
    pub fn from_flush(flush: bool) -> Self {
        if flush { Self::Flush } else { Self::Deferred }
    }
}
/// Equality of submitted numerical work and captured identities.
impl Request {
    pub(in crate::processing) fn equivalent(&self, other: &Self) -> bool {
        let a = &self.input.audio;
        let b = &other.input.audio;
        self.origin
            .as_ref()
            .zip(other.origin.as_ref())
            .is_none_or(|(a, b)| a.equivalent(b))
            && self.input.binding == other.input.binding
            && Arc::ptr_eq(a, b)
            && match (&self.basis, &other.basis) {
                (
                    Basis::Events {
                        source: a,
                        settings: sa,
                        ..
                    },
                    Basis::Events {
                        source: b,
                        settings: sb,
                        ..
                    },
                ) => a.equivalent(b) && sa == sb,
                (Basis::Curve(a), Basis::Curve(b)) => a.equivalent(b),
                (
                    Basis::Sections {
                        analysis: a,
                        settings: sa,
                    },
                    Basis::Sections {
                        analysis: b,
                        settings: sb,
                    },
                ) => Arc::ptr_eq(a.scores.profile(), b.scores.profile()) && sa == sb,
                (Basis::Eq { settings: a, .. }, Basis::Eq { settings: b, .. }) => a == b,
                _ => false,
            }
    }
}
