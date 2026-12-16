//! Bind logical inputs to a prepared graph before step compilation.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::interface::DemandsServicePort;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use ryo_symbols::intern::types::Dictionary;

/// Resolve physical inputs and consumers for a prepared program.
pub trait GraphBindingServicePort: Sync {
    /// The kernel set whose schemas govern the prepared recipes.
    fn kernels(&self) -> &impl KernelPrepareServicePort;
    /// The collector that described the input requirements for this graph.
    fn demands(&self) -> &impl DemandsServicePort;
    /// Validate ordinals, derive shapes and count consumers for every logical node.
    ///
    /// # Errors
    /// Returns a fault for a forward reference or missing emitted node.
    fn build_graph(
        &self,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault>;
}
