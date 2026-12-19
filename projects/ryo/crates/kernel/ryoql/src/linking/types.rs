//! Runtime data for module expansion.
use super::errors::LinkingError;
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use std::sync::Arc;

/// Source span and module selected by the linker, deferring invalid targets until alias checking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportTarget {
    /// Import span in the declaring source.
    pub span: QuerySpan,
    /// Target module or the original resolution failure.
    pub target: Result<QuerySourceId, LinkingError>,
}
/// Target and complete trace for a call crossing a module boundary.
#[derive(Debug)]
pub struct LinkedCall {
    /// Resolved module identity.
    pub target: QuerySourceId,
    /// Import and invocation sites from the root through this call.
    pub trace: Arc<[QueryTraceSite]>,
}

/// Source and import whose target must be resolved.
pub(crate) struct ImportSource<'a> {
    /// Source document declaring the import.
    pub source: &'a QuerySourceId,
    /// Import declaration identifying the target.
    pub import: &'a ImportDeclaration,
}
/// Crate-internal wrapper for a located [`LinkingError`] built from [`LinkRefusal`].
pub(crate) struct LinkFailure(pub(crate) LinkingError);

/// The source location and cause of a refusal.
pub(crate) struct LinkRefusal<'a, T> {
    /// Document containing the refusal.
    pub source_id: &'a QuerySourceId,
    /// Byte range in the original source.
    pub span: QuerySpan,
    /// Import and call path from the root.
    pub trace: &'a [QueryTraceSite],
    /// Explanation of the refusal.
    pub message: T,
}
