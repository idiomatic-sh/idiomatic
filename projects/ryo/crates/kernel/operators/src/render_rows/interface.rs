//! Render syntax through the caller's selected provider.
use crate::operator_catalog::errors::OperatorFault;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;

/// Renders syntax with the caller’s per-file resources.
pub trait RenderRowsServicePort {
    /// Yield exactly one outcome or error per request in submission order.
    /// Render on demand so a rejected row leaves later requests untouched.
    /// The operator stops at the first error and discards the batch.
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>>;
}
