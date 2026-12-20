//! The `node` concept's interface.
use super::types::{NodePosition, Numbered, SyntaxFile, TypedIndex, TypedNodes, WalkedAstView};
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor;
use ruff_python_ast::{AnyNodeRef, InterpolatedStringElement, Mod, ModExpression};
use ryo_language::ByteSpan;
use ryo_language::CellWord;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::IdentifierRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;

/// Convert syntax positions and field names to the coordinates used by the file tree.
pub(crate) trait NodeIndexServicePort {
    /// Converts a 32-bit element position into a slice index without narrowing or casting.
    #[must_use = "returns a value that should be used by the caller"]
    fn index_of(&self, position: Position) -> Count;

    /// The field code the node table holds for a field: the number of the field in the language's vocabulary, zero for none.
    #[must_use = "returns a value that should be used by the caller"]
    fn field_code(&self, field: Field) -> FieldCode;
}

/// Read a walked syntax tree and its typed nodes.
pub(crate) trait NodeServicePort: NodeIndexServicePort {
    /// Worker recorder shared by syntax and identifier projections.
    type Recorder: Instruments;
    /// Access the worker recorder without cloning it for individual rows.
    fn instruments(&self) -> &Self::Recorder;
    /// The id the walk gave a typed node; absent for a node the walk did not open.
    #[must_use = "returns a value that should be used by the caller"]
    fn id_of<'t>(&self, node: impl Into<AnyNodeRef<'t>>) -> NodePosition;

    /// The id the table gave the node at `place`: the place itself in the file's own tree, counted from its segment's root in an
    /// embedded segment.
    #[must_use = "returns a value that should be used by the caller"]
    fn table_id(&self, segments: &[EmbeddedSite], place: Position) -> Position;

    /// The place of the node the table gave the id `id`: what `table_id` is undone by. Absent for a token and for an id past the
    /// nodes.
    #[must_use = "returns a value that should be used by the caller"]
    fn place_of_id(&self, tree: TypedTree<'_, '_>, id: Position) -> NodePosition;

    /// The id a key cell names in the file `file`: absent for a cell that is no element's id of this file (the node of another
    /// file, a number, a word). The id may still be past the file's elements: no row is written for it.
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_id(&self, file: FileId, key: CellWord) -> NodePosition;

    /// The node of the file a key cell names, by its place: absent for a cell that is no node of this file (another file's node, a
    /// token, an id past the nodes).
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_place(&self, file: FileId, tree: TypedTree<'_, '_>, key: CellWord) -> NodePosition;

    /// The syntax node of the file's own tree a key cell names: absent for a cell that is no node of this file's own tree.
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_node(&self, file: &SyntaxFile<'_>, key: CellWord) -> NodePosition;

    /// The id after the last element of the file's own tree: its nodes, then its tokens. The embedded segments follow.
    #[must_use = "returns a value that should be used by the caller"]
    fn own_end(&self, file: &SyntaxFile<'_>) -> Position;

    /// The typed node of a syntax node id; absent for a token and for an id the file does not have.
    #[must_use = "returns a value that should be used by the caller"]
    fn node_at<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> FoundNode<'f>;

    /// The syntax nodes of the file, in id order.
    #[cfg(test)]
    fn typed_nodes<'f>(
        &self,
        file: &SyntaxFile<'f>,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, Self>;

    /// The syntax nodes of one kind of the language, in id order.
    fn nodes_of_kind<'f>(
        &self,
        file: &SyntaxFile<'f>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, Self>;

    /// A semantic fact uses the public ID even when its typed node lives after a
    /// physical token segment in the table.
    fn semantic_node<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> FoundNode<'f>;

    /// Iterates every semantic node of `kind` across the file's own tree and embedded segments.
    fn semantic_nodes_of_kind<'f>(
        &self,
        file: &SyntaxFile<'f>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, Self>;

    /// Where an element is, as a row's span.
    #[must_use = "returns a value that should be used by the caller"]
    fn span_at(&self, file: &SyntaxFile<'_>, id: Position) -> ByteSpan;

    /// An element as a row's node cell.
    #[must_use = "returns a value that should be used by the caller"]
    fn node_cell(&self, file: &SyntaxFile<'_>, id: Position) -> NodeId;

    /// The text between two offsets of the file, as it is written; empty where the offsets are no text of the file.
    #[must_use = "returns a value that should be used by the caller"]
    fn text_between<'f>(&self, file: &SyntaxFile<'f>, start: Offset, end: Offset) -> NameText<'f>;

    /// The text an element spans, as it is written.
    #[must_use = "returns a value that should be used by the caller"]
    fn written<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> NameText<'f>;

    /// The field a token fills under the node that holds it: a name's identifier, an operation's operator, a constant's literal, an
    /// interpolation's conversion, the dots of a relative import and the `async` of a comprehension. Every other token fills none.
    #[must_use = "returns a value that should be used by the caller"]
    fn token_field(&self, parent: AnyNodeRef<'_>, kind: TokenKind, named: Token) -> Field;

    /// The scope the node `id` is evaluated in, as a table id: the model's `scope_of` over the place the id numbers, the module when
    /// the model holds none.
    fn scope_id(&self, file: &SyntaxFile<'_>, scope_of: &[Position], id: Position) -> Position;

    /// Bind one source-order visitor before descending through an interpolation.
    type Traversal<'a, 't, V: SourceOrderVisitor<'t> + 'a>: From<(&'a Self, &'a mut V)>
        + InterpolationServicePort<'t>
    where
        Self: 'a;
    /// Bind one spelling policy and destination for an identifier query.
    type Writer<'a, V: NameBatchServicePort + 'a, O: Rows<IdentifierRow> + 'a>: From<(&'a Self, &'a V, &'a mut O)>
        + WriteNodeServicePort
    where
        Self: 'a;
    /// Appends every pre-order typed node of `module` to `nodes` using the same traversal as `Walker`.
    fn collect_mod_nodes<'t>(&self, module: &'t Mod, nodes: &mut TypedNodes<'t>);

    /// Appends every pre-order typed node of `exprs` to `nodes` using the same traversal as `Walker`.
    fn collect_expr_nodes<'t>(&self, exprs: &'t [ModExpression], nodes: &mut TypedNodes<'t>);

    /// Materializes `TypedIndex` in exact `Walker` pre-order from `ast`.
    #[must_use = "returns the materialized typed node index"]
    fn index_ast<'t>(&self, ast: WalkedAstView<'t>) -> TypedIndex<'t>;
}

/// Visit a replacement field and its nested format specification in source order.
pub(crate) trait InterpolationServicePort<'t> {
    /// A format specification enters the tree as a joined string.
    fn visit_element(&mut self, element: &'t InterpolatedStringElement);
}
/// Stream the requested facts in syntax order.
pub(crate) trait WriteNodeServicePort {
    /// Emit the complete result of one file request.
    fn identifier_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary);
}
