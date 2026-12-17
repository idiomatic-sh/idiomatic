//! Resolve the target once and append the import and call in traversal order.
use super::errors::LinkingError;
use super::types::LinkedCall;
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
///
/// # Errors
/// Returns the located diagnostic for an invalid invocation.
/// Resolve the target once and append the import and call in traversal order.
pub trait LinkingServicePort: Send + Sync {
    /// Resolve the target once and append the import and call in traversal order.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn link_call(
        &self,
        source: &QuerySourceId,
        import: &ImportDeclaration,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError>;
}
