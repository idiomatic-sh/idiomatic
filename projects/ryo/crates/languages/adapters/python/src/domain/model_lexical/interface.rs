//! The `model_lexical` concept's interface.

use super::types::{ImportOrigin, LexicalModel, NodeClass, ScopeForm, SyntaxForm, TypedTree};
use crate::domain::model_names::interface::InternNames;
use crate::domain::model_names::types::{NameCode, NameTable};
use ruff_python_ast::AnyNodeRef;
use ryo_language::{ByteSpan, Count, Position};

/// The `model_lexical` concept interface.
pub(crate) trait ModelLexical {
    /// Whole-file writer with the provider's selected interner.
    type Builder<I: ryo_language::Instruments, N: InternNames>: BuildLexical;

    /// Converts a node position to a slice index.
    #[must_use = "the caller indexes into per-node vectors with this offset"]
    fn index_of(&self, at: Position) -> Count;

    /// The id of a node reached in place (a typed child), through the node index the walk wrote.
    #[must_use = "returns a value that should be used by the caller"]
    fn id_of<'a>(&self, node: impl Into<AnyNodeRef<'a>>) -> Position;

    /// The parent of the node `at`; the root's is itself.
    #[must_use = "returns a value that should be used by the caller"]
    fn parent_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position;

    /// Where the subtree of the node `at` ends: the place after its last descendant.
    #[must_use = "returns a value that should be used by the caller"]
    fn subtree_end_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position;

    /// The bytes the node `at` is written in, as the parser read them.
    #[must_use = "returns a value that should be used by the caller"]
    fn span_of(&self, tree: TypedTree<'_, '_>, at: Position) -> ByteSpan;

    /// The parser's node of the id `at`.
    #[must_use = "returns a value that should be used by the caller"]
    fn node_at<'a>(&self, tree: TypedTree<'_, 'a>, at: Position) -> Option<AnyNodeRef<'a>>;

    /// The entry of a per-node column for `at`; the column's default past its end.
    #[must_use = "returns a value that should be used by the caller"]
    fn entry<T>(&self, column: &[T], at: Position) -> T
    where
        T: Copy + Default;

    /// Writes the entry of a per-node column for `at`.
    fn put<T>(&self, column: &mut [T], at: Position, value: T);

    /// The scope the node `at` is evaluated in.
    #[must_use = "returns a value that should be used by the caller"]
    fn scope_at(&self, model: &LexicalModel, at: Position) -> Position;

    /// The name the node `at` carries; the code of no name when it carries none.
    #[must_use = "returns a value that should be used by the caller"]
    fn name_of(&self, model: &LexicalModel, at: Position) -> NameCode;

    /// How a node of the class `class` opens a namespace, when it opens one.
    #[must_use = "returns a value that should be used by the caller"]
    fn scope_form(&self, class: NodeClass) -> Option<ScopeForm>;

    /// Whether a node of the class `class` is a statement, an expression or neither.
    #[must_use = "returns a value that should be used by the caller"]
    fn syntax_form(&self, class: NodeClass) -> SyntaxForm;

    /// Record one node, including its import origin when it is an alias. The caller interns
    /// names before opening each node and visits earlier positions, including the parent, first.
    fn opened(
        &self,
        model: &mut LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
        origin: Option<ImportOrigin>,
    );
}

/// Builds the file's lexical model.
pub(crate) trait BuildLexical {
    /// The name the node carries, interned: a name's identifier, an attribute's attribute, an identifier's text; the code of no
    /// name for every other node. The walk calls it as each node opens.
    fn named(&self, names: &mut NameTable, node: AnyNodeRef<'_>) -> NameCode;

    /// Builds the lexical part of the model and its name table directly from `tree` on demand,
    /// reusing existing vector capacities across files.
    fn build(&self, model: &mut LexicalModel, names: &mut NameTable, tree: TypedTree<'_, '_>);
}
