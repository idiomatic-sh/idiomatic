//! Append the resolved import and call in traversal order.
use super::errors::LinkingError;
use super::types::{ImportTarget, LinkedCall};
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
/// Append the resolved import and call in traversal order.
pub trait LinkingServicePort: Send + Sync {
    /// Resolve an import once for all validation, binding and expansion phases.
    fn resolve_import(&self, source: &QuerySourceId, import: &ImportDeclaration) -> ImportTarget;
    /// Append the resolved import and call in traversal order, retaining the selected target.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn link_call(
        &self,
        source: &QuerySourceId,
        import: &ImportTarget,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError>;
}
