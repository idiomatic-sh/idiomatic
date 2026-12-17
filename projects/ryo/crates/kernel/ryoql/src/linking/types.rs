//! Runtime data for module expansion.
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use std::sync::Arc;
/// Target and complete trace for a call crossing a module boundary.
pub struct LinkedCall {
    /// Resolved module identity.
    pub target: QuerySourceId,
    /// Import and invocation sites from the root through this call.
    pub trace: Arc<[QueryTraceSite]>,
}

/// Source and import whose target must be resolved.
pub(crate) struct ImportSource<'a> {
    pub source: &'a QuerySourceId,
    pub import: &'a ImportDeclaration,
}
/// The source location and cause of a refusal.
pub(crate) struct Refusal<'a, T> {
    pub source_id: &'a QuerySourceId,
    pub span: QuerySpan,
    pub trace: &'a [QueryTraceSite],
    pub message: T,
}
