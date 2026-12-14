//! Contract for extracting HTML anchor names from raw HTML spans.

use super::types::{AnchorText, HtmlSpan};
use ryo_language::Position;

/// Operations extracting HTML anchor labels from raw HTML fragments.
pub(crate) trait LabelsServicePort: Clone + Send + Sync + 'static {
    /// Streams all anchor names in document order with their originating position.
    fn visit_anchors<'a, Output>(
        &self,
        spans: impl Iterator<Item = HtmlSpan<'a>>,
        output: &mut Output,
        visit: impl FnMut(&mut Output, Position, AnchorText<'a>),
    );
}
