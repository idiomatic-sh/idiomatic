//! Scoped suppression of surviving projections.
use crate::author::types::ByteSlice;
use crate::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use crate::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};

/// Read parsed suppression attributes lazily and decide only whether to publish.
pub trait PolicyServicePort {
    /// Shared file-local suppression data.
    type Facts: Default;
    /// Read policy facts once for a file with surviving candidates.
    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Self::Facts,
    );
    /// Decide on this result without modifying its span.
    fn decide(&self, facts: &Self::Facts, request: SuppressionRequest<'_>) -> Disposition;
}
