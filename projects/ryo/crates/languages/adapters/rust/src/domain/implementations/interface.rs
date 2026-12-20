//! Contract for the `implementations` domain concept.
use super::types::ImplHeader;
use super::types::UniqueDeclaration;

use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Position;

/// Operations provided by the `implementations` domain concept.
pub(crate) trait ImplementationsServicePort {
    /// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
    /// from its `impl` keyword to its body.
    fn implemented(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> ImplHeader;
    /// Look up a unique struct or enum, indexing declarations on first use.
    fn declared_once(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        name: RustSpelling,
    ) -> UniqueDeclaration;
}
