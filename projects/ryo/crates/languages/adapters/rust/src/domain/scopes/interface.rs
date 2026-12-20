//! Contract for the `scopes` domain concept.
use super::types::EnclosingFunction;
use super::types::Namelessness;
use crate::domain::file_view::types::FileParts;
use ryo_language::Dictionary;
use ryo_language::FunctionRow;
use ryo_language::NodeId;
use ryo_language::Position;

use ryo_language::ScopeRow;
use ryo_language::author::concepts::element_reads::types::Tree;

/// Operations provided by the `scopes` domain concept.
pub(crate) trait ScopesServicePort {
    /// The nearest function that encloses the element at `at`, itself not counted.
    fn enclosing_function(&self, tree: &Tree<'_>, at: Position) -> EnclosingFunction;

    /// The scope that directly encloses the scope at `at`: the nearest function, `impl`, trait or module that holds it, or the module of the
    /// file, which is the root and encloses itself.
    fn enclosing_scope(&self, tree: &Tree<'_>, at: Position) -> Position;

    /// The owner of the element at `at`: the function that encloses it, or the file.
    fn owner(&self, tree: &Tree<'_>, at: Position) -> NodeId;

    /// Whether the element at `at` is a `fn` that writes no name: what the parser makes of a broken one, which declares nothing.
    fn is_nameless_function(&self, tree: &Tree<'_>, at: Position) -> Namelessness;
    /// Edges between a lexical scope and its enclosing scope.
    fn scope_rows(&self, file: &mut FileParts<'_>) -> impl Iterator<Item = ScopeRow>;
    /// Named functions in source order.
    fn function_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = FunctionRow>;
}
