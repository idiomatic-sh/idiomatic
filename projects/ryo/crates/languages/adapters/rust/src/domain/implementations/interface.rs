//! Contract for the `implementations` domain concept.
use super::types::ImplHeader;
use super::types::UniqueDeclaration;

use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Operations provided by the `implementations` domain concept.
pub(crate) trait ImplementationsServicePort {
    /// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
    /// from its `impl` keyword to its body.
    fn implemented(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> ImplHeader;
    /// Look up a unique struct or enum, indexing declarations on first use.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        name: Symbol,
    ) -> UniqueDeclaration;
}
