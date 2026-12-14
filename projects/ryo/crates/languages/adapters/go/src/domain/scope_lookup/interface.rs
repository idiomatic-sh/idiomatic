//! Contract for the `scope_lookup` domain concept.

use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::types::Kind;
use ryo_language::{NodeId, Position};

/// Operations for resolving Go function/file ownership scopes.
pub(crate) trait ScopeLookupServicePort {
    /// Reports whether `kind` opens a Go scope (`FuncDecl` or `FuncLit`).
    fn scopeness(&self, kind: Kind) -> Scopeness;
    /// Returns the nearest enclosing function/literal position, or the file root.
    fn enclosing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;
    /// Returns the `NodeId` of the enclosing scope of `at`.
    fn owner(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position) -> NodeId;
    /// Returns the `NodeId` of the scope enclosing the scope at `at` (root encloses itself).
    fn scope_owner(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;
}
