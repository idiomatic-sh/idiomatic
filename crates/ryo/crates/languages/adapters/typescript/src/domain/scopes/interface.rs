//! Contract for lexical scope ownership and function declaration names in TypeScript trees.

use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NodeId, Position, Symbol};

/// Operations over lexical environments and declared functions.
pub(crate) trait Scopes {
    /// Whether `kind` introduces a new lexical scope.
    fn opens(&self, kind: Kind) -> LexicalScope;
    /// Nearest enclosing lexical scope position (root owns itself).
    fn enclosing(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position;
    /// File-qualified `NodeId` of the nearest enclosing scope of `at`.
    fn owner(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId;
    /// Whether the function node at `at` is a declaration, method body, or expression.
    fn function_form(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaredness;
    /// Explicit callable name symbol for `at`, or unknown for anonymous functions.
    fn function_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
}
