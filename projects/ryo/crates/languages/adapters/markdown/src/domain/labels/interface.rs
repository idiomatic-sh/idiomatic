//! Contract for extracting HTML anchor names from raw HTML spans.

use super::types::{AnchorText, HtmlText};

/// Operations extracting HTML anchor labels from raw HTML fragments.
pub(crate) trait Labels {
    /// Iterates the anchor names defined by `html`, in document order.
    fn anchors_in<'a>(&self, html: HtmlText<'a>) -> impl Iterator<Item = AnchorText<'a>>;
}
