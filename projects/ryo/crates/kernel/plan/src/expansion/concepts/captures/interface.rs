//! Parse capture bindings during expansion.

use crate::expansion::concepts::state::types::GivenArgs;
use crate::lower::types::PlanLoweringError;
use ryo_operators::CapturedText;

/// Parse capture bindings for source matching.
pub trait CapturesServicePort: Send + Sync {
    /// Take `source-matches`'s optional `capture-texts` map.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_capture_texts(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<Vec<CapturedText>, PlanLoweringError>;
}
