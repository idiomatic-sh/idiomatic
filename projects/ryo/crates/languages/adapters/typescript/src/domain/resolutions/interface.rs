//! Contract for resolving plain type names and enclosing declaration holders in TypeScript trees.

use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{NodeId, Position};

/// Operations for type-reference name extraction and holder lookup.
pub(crate) trait Resolutions {
    /// First unqualified identifier child of a `TSTypeReference` at `at`.
    fn plain_type_name(&self, tree: &TypeScriptFile<'_>, at: Position) -> Option<Position>;

    /// Nearest enclosing class, interface, type alias, enum, function, method, or file root.
    fn holder(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId;
}
