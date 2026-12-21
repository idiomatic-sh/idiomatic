//! Classify each element after its children.

use crate::domain::model::types::RustShapeClass;
use crate::domain::syntax::types::LiteralBuffer;
use ryo_language::Position;

use crate::domain::file_view::types::RustTree;

use ryo_language::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
use ryo_language::author::concepts::shapes::types::ShapeStep;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Encode Rust syntax without consulting a different file.
pub(crate) trait StructuralKeysServicePort {
    /// Classify a parenthesized expression or build a key for this element.
    fn build(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut Symbols,
        at: Position,
        key: &mut RetainedKeyIndex<Position, ShapeWord>,
        classes: &[RustShapeClass],
        buffer: &mut LiteralBuffer,
    ) -> ShapeStep;
}
