//! The types of the `node` concept: the parser's own tree of one file, read in place. A syntax node has the id the walk gave it as it
//! opened (pre-order, from zero), which the walk also keeps in the parser's own node index, so a typed child answers its id; the
//! typed node of each id is kept beside the engine's node table.

use crate::domain::labels::types::Field;
use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use ruff_python_ast::AnyNodeRef;
use ryo_language::{FileId, FileTree, FileTreeWriter, NameText, Position, SyntaxCompleteness};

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
    pub(crate) nodes: Vec<AnyNodeRef<'t>>,
    /// The parent of each syntax node, by its id; the root is its own.
    pub(crate) parents: Vec<Position>,
    /// Where the subtree of each syntax node ends, by its id: the id after its last descendant.
    pub(crate) ends: Vec<Position>,
    /// Whether the module postpones the evaluation of its annotations.
    pub(crate) annotations: BindingAnnotationTiming,
    /// What a declaration without a value does to its name: binds it in a stub.
    pub(crate) declarations: crate::domain::model::types::AnnotatedDeclarations,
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
#[derive(Debug)]
pub(crate) struct SyntaxFile<'f, I> {
    /// The node table the walk wrote.
    pub(crate) table: &'f FileTree<I>,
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
impl<I> Copy for SyntaxFile<'_, I> {}
impl<I> Clone for SyntaxFile<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// A syntax node of a walked file: its id and its typed node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Numbered<'f> {
    /// The id the walk gave it.
    pub(crate) id: Position,
    /// The parser's node.
    pub(crate) node: AnyNodeRef<'f>,
}

/// A child of a node and the field it fills, as the typed node says it.
#[derive(Clone, Copy, Debug)]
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
    pub(crate) open_ends: Vec<ryo_language::Offset>,
    /// Reusable host list for string-annotation expansion rounds.
    pub(crate) hosts: Vec<Position>,
}

/// What a walk hands its caller, and what it asks of it.
#[derive(Debug)]
pub(crate) enum Walked<'b, 'w, 't, I> {
    /// The tree so far, with the strings the walk met since it last asked: the caller answers the places of those the language
    /// reads as type expressions, and the walk embeds the expression of each that parses as one.
    Strings(&'b WalkedTree<'t>),
    /// The whole syntax AST, whose table the builder holds, lent after token streams and walk
    /// temporaries have been dropped: the caller reads it and answers nothing.
    Whole(&'b mut FileTreeWriter<'w, I>, &'b WalkedAst<'t>),
}

/// Completed syntax AST lent after walking a file, with token streams and temporary walk buffers
/// already dropped so typed node indexing can be materialized lazily on demand.
#[derive(Debug)]
pub(crate) struct WalkedAst<'t> {
    /// Parsed module syntax (tokens already dropped); `None` only in syntax-port fakes.
    pub(crate) module: Option<ruff_python_ast::Mod>,
    /// Parsed embedded string-annotation expressions in segment order (tokens already dropped).
    pub(crate) embedded: Vec<ruff_python_ast::ModExpression>,
    /// Total syntax node count across module and embedded segments.
    pub(crate) node_count: ryo_language::Count,
    /// The parent of each syntax node, by its id; the root is its own.
    pub(crate) parents: Vec<Position>,
    /// Where the subtree of each syntax node ends, by its id.
    pub(crate) ends: Vec<Position>,
    /// The embedded segments written, in the order they were written.
    pub(crate) segments: Vec<EmbeddedSite>,
    /// Whether the module postpones the evaluation of its annotations.
    pub(crate) annotations: BindingAnnotationTiming,
    /// What a declaration without a value does to its name: binds it in a stub.
    pub(crate) declarations: crate::domain::model::types::AnnotatedDeclarations,
    /// The text the parser read: the file's own bytes when they are UTF-8.
    pub(crate) text: NameText<'t>,
    /// Whether the file was read whole.
    pub(crate) completeness: Wholeness,
}

/// Pre-order typed node index materialized lazily from `WalkedAst` when a filler reads typed AST.
#[derive(Debug)]
pub(crate) struct TypedIndex<'t> {
    /// The typed node of each syntax node, by its id (module followed by each embedded segment).
    pub(crate) nodes: Vec<AnyNodeRef<'t>>,
}

/// Pre-order visitor state appending typed nodes into a caller-provided vector.
#[derive(Debug)]
pub(super) struct NodeCollector<'t, 'v> {
    /// Destination vector of pre-order typed nodes.
    pub nodes: &'v mut Vec<AnyNodeRef<'t>>,
}

/// Project identifier rows for physical and embedded syntax.
#[derive(Debug)]
pub(crate) struct IdentifierWriter<I, N> {
    /// Node projections chosen by the provider.
    pub(crate) nodes: N,
    /// Recording kit for the worker.
    pub(crate) instruments: I,
}

/// Node identities and vocabulary selected together for syntax projections.
#[derive(Clone, Debug)]
pub(crate) struct RowProjection<N, W> {
    /// File-local node identities and spans.
    pub(crate) nodes: N,
    /// Interned vocabulary chosen for this worker.
    pub(crate) names: W,
}
