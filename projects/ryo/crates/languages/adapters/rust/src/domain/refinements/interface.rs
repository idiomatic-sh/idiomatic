//! Contract for the `refinements` domain concept.
use crate::domain::refinements::types::Declared;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::NameText;

/// Operations provided by the `refinements` domain concept.
pub(crate) trait RefinementsServicePort {
    /// Recorder selected for the declaration writer and its spelling lookups.
    type Instruments: InstrumentsPort;

    /// What a declaration is in Rust's own words: text that leaves the engine.
    fn refinement_name(&self, declared: Declared) -> NameText<'static>;
}
