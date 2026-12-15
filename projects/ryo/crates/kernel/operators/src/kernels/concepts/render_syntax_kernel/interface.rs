//! Execute the bound render syntax operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Execute a single batch against the worker's syntax renderer.
pub(crate) trait RenderSyntaxKernelServicePort {
    /// Authored node, context and output field.
    type Arguments;
    /// Request syntax renderings as a batch, keeping their input row order.
    fn render_syntax(
        &mut self,
        arguments: &Self::Arguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
