//! Contract for the `implementations` domain concept.

use super::types::Header;
use ryo_language::Tree;

/// Operations provided by the `implementations` domain concept.
pub(crate) trait Implementations {
    /// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
    /// from its `impl` keyword to its body.
    fn implemented(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Header>;
}
