//! Bind logical inputs to a prepared graph before step compilation.
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::interface::DemandsServicePort;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use ryo_symbols::intern::types::Dictionary;

/// Resolve physical inputs and consumers for a prepared program.
pub trait BindingServicePort: Sync {
    /// Validate ordinals, derive shapes and count consumers for every logical node.
    ///
    /// # Errors
    /// Returns a fault for a forward reference or missing emitted node.
    fn build_graph(
        &self,
        shapes: &impl OperatorShapeServicePort<OperatorCall>,
        demands: &impl DemandsServicePort,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault>;
}
