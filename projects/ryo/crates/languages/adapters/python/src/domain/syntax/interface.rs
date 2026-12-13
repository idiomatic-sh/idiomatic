//! Syntax classification used by expression row projections.

use crate::domain::nodes::types::Category;
use ryo_language::KindBits;

/// Classify syntax elements using the selected Python grammar.
pub(crate) trait Syntax {
    /// Register the grammar vocabulary in table order.
    ///
    /// The parser writes the codes produced by `kind_bits`. For every Python kind,
    /// the entry at that code must be `kind_name(kind)`. Substitutes may change
    /// category policy but must preserve this mapping and the walk's `kind_of` inverse.
    fn names(&self) -> ryo_language::WalkKinds;
    /// Decode the table kind and classify its node, token or extra.
    fn category_of(&self, bits: KindBits) -> Category;
}
