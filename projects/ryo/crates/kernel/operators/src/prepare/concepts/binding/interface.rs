//! Bind logical inputs to a prepared graph before step compilation.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use ryo_symbols::intern::types::Dictionary;

/// Resolve physical inputs and consumers for a prepared program.
pub(crate) trait BindingServicePort {
    /// Validate ordinals, derive shapes and count consumers for every logical node.
    fn build_graph(
        &self,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault>;
}
