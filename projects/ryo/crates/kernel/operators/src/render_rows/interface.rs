//! Render syntax through the caller's selected provider.
use crate::operator_catalog::errors::OperatorFault;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;

/// Renders syntax with the caller’s per-file resources.
pub trait RenderRowsServicePort {
    /// Supply each request’s outcome in the submitted order.
    ///
    /// # Errors
    /// Returns an error if rendering fails or the row consumer rejects a result.
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>;
}
