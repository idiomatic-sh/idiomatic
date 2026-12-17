//! Classify each element after its children.

use ryo_language::Position;

use ryo_language::author::concepts::element_reads::types::Tree;

use ryo_language::author::concepts::shapes::types::ShapeKey;
use ryo_language::author::concepts::shapes::types::ShapeStep;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Encode Rust syntax without consulting a different file.
pub(crate) trait StructuralKeysServicePort {
    /// Classify a parenthesized expression or build a key for this element.
    fn build(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
        key: &mut ShapeKey<'_>,
    ) -> ShapeStep;
}
