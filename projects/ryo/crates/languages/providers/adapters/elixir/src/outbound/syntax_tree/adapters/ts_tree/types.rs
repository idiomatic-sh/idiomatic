//! Nominal types for the pure-Rust iterative flat-preorder Elixir syntax-tree adapter.

use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, PointName};
use ryo_parser::FlatNode;
use ryo_parser_elixir::{
    ElixirCommentSpan, ElixirField, ElixirLexToken, ElixirNodeKind, ElixirOperator,
    ElixirParserStorage,
};

/// Exclusive measurement points owned by the pure-Rust Elixir adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExTreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Single-pass pure-Rust Elixir lexing and flat preorder parsing.
    Parse,
    /// Lazily materialize `#` comments on demand.
    Comments,
    /// Lazily resolve alias-aware qualified names for the file.
    Qualified,
    /// Lazily build Elixir lexical scopes and bindings for the file.
    Bindings,
}

impl From<ExTreePoint> for PointName {
    fn from(point: ExTreePoint) -> Self {
        match point {
            ExTreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            ExTreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            ExTreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            ExTreePoint::Qualified => {
                concat!(module_path!(), stringify!(.), stringify!(qualified)).into()
            }
            ExTreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into `&[FlatNode<ElixirNodeKind, ElixirField>]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExNode(pub(crate) u32);

/// Optional `u32` flat node handle without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeSlot {
    /// Valid flat preorder node handle.
    Present(ExNode),
    /// No matching node present.
    Absent,
}

/// Worker-local bounded reusable parser and lazy comment scratch retained across files.
pub(crate) struct ExTreeStorage {
    /// Standalone pure-Rust flat preorder Elixir parser storage shrunk to fixed caps between files.
    pub(crate) parser: ElixirParserStorage,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
}

impl Debug for ExTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("ExTreeStorage")
            .field("parser_retained_bytes", &self.parser.retained_bytes())
            .field("comments_cap", &self.comments.capacity())
            .finish_non_exhaustive()
    }
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `ExTreeReader::comments`.
    Taken,
}

/// Borrowed full UTF-8 source text of the parsed Elixir file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExSourceText<'ast>(pub(crate) &'ast str);

/// Closure-backed zero-sized factory constructing a per-file `LexicalScopeServicePort`.
pub(super) struct ExScopeFactory<F, S>(pub(super) F, pub(super) PhantomData<fn() -> S>);

impl<F, S> Copy for ExScopeFactory<F, S> where F: Copy {}

impl<F, S> Clone for ExScopeFactory<F, S>
where
    F: Clone,
{
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

/// Lazily constructed Elixir lexical scope service paired with O(1) declaration anchors.
pub(super) struct ExBindings<S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `ExNode`.
    pub(super) anchors: FxHashMap<ByteSpan, ExNode>,
}

/// Input bundle for constructing an `ExTreeReader` via `From`.
pub(super) struct ExTreeInput<'ast, 'a, I, F> {
    /// Borrowed flat preorder AST nodes for this file (guaranteed non-empty and validated).
    pub(super) nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Borrowed 1-to-1 operator tags aligned with `nodes`.
    pub(super) operators: &'ast [ElixirOperator],
    /// Validated root `Source` node at index `0`.
    pub(super) root_node: FlatNode<ElixirNodeKind, ElixirField>,
    /// Borrowed pre-lexed Elixir tokens for this file.
    pub(super) tokens: &'ast [ElixirLexToken],
    /// Borrowed full-source `#` comment spans in byte order.
    pub(super) comment_spans: &'ast [ElixirCommentSpan],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub(super) token_kinds: KindMask,
    /// Validated full UTF-8 source text.
    pub(super) source: ExSourceText<'ast>,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub(super) bom_len: u32,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'a I,
    /// Shared lexical scope service factory.
    pub(super) scope_factory: &'a F,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Internal reason a node-local language fact does not apply to a given node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExFactMiss {
    /// This node kind does not carry the requested property.
    Inapplicable,
    /// Numeric value exceeds the signed 64-bit integer range.
    Overflow,
}

/// Compact byte-span key indexing lazily computed per-file semantic tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ExSpanKey {
    /// Inclusive UTF-8 start byte offset.
    pub(super) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: u32,
}

impl From<ByteSpan> for ExSpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: u32::from(span.start),
            end: u32::from(span.end),
        }
    }
}

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
pub(super) struct ExKeyBuffer(pub(super) String);

/// Resolved qualified name text stored in the lazy per-file table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExQualifiedText(pub(super) Box<str>);

/// Outcome of scanning direct children for a single matching field child.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch {
    /// No matching child seen yet.
    Absent,
    /// Exactly one matching child seen so far.
    Single(ExNode),
}
