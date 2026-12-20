//! CSS nodes classified during parsing and projection.
use super::types::{Category, Node, StringRowCandidate};
use ryo_language::StringLiteralRow;

/// Rules of the CSS nodes vocabulary.
pub(crate) trait NodesServicePort: Send + Sync + 'static {
    /// The standard's category of `node`: a rule, a declaration, a component value, or the stylesheet.
    fn category(&self, node: Node) -> Category;

    /// Stream decoded rows, closing each pull before lending its result.
    /// Charge exhaustion once, even if the caller polls the stream again.
    fn emit_owned_string_rows(
        &self,
        candidates: impl Iterator<Item = StringRowCandidate>,
    ) -> impl Iterator<Item = StringLiteralRow>;
}
