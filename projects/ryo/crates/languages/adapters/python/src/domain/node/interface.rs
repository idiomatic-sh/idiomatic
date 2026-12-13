//! The `node` concept's interface.

use super::types::{Numbered, SyntaxFile, TypedIndex, WalkedAst};
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor;
use ruff_python_ast::{AnyNodeRef, InterpolatedStringElement, Mod, ModExpression};

use ryo_language::{
    ByteSpan, CellWord, Count, Dictionary, FieldCode, FileId, NameText, NodeId, Offset, Position,
    Symbol,
};

/// The `node` concept interface.
pub(crate) trait Node:
    NodeIdentity
    + NodeTraversal
    + IndexNodes
    + NodeRows
    + NodeWords
    + SemanticNodes
    + NodeRange
    + NodeLookup
    + IndexAst
{
    /// Worker bound at provider construction.
    type Writer<I: ryo_language::Instruments>: WriteNode;

    /// The syntax nodes of the file, in id order.
    #[cfg(test)]
    fn typed_nodes<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K, Self>
    where
        K: ryo_language::Instruments;
}

/// Traverse parser nodes in the order used by the syntax table.
pub(crate) trait NodeTraversal: NodePositions {
    /// The field a token fills under the node that holds it: a name's identifier, an operation's operator, a constant's literal, an
    /// interpolation's conversion, the dots of a relative import and the `async` of a comprehension. Every other token fills none.
    #[must_use = "returns a value that should be used by the caller"]
    fn token_field(&self, parent: AnyNodeRef<'_>, kind: TokenKind, named: Token) -> Field;

    /// Visits an element of an f-string or a t-string as the library does, with an interpolation's
    /// format spec entered as the `JoinedStr` node it represents.
    fn visit_element<'a, V>(&self, visitor: &mut V, element: &'a InterpolatedStringElement)
    where
        V: SourceOrderVisitor<'a>;

    /// Appends every pre-order typed node of `module` to `nodes` using the same traversal as `Walker`.
    fn collect_mod_nodes<'t>(&self, module: &'t Mod, nodes: &mut Vec<AnyNodeRef<'t>>);

    /// Appends every pre-order typed node of `exprs` to `nodes` using the same traversal as `Walker`.
    fn collect_expr_nodes<'t>(&self, exprs: &'t [ModExpression], nodes: &mut Vec<AnyNodeRef<'t>>);
}

/// Build the typed index on the first syntax request.
pub(crate) trait IndexAst {
    /// Materializes `TypedIndex` in exact `Walker` pre-order from `ast`.
    #[must_use = "returns the materialized typed node index"]
    fn index_ast<'t>(&self, ast: &'t WalkedAst<'_>) -> TypedIndex<'t>;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteNode {
    /// Emit the complete result of one file request.
    fn identifier_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::IdentifierRow>,
    );
}

/// Translate between syntax positions, table identifiers and keyed relation cells.
pub(crate) trait NodeIdentity {
    /// The id the table gave the node at `place`: the place itself in the file's own tree, counted from its segment's root in an
    /// embedded segment.
    #[must_use = "returns a value that should be used by the caller"]
    fn table_id(&self, segments: &[EmbeddedSite], place: Position) -> Position;

    /// The place of the node the table gave the id `id`: what `table_id` is undone by. None for a token and for an id past the
    /// nodes.
    #[must_use = "returns a value that should be used by the caller"]
    fn place_of_id(&self, tree: TypedTree<'_, '_>, id: Position) -> Option<Position>;

    /// The id a key cell names in the file `file`: none for a cell that is no element's id of this file (the node of another
    /// file, a number, a word). The id may still be past the file's elements: no row is written for it.
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_id(&self, file: FileId, key: CellWord) -> Option<Position>;

    /// The node of the file a key cell names, by its place: none for a cell that is no node of this file (another file's node, a
    /// token, an id past the nodes).
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_place(&self, file: FileId, tree: TypedTree<'_, '_>, key: CellWord)
    -> Option<Position>;
}

