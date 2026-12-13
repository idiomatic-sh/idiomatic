//! Resolve a step reference before reading its source.
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::Shape;

/// Resolve a step reference before reading its source.
pub(crate) trait StepLookup {
    /// Resolve a named step against its original written input ordering.
    fn by_step<'a>(
        &self,
        shapes: &[&'a Shape],
        step: StepNumber,
    ) -> Result<&'a Shape, OperatorFault>;
    /// Find the authored input position of a referenced step.
    fn step_position(&self, step: StepNumber) -> Result<SourceOrdinal, OperatorFault>;
}
