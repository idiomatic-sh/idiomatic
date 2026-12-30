//! Nominal types for the pure-Rust iterative flat-preorder Elixir syntax-tree adapter.

use super::constants::{
    BINDING_KIND_ALIAS, BINDING_KIND_FUNCTION, BINDING_KIND_GENERATOR, BINDING_KIND_PARAMETER,
    BINDING_KIND_VARIABLE, DEBUG_COMMENTS_CAP, DEBUG_PARSER_RETAINED_BYTES, DEBUG_STORAGE_NAME,
};
use core::borrow::Borrow;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::{BuiltinStatus, NamespaceId};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, NameText, Offset, PointName};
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
    /// Advertise immutable provider capabilities.
    Capabilities,
    /// Advertise provider behavioral identity digest.
    ProviderIdentity,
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
            ExTreePoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            ExTreePoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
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
#[repr(transparent)]
pub(crate) struct ExNode(pub(crate) u32);

/// Leading UTF-8 BOM byte width (`0` or `3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct BomWidth(pub(super) u32);

/// UTF-8 byte offset within the parsed Elixir source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct BytePos(pub(super) u32);

/// Monotonic cursor indexing into the pre-lexed `ElixirLexToken` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TokenCursor(pub(super) usize);

/// Monotonic cursor indexing into the pre-lexed `ElixirCommentSpan` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct CommentCursor(pub(super) usize);

/// Synthetic scope counter disambiguating nested scopes that share one byte span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ScopeSeq(pub(super) u32);

/// Maximum retained capacity bound for reusable scratch buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ScratchCap(pub(super) usize);

/// Borrowed slice of Elixir source text or identifier spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ExSlice<'a>(pub(super) &'a str);

/// Owned decoded string literal content.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ExDecodedText(pub(super) String);

/// Decoded Unicode scalar value from an Elixir escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct DecodedChar(pub(super) char);

/// Borrowed or decoded static identifier name without allocating on common unescaped paths.
pub(super) enum ExNameText<'ast> {
    /// Zero-copy slice borrowed directly from source text.
    Borrowed(ExSlice<'ast>),
    /// Escaped quoted atom/keyword name decoded into an owned buffer.
    Owned(ExDecodedText),
}

impl AsRef<str> for ExNameText<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        match self {
            Self::Borrowed(slice) => slice.0,
            Self::Owned(owned) => owned.0.as_str(),
        }
    }
}

/// Numeric literal base (`2`, `8`, `10`, or `16`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct IntRadix(pub(super) u32);

/// Unsigned 128-bit magnitude parsed from an Elixir integer literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct IntMagnitude(pub(super) u128);

/// Parsed Elixir integer literal carrying its radix and unsigned magnitude.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParsedElixirInt {
    /// Numeric base (`2`, `8`, `10`, or `16`).
    pub(super) radix: IntRadix,
    /// Unsigned integer magnitude.
    pub(super) value: IntMagnitude,
}

/// Signed 64-bit integer value decoded for range endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SignedInt(pub(super) i64);

/// Static canonical label for an AST node kind or grammar field in `ExpressionKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ExKeyLabel(pub(super) &'static str);

/// Owned short alias key inside one lexical alias frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct AliasName(pub(super) Box<str>);

impl Borrow<str> for AliasName {
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

/// Owned canonical module path inside alias and module-nesting environments.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct ModulePath(pub(super) Box<str>);

/// Owned local identifier name shadowing `Kernel` exports.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct LocalIdent(pub(super) Box<str>);

impl Borrow<str> for LocalIdent {
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

/// Saved stack watermark marking the start of one lexical local-name frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct FrameMark(pub(super) usize);

/// Active reference count for one locally shadowed identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LocalCount(pub(super) usize);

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
        f.debug_struct(DEBUG_STORAGE_NAME)
            .field(
                DEBUG_PARSER_RETAINED_BYTES,
                &usize::from(self.parser.retained_capacity()),
            )
            .field(DEBUG_COMMENTS_CAP, &self.comments.capacity())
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
#[repr(transparent)]
pub(crate) struct ExSourceText<'ast>(pub(crate) &'ast str);

/// Category of an Elixir lexical binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExBindingCategory {
    /// Module-level `def`/`defp`/`defmacro`/`defmacrop`/`defguard`/`defguardp`.
    Function,
    /// Local variable bound by `=` match or pattern.
    Variable,
    /// Function, anonymous-function, or clause parameter pattern.
    Parameter,
    /// Generator binding in `with` or `for` (`pat <- expr`).
    Generator,
    /// Module alias/import/require/use binding.
    Alias,
}

impl From<ExBindingCategory> for NameText<'static> {
    fn from(category: ExBindingCategory) -> Self {
        NameText::from(match category {
            ExBindingCategory::Function => BINDING_KIND_FUNCTION,
            ExBindingCategory::Variable => BINDING_KIND_VARIABLE,
            ExBindingCategory::Parameter => BINDING_KIND_PARAMETER,
            ExBindingCategory::Generator => BINDING_KIND_GENERATOR,
            ExBindingCategory::Alias => BINDING_KIND_ALIAS,
        })
    }
}

/// Pure recorded scope operation emitted by `passes::bindings` and applied to `LexicalScopeServicePort`.
pub(super) enum ExScopeAction<'ast> {
    /// Enter a nested lexical scope frame spanning `ByteSpan`.
    PushScope(ByteSpan),
    /// Exit the innermost lexical scope frame.
    PopScope,
    /// Declare a symbol in the active lexical scope with its declaration anchor.
    Declare {
        /// Variable or module namespace.
        namespace: NamespaceId,
        /// Bound identifier name borrowed from source text.
        name: ExSlice<'ast>,
        /// Span of the binding identifier.
        decl_span: ByteSpan,
        /// Span of the canonical declaration anchor node.
        node_span: ByteSpan,
        /// Canonical AST anchor node for O(1) `semantic_edge`.
        anchor: ExNode,
        /// Elixir declaration category.
        category: ExBindingCategory,
    },
    /// Record an identifier or alias reference occurrence.
    RecordRef {
        /// Variable or module namespace.
        namespace: NamespaceId,
        /// Referenced identifier name borrowed from source text.
        name: ExSlice<'ast>,
        /// Occurrence span.
        span: ByteSpan,
        /// Read/write access mode.
        access: BindingAccess,
        /// Whether the symbol is a `Kernel` builtin.
        builtin: BuiltinStatus,
    },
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
    pub(super) bom_len: BomWidth,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'a I,
    /// Shared lexical scope service constructor closure.
    pub(super) make_scope: &'a F,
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
    pub(super) start: Offset,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: Offset,
}

impl From<ByteSpan> for ExSpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}

/// Reusable text buffer wrapper for canonical keys and qualified-name formatting.
#[repr(transparent)]
pub(super) struct ExKeyBuffer(pub(super) String);

/// Resolved qualified name text stored in the lazy per-file table.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ExQualifiedText(pub(super) Box<str>);

/// Outcome of scanning direct children for a single matching field child.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch {
    /// No matching child seen yet.
    Absent,
    /// Exactly one matching child seen so far.
    Single(ExNode),
}
