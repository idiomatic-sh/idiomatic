//! Domain-neutral typed wrappers for the standalone `ryo_parser_haskell` adapter.

use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, FieldCode, KindBits, NameText, Offset};
use ryo_parser::{FlatNode, ParserStorageServicePort as _};
use ryo_parser_haskell::{
    HaskellCommentSpan, HaskellField, HaskellLexToken, HaskellNodeKind, HaskellParserStorage,
};

/// Contiguous 16-byte flat preorder Haskell AST node produced by `ryo_parser_haskell`.
pub(super) type HsFlatNode = FlatNode<HaskellNodeKind, HaskellField>;

/// Opaque 4-byte handle indexing into a validated `&[HsFlatNode]` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HsNode(pub(crate) u32);

/// Outcome of looking up one direct child node inside `&[HsFlatNode]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeSlot {
    /// Matching child found at preorder index.
    Present(HsNode),
    /// No child occupies the requested position or field.
    Absent,
}

/// Outcome of scanning direct children for a unique field match.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch {
    /// No child matching the field has been seen yet.
    Absent,
    /// Exactly one matching child has been seen so far.
    Single(HsNode),
}

/// Result of direct operator lookup on a Haskell production.
#[derive(Clone, Copy, Debug)]
pub(super) enum OperatorLookup {
    /// Production has no direct operator child.
    Absent,
    /// Production owns a direct operator node or keyword token.
    Found {
        /// Vocabulary `KindBits` of the operator node or token.
        kind: KindBits,
        /// Grammar field role (`Operator`, `Minus`, or `Associativity`).
        field: FieldCode,
        /// UTF-8 byte span of the operator.
        span: ByteSpan,
    },
}

/// Whether a leaf AST node also emits a direct lexical token for its own span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafToken {
    /// No synthetic leaf token.
    Absent,
    /// Emit a direct significant token with this vocabulary kind.
    Present(KindBits),
}

/// Worker-local bounded parser and analysis scratch retained across Haskell files.
pub(crate) struct TsTreeStorage {
    /// Reusable standalone `ryo_parser_haskell` flat preorder parser buffers.
    pub(crate) parser: HaskellParserStorage,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

impl Debug for TsTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("TsTreeStorage")
            .field("parser_retained", &self.parser.retained_capacity())
            .field("comments_cap", &self.comments.capacity())
            .field("diagnostics_cap", &self.diagnostics.capacity())
            .finish_non_exhaustive()
    }
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `TsTreeReader::comments`.
    Taken,
}

/// Borrowed UTF-8 source text of the parsed Haskell file.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'ast>(pub(super) &'ast str);

/// Category of a Haskell lexical binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingCategory {
    /// Top-level or local function definition.
    Function,
    /// Pattern or value binding (`let` / `where` / top-level `bind`).
    Variable,
    /// Function, lambda, or case-alternative parameter pattern.
    Parameter,
    /// Monadic `do` or comprehension generator binding (`x <- e`).
    Generator,
}

impl From<BindingCategory> for NameText<'static> {
    fn from(category: BindingCategory) -> Self {
        NameText::from(match category {
            BindingCategory::Function => "function",
            BindingCategory::Variable => "variable",
            BindingCategory::Parameter => "parameter",
            BindingCategory::Generator => "generator",
        })
    }
}

/// Pure binding action emitted by the Haskell AST collector and replayed into `LexicalScopeServicePort`.
pub(super) enum ScopeAction<'ast> {
    /// Enter a new nested lexical scope with this span.
    PushScope(ByteSpan),
    /// Leave the active lexical scope.
    PopScope,
    /// Record an AST node's owning lexical scope.
    RecordNodeScope(ByteSpan),
    /// Declare a binding in the active scope and bind its declaration anchor node.
    Declare {
        /// Identifier text.
        name: &'ast str,
        /// Haskell declaration category.
        category: BindingCategory,
        /// Span of the identifier token.
        decl_span: ByteSpan,
        /// Span of the declaration anchor node.
        node_span: ByteSpan,
        /// Canonical AST anchor node for O(1) `semantic_edge`.
        anchor: HsNode,
    },
    /// Record a variable read when the span is not already a declaration anchor.
    ReadIfUndeclared {
        /// Identifier text.
        name: &'ast str,
        /// Occurrence span.
        span: ByteSpan,
        /// Whether the name is exported by `Prelude`.
        builtin: BuiltinStatus,
    },
}

/// Lazily constructed Haskell lexical scope service paired with O(1) declaration anchors.
pub(super) struct HsBindings<S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `HsNode`.
    pub(super) anchors: FxHashMap<ByteSpan, HsNode>,
}

/// Per-file parse outputs passed into `SyntaxTreeViewServicePort::view`.
pub(super) struct TsParseView<'ast> {
    /// Validated flat preorder Haskell AST nodes for this file.
    pub(super) nodes: &'ast [HsFlatNode],
    /// Pre-lexed Haskell tokens for this file.
    pub(super) tokens: &'ast [HaskellLexToken],
    /// Comment, haddock, pragma, and CPP spans in byte order.
    pub(super) comment_spans: &'ast [HaskellCommentSpan],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub(super) token_kinds: KindMask,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Input bundle for constructing a `TsTreeReader` via `From`.
pub(super) struct TsTreeInput<'ast, I, G, F, S> {
    /// Validated flat preorder Haskell AST nodes for this file.
    pub(super) nodes: &'ast [HsFlatNode],
    /// Pre-lexed Haskell tokens for this file.
    pub(super) tokens: &'ast [HaskellLexToken],
    /// Comment, haddock, pragma, and CPP spans in byte order.
    pub(super) comment_spans: &'ast [HaskellCommentSpan],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub(super) token_kinds: KindMask,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Field-code service.
    pub(super) nodes_port: &'ast G,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    pub(super) scope_factory: &'ast F,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
    /// Marker tying the concrete `LexicalScopeServicePort` type.
    pub(super) scope_marker: PhantomData<fn() -> S>,
}

/// Internal reason a node-local language fact does not apply to a given node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// This node kind does not carry the requested property.
    Inapplicable,
    /// Numeric value exceeds the signed 64-bit integer range.
    Overflow,
}

/// Compact byte-span key indexing lazily computed per-file semantic tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct SpanKey {
    /// Inclusive UTF-8 start byte offset.
    pub(super) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: u32,
}

impl From<ByteSpan> for SpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: u32::from(span.start),
            end: u32::from(span.end),
        }
    }
}

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
pub(super) struct KeyBuffer(pub(super) String);

/// Resolved qualified name text stored in the lazy per-file table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QualifiedText(pub(super) Box<str>);
