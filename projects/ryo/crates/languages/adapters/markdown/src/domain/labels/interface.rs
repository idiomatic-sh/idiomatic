//! Contract for extracting HTML anchor names from raw HTML spans.

use super::types::{AnchorText, HtmlSpan};
use ryo_language::Position;

/// Operations extracting HTML anchor labels from raw HTML fragments.
pub(crate) trait Labels {
    /// Streams all anchor names in document order with their originating position.
    fn visit_anchors<'a>(
        &self,
        spans: impl Iterator<Item = HtmlSpan<'a>>,
        visit: impl FnMut(Position, AnchorText<'a>),
    );
}