/// Convert table offsets and field labels.
pub(crate) trait NodePositions {
    /// Converts a 32-bit element position into a slice index without narrowing or casting.
    #[must_use = "returns a value that should be used by the caller"]
    fn index_of(&self, position: Position) -> Count;

    /// The field code the node table holds for a field: the number of the field in the language's vocabulary, zero for none.
    #[must_use = "returns a value that should be used by the caller"]
    fn field_code(&self, field: Field) -> FieldCode;
}

/// Look up a parser node in walk order.
pub(crate) trait IndexNodes {
    /// The id the walk gave a typed node; none for a node the walk did not open.
    #[must_use = "returns a value that should be used by the caller"]
    fn id_of<'t>(&self, node: impl Into<AnyNodeRef<'t>>) -> Option<Position>;
}

/// Read occurrences in source order and project their row cells.
pub(crate) trait NodeRows {
    /// The syntax nodes of one kind of the language, in id order.
    fn nodes_of_kind<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K, Self>
    where
        K: ryo_language::Instruments;

    /// Where an element is, as a row's span.
    #[must_use = "returns a value that should be used by the caller"]
    fn span_at(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> ByteSpan;

    /// An element as a row's node cell.
    #[must_use = "returns a value that should be used by the caller"]
    fn node_cell(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> NodeId;
}

/// Read and intern source spellings.
pub(crate) trait NodeWords {
    /// The text between two offsets of the file, as it is written; empty where the offsets are no text of the file.
    #[must_use = "returns a value that should be used by the caller"]
    fn text_between<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> NameText<'f>;

    /// The text an element spans, as it is written.
    #[must_use = "returns a value that should be used by the caller"]
    fn written<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> NameText<'f>;

    /// A text as a row's text cell: a word of the file.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;
}

/// Read typed occurrences across embedded segments.
pub(crate) trait SemanticNodes {
    /// A semantic fact uses the public ID even when its typed node lives after a
    /// physical token segment in the table.
    fn semantic_node<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<AnyNodeRef<'f>>;

    /// Iterates every semantic node of `kind` across the file's own tree and embedded segments.
    fn semantic_nodes_of_kind<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K, Self>
    where
        K: ryo_language::Instruments;
}

/// Locate the end of the physical token range.
pub(crate) trait NodeRange {
    /// The id after the last element of the file's own tree: its nodes, then its tokens. The embedded segments follow.
    #[must_use = "returns a value that should be used by the caller"]
    fn own_end(&self, file: &SyntaxFile<'_, impl ryo_language::Instruments>) -> Position;
}

/// Read typed syntax entries and their enclosing scopes.
pub(crate) trait NodeLookup {
    /// Parent position of a typed syntax node, or the position itself at the root.
    #[must_use = "the syntax parent is returned to the reader"]
    fn parent_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position;

    /// The syntax node of the file's own tree a key cell names: none for a cell that is no node of this file's own tree.
    #[must_use = "returns a value that should be used by the caller"]
    fn keyed_node(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: CellWord,
    ) -> Option<Position>;

    /// The typed node of a syntax node id; none for a token and for an id the file does not have.
    #[must_use = "returns a value that should be used by the caller"]
    fn node_at<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<AnyNodeRef<'f>>;

    /// The scope the node `id` is evaluated in, as a table id: the model's `scope_of` over the place the id numbers, the module when
    /// the model holds none.
    fn scope_id(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        scope_of: &[Position],
        id: Position,
    ) -> Position;
}

/// Project node keys without depending on the wider row codec.
pub(crate) trait NodeCells {
    /// Encode the file and position of a node.
    fn encode_node(&self, file: FileId, position: Position) -> NodeId;
    /// Decode the local position of an encoded node.
    fn decode_position(&self, node: NodeId) -> Position;
}
