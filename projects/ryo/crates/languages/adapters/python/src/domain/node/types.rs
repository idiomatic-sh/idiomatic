//! The types of the `node` concept: the parser's own tree of one file, read in place. A syntax node has the id the walk gave it as it
//! opened (pre-order, from zero), which the walk also keeps in the parser's own node index, so a typed child answers its id; the
//! typed node of each id is kept beside the engine's node table.
use crate::domain::labels::types::Field;
use crate::domain::model::types::TextBuffer;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use ruff_python_ast::{AnyNodeRef, Expr, Mod, ModExpression};
use ryo_language::Count;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::types::SyntaxCompleteness;

/// Whether the parser read the whole file, and whether its lexer did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wholeness {
    /// Whether every statement was parsed: incomplete once the parser or the language refuses a part of the file.
    pub(crate) syntax: SyntaxCompleteness,
    /// Whether every token was read: a refusal over a complete token stream leaves the tokens whole.
    pub(crate) lexical: SyntaxCompleteness,
}

/// What the syntax adapter lends once it has walked a file into the node table, while its parse lives.
#[derive(Debug)]
pub(crate) struct WalkedTree<'t> {
    /// The typed node of each syntax node, by its id.
    pub(crate) nodes: TypedNodes<'t>,
    /// The parent of each syntax node, by its id; the root is its own.
    pub(crate) parents: Vec<Position>,
    /// Where the subtree of each syntax node ends, by its id: the id after its last descendant.
    pub(crate) ends: Vec<Position>,
    /// Whether the module postpones the evaluation of its annotations.
    pub(crate) annotations: BindingAnnotationTiming,
    /// What a declaration without a value does to its name: binds it in a stub.
    pub(crate) declarations: AnnotatedDeclarations,
    /// The string literals the walk met since it last asked which of them are type expressions.
    pub(crate) strings: Vec<StringSite>,
    /// The imported names the walk met: the places of the aliases of the file's import statements.
    pub(crate) imports: Vec<Position>,
    /// The embedded segments written so far, in the order they were written.
    pub(crate) segments: Vec<EmbeddedSite>,
    /// The text the parser read: the file's own bytes when they are UTF-8.
    pub(crate) text: NameText<'t>,
    /// Whether the file was read whole.
    pub(crate) completeness: Wholeness,
}

/// One walked file as a filler reads it: the engine's node table, the typed node of each syntax node and the text.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SyntaxFile<'f> {
    /// The node table the walk wrote.
    pub(crate) table: &'f FileColumns,
    /// The typed node of each syntax node of the file's own tree, by its id.
    pub(crate) nodes: &'f [AnyNodeRef<'f>],
    /// Every typed node by its place, with its parent and the end of its subtree: the file's own tree, then the nodes of each
    /// embedded segment.
    pub(crate) tree: TypedTree<'f, 'f>,
    /// The text the parser read.
    pub(crate) text: NameText<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// Whether the file was read whole.
    pub(crate) completeness: Wholeness,
}

/// A syntax node of a walked file: its id and its typed node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Numbered<'f> {
    /// The id the walk gave it.
    pub(crate) id: Position,
    /// The parser's node.
    pub(crate) node: AnyNodeRef<'f>,
}

/// A child of a node and the field it fills, as the typed node says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ChildField<'t> {
    /// The child.
    pub(crate) child: AnyNodeRef<'t>,
    /// The field it fills.
    pub(crate) field: Field,
}

/// A node where it stands: what the fields of its children are read from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed<'t> {
    /// The node.
    pub(crate) node: AnyNodeRef<'t>,
    /// The field the node itself fills.
    pub(crate) field: Field,
    /// Its parent; none for the root.
    pub(crate) parent: Option<AnyNodeRef<'t>>,
}

/// Where a string literal stands, as its syntax alone says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnnotationSeed {
    /// In an annotation: of a parameter, of a return, of an annotated assignment; or in a string already read as a type.
    Annotation,
    /// Anywhere else: a type expression only where a typing form above it says so.
    Candidate,
}

/// A string literal the walk met, with where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StringSite {
    /// The place of the string literal.
    pub(crate) at: Position,
    /// Where it stands.
    pub(crate) seed: AnnotationSeed,
}

/// Reusable per-worker buffers handed to the syntax adapter and returned after each file.
#[derive(Clone, Debug, Default)]
pub(crate) struct WalkBuffers {
    /// Parent position per syntax node.
    pub(crate) parents: Vec<Position>,
    /// Subtree end position per syntax node.
    pub(crate) ends: Vec<Position>,
    /// String literal sites collected per round.
    pub(crate) strings: Vec<StringSite>,
    /// Imported alias positions.
    pub(crate) imports: Vec<Position>,
    /// Embedded annotation segments.
    pub(crate) segments: Vec<EmbeddedSite>,
    /// Open node end offsets during syntax walking.
    pub(crate) open_ends: Vec<Offset>,
    /// Reusable host list for string-annotation expansion rounds.
    pub(crate) hosts: crate::domain::string_annotations::types::HostPositions,
}

