//! Contract for the `refinements` domain concept.

use crate::domain::refinements::types::Declared;

/// Operations provided by the `refinements` domain concept.
pub(crate) trait RefinementsServicePort {
    /// What a declaration is in Rust's own words: text that leaves the engine.
    fn refinement_name(&self, declared: Declared) -> ryo_language::NameText<'static>;
}
