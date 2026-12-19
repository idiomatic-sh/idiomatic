//! Contract for extracting HTML anchor names from raw HTML spans.

use super::types::{HtmlAnchor, HtmlSpan};

/// Operations extracting HTML anchor labels from raw HTML fragments.
pub(crate) trait LabelsServicePort: Clone + Send + Sync + 'static {
    /// Streams all anchor names in document order with their originating position.
    fn visit_anchors<'a, 'html>(
        &'a self,
        span: HtmlSpan<'html>,
    ) -> impl Iterator<Item = HtmlAnchor<'html>> + 'a
    where
        'html: 'a;
}
