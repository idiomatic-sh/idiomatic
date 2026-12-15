//! Classify a set of rule bindings before merging.
use super::types::ClassifiedBindings;
use crate::bind::types::BindRequest;
use crate::load::types::Programs;
use ryo_symbols::intern::types::Dictionary;

/// Select workers and retain the refusal and input records in request order.
pub(crate) trait ClassificationServicePort: Send + Sync {
    /// Partition the complete request into attempts and ordered refusals.
    fn classify_bindings<'a>(
        &self,
        programs: &'a Programs,
        request: &BindRequest<'_>,
        words: &mut Dictionary,
    ) -> ClassifiedBindings<'a>;
}
