//! Contract for the `scopes` domain concept.

use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::types::Kind;
use ryo_language::{NodeId, Position};

/// Operations for resolving Go function/file ownership scopes.
pub(crate) trait Scopes {
    /// Encode the identifier of a node in a scope.
    fn node_id(&self, file: ryo_language::FileId, at: Position) -> NodeId;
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
    /// Stream scope rows from one Go file.
    fn scope_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    );
}
