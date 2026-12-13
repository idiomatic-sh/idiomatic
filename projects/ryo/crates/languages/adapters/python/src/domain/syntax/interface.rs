//! Syntax classification used by expression row projections.

use crate::domain::nodes::types::Category;
use ryo_language::KindBits;

/// Classify syntax elements using the selected Python grammar.
pub(crate) trait Syntax {
    /// Decode the table kind and classify its node, token or extra.
    fn category_of(&self, bits: KindBits) -> Category;
}
