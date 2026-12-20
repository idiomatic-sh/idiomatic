//! Parse capture bindings for source matching.
use super::types::CapturedTexts;
use crate::arguments::types::GivenArgs;
use crate::lower::errors::PlanLoweringError;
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
    ) -> Result<CapturedTexts, PlanLoweringError>;
}
