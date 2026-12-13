//! The `model_declarations` concept's interface.

use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::types::{LexicalModel, ScopeRedirect, TypedTree};
use crate::domain::model_names::types::NameCode;
use ryo_language::Position;

/// The `model_declarations` concept interface.
pub(crate) trait ModelDeclarations: BindingScopes {
    /// Whole-file declaration pass. Its lexical input controls statement traversal, separate from binding lookup.
    type Builder<I: ryo_language::Instruments, L: ModelLexical, C: BindingScopes>: BuildDeclarations;

    /// The scope whose namespace the node `at` binds in, before any `global` or `nonlocal`: a named expression's target binds
    /// outside the comprehensions around it.
    #[must_use = "returns a value that should be used by the caller"]
    fn lexical_scope(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> Position;

    /// The nearest function around the scope `scope`; the module when there is none.
    #[must_use = "returns a value that should be used by the caller"]
    fn function_around(&self, model: &LexicalModel, scope: Position) -> Position;

    /// Where the scope `scope` says the name `name` is bound instead of in itself, when a `global` or `nonlocal` of it says so.
    #[must_use = "returns a value that should be used by the caller"]
    fn redirect_of(
        &self,
        model: &LexicalModel,
        scope: Position,
        name: NameCode,
    ) -> Option<ScopeRedirect>;

    /// The scope whose namespace holds the name `name` when the scope `scope` binds it.
    #[must_use = "returns a value that should be used by the caller"]
    fn redirected(&self, model: &LexicalModel, scope: Position, name: NameCode) -> Position;
}

/// Builds the file's declarations model.
pub(crate) trait BuildDeclarations {
    /// Records the file's declarations and its deletions, once every node's scope and name are known.
    fn build(&self, model: &mut LexicalModel, tree: TypedTree<'_, '_>);
}

/// Lookup needed by whole-file declarations builders.
pub(crate) trait BindingScopes {
    /// The scope whose namespace the node `at` binds the name `name` in.
    #[must_use = "returns a value that should be used by the caller"]
    fn binding_scope(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> Position;
}