/// Completed syntax AST lent after walking a file, with token streams and temporary walk buffers
/// already dropped so typed node indexing can be materialized lazily on demand.
#[derive(Debug)]
pub(crate) struct WalkedAst {
    /// Parsed module syntax (tokens already dropped); `None` only in syntax-port fakes.
    pub(crate) module: Option<Mod>,
    /// Parsed embedded string-annotation expressions in segment order (tokens already dropped).
    pub(crate) embedded: Vec<ModExpression>,
    /// Total syntax node count across module and embedded segments.
    pub(crate) node_count: Count,
    /// The parent of each syntax node, by its id; the root is its own.
    pub(crate) parents: Vec<Position>,
    /// Where the subtree of each syntax node ends, by its id.
    pub(crate) ends: Vec<Position>,
    /// The embedded segments written, in the order they were written.
    pub(crate) segments: Vec<EmbeddedSite>,
    /// Whether the module postpones the evaluation of its annotations.
    pub(crate) annotations: BindingAnnotationTiming,
    /// What a declaration without a value does to its name: binds it in a stub.
    pub(crate) declarations: AnnotatedDeclarations,
    /// Byte-preserving replacement text only for malformed UTF-8. Valid input stays borrowed from the request.
    pub(crate) recovered: Option<TextBuffer>,
    /// Whether the file was read whole.
    pub(crate) completeness: Wholeness,
}

/// Immutable borrowed view of a walked AST's syntax trees for lazy typed-node indexing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkedAstView<'t> {
    /// Parsed module syntax; `None` only in syntax-port fakes.
    pub(crate) module: Option<&'t Mod>,
    /// Parsed embedded string-annotation expressions in segment order.
    pub(crate) embedded: &'t [ModExpression],
    /// Total syntax node count across module and embedded segments.
    pub(crate) node_count: Count,
}

impl<'t> From<&'t WalkedAst> for WalkedAstView<'t> {
    fn from(ast: &'t WalkedAst) -> Self {
        Self {
            module: ast.module.as_ref(),
            embedded: &ast.embedded,
            node_count: ast.node_count,
        }
    }
}

/// Pre-order typed node index materialized lazily from `WalkedAst` when a filler reads typed AST.
#[derive(Debug)]
pub(crate) struct TypedIndex<'t> {
    /// The typed node of each syntax node, by its id (module followed by each embedded segment).
    pub(crate) nodes: Vec<AnyNodeRef<'t>>,
}

/// Operations selected for one worker.
pub(crate) struct TokenInputs<N, Voc, Q> {
    /// Selected lookup.
    pub(crate) lookup: Q,
    /// Selected spelling.
    pub(crate) spelling: Voc,
    /// Selected nodes.
    pub(crate) nodes: N,
}

/// Outcome of locating a syntax node position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum NodePosition {
    /// A syntax node position was resolved.
    Present(Position),
    /// No syntax node position exists for the query.
    Absent,
}

impl From<Option<Position>> for NodePosition {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<NodePosition> for Option<Position> {
    fn from(value: NodePosition) -> Self {
        match value {
            NodePosition::Present(position) => Some(position),
            NodePosition::Absent => None,
        }
    }
}

/// Outcome of resolving a typed AST node reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FoundNode<'f> {
    /// A typed syntax node was resolved.
    Present(AnyNodeRef<'f>),
    /// No typed syntax node exists for the query.
    Absent,
}

impl<'f> From<Option<AnyNodeRef<'f>>> for FoundNode<'f> {
    fn from(value: Option<AnyNodeRef<'f>>) -> Self {
        match value {
            Some(node) => Self::Present(node),
            None => Self::Absent,
        }
    }
}

impl<'f> From<FoundNode<'f>> for Option<AnyNodeRef<'f>> {
    fn from(value: FoundNode<'f>) -> Self {
        match value {
            FoundNode::Present(node) => Some(node),
            FoundNode::Absent => None,
        }
    }
}

/// Reusable buffer of pre-order typed syntax nodes.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TypedNodes<'t>(pub Vec<AnyNodeRef<'t>>);

impl<'t> std::ops::Deref for TypedNodes<'t> {
    type Target = Vec<AnyNodeRef<'t>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for TypedNodes<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Reusable buffer of child nodes paired with their grammar fields.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ChildFields<'t>(pub Vec<ChildField<'t>>);

impl<'t> std::ops::Deref for ChildFields<'t> {
    type Target = Vec<ChildField<'t>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ChildFields<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Optional child expression passed to expression-field placement helpers.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OptionalExpr<'t> {
    /// A child expression is present.
    Present(&'t Expr),
    /// No child expression is present.
    Absent,
}

impl<'t> From<Option<&'t Expr>> for OptionalExpr<'t> {
    fn from(value: Option<&'t Expr>) -> Self {
        match value {
            Some(expr) => Self::Present(expr),
            None => Self::Absent,
        }
    }
}
