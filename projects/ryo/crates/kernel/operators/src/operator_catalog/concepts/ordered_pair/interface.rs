//! Match the two readers and publish the requested columns through the bound sink.
use crate::operands::types::OutputColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::errors::OperatorFault;

/// Matching operations for a single pair of physical readers.
pub trait OrderedPairServicePort {
    /// Join paired inputs in original group order and project the written output columns.
    ///
    /// # Errors
    /// Returns a schema or ordering fault if the input groups cannot be paired.
    fn pair_rows(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault>;
}
