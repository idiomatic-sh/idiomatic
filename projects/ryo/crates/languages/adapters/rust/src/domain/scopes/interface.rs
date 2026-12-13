//! Contract for the `scopes` domain concept.

use super::types::Namelessness;
use ryo_language::Tree;

/// Operations provided by the `scopes` domain concept.
pub(crate) trait ReadScopes {
    /// The nearest function that encloses the element at `at`, itself not counted.
    #[cfg(test)]
    fn enclosing_function(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position>;

    /// The scope that directly encloses the scope at `at`: the nearest function, `impl`, trait or module that holds it, or the module of the
    /// file, which is the root and encloses itself.
    fn enclosing_scope(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> ryo_language::Position;

    /// The owner of the element at `at`: the function that encloses it, or the file.
    fn owner(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId;

    /// Whether the element at `at` is a `fn` that writes no name: what the parser makes of a broken one, which declares nothing.
    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness;
}

/// Stream scopes in source order, one relation per request.
pub(crate) trait Scopes: ReadScopes {
    /// Edges between a lexical scope and its enclosing scope.
    fn scope_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    );
    /// Named functions in source order.
    fn function_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    );
}
