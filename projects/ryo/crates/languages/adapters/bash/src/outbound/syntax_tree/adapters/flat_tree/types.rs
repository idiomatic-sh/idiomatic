//! Nominal data types for the pure-Rust iterative O(1)-stack flat-preorder Bash adapter.

use super::passes::parser_frames::ParseFrame;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, KindBits, NameText, Offset};

/// Opaque 4-byte handle indexing into the flat preorder Bash AST node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BashNode(pub(crate) u32);

/// Optional `u32` flat or draft node index avoiding bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionalIdx {
    /// No node index present.
    Absent,
    /// Valid flat or draft node index.
    At(u32),
}

/// Optional direct operator token recorded on a flat or draft Bash AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpToken {
    /// Node carries no direct operator token.
    Absent,
    /// Node owns a direct lexical operator token.
    Tok {
        /// Vocabulary `Token` kind of the operator.
        kind: Token,
        /// Incoming grammar field (`Field::Operator` or `Field::None`).
        field: Field,
        /// Inclusive byte start of the operator token.
        start: u32,
        /// Exclusive byte end of the operator token.
        end: u32,
    },
    /// Node owns a child `Node::TestOperator` AST production at `start..end`.
    TestOp {
        /// Inclusive byte start of the test operator node.
        start: u32,
        /// Exclusive byte end of the test operator node.
        end: u32,
    },
}

/// Compact flat preorder Bash AST node stored in a single contiguous worker buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatBashNode {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(super) start: u32,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(super) end: u32,
    /// Exclusive preorder node index marking the end of this node's subtree.
    pub(super) subtree_end: u32,
    /// Parent flat preorder index (`0` at root).
    pub(super) parent: u32,
    /// Concrete Bash AST production kind.
    pub(super) kind: Node,
    /// Incoming grammar field role from parent.
    pub(super) field: Field,
    /// Precomputed O(1) sibling boundary edges within parent container.
    pub(super) edges: SiblingEdges,
    /// Optional direct operator descriptor (token or test-operator child).
    pub(super) op: OpToken,
}

/// Linked draft AST node built in O(1) during iterative parsing before flattening to preorder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftNode {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(super) start: u32,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(super) end: u32,
    /// Index of first child in `draft`, or `NONE_NODE`.
    pub(super) first_child: u32,
    /// Index of last child in `draft`, or `NONE_NODE`.
    pub(super) last_child: u32,
    /// Index of next sibling in `draft`, or `NONE_NODE`.
    pub(super) next_sibling: u32,
    /// Concrete Bash AST production kind.
    pub(super) kind: Node,
    /// Incoming grammar field role from parent.
    pub(super) field: Field,
    /// Optional direct operator descriptor.
    pub(super) op: OpToken,
}

/// Direct lexical token or `#` comment emitted during parsing in source byte order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatToken {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(super) start: u32,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(super) end: u32,
    /// Vocabulary lexical token kind.
    pub(super) kind: Token,
    /// Incoming grammar field (`Field::Operator`, `Field::Termination`, `Field::Fallthrough`, or `Field::None`).
    pub(super) field: Field,
    /// Whether this token is significant or comment trivia.
    pub(super) significance: TokenSignificance,
}

/// Byte range of a `# ...` Bash comment captured during parsing in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommentSpan {
    /// Inclusive UTF-8 byte start offset (at `#`).
    pub(super) start: u32,
    /// Exclusive UTF-8 byte end offset.
    pub(super) end: u32,
}

/// Failure outcome of iterative Bash parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParseFailure {
    /// Source contains invalid Bash syntax at this byte span.
    Syntax(ByteSpan),
    /// Source exceeds `u32` offset bounds or internal invariant failed.
    Library,
}

/// Whether a leaf AST node also emits a direct lexical token for its own span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafToken {
    /// No synthetic leaf token.
    Absent,
    /// Emit a direct significant token with this vocabulary kind.
    Present(KindBits),
}

/// Result of direct operator lookup on a flat Bash node.
#[derive(Clone, Copy, Debug)]
pub(super) enum OperatorLookup {
    /// Production has no direct operator.
    Absent,
    /// Production owns this direct operator with vocabulary kind, field, and byte span.
    Found {
        /// Vocabulary kind bits (token or `Node::TestOperator`).
        kind: KindBits,
        /// Incoming grammar field code.
        field: FieldCode,
        /// Inclusive start byte offset.
        start: u32,
        /// Exclusive end byte offset.
        end: u32,
    },
}

/// Worker-local bounded pure-Rust parser and flat-AST storage retained across Bash files.
pub(crate) struct FlatTreeStorage {
    /// Reusable flat preorder Bash AST node arena shrunk to `NODES_RETAIN_CAP` between files.
    pub(crate) nodes: Vec<FlatBashNode>,
    /// Reusable flat lexical token stream shrunk to `TOKENS_RETAIN_CAP` between files.
    pub(crate) tokens: Vec<FlatToken>,
    /// Reusable linked draft AST arena shrunk to `DRAFT_RETAIN_CAP` between files.
    pub(crate) draft: Vec<DraftNode>,
    /// Reusable explicit iterative parser continuation stack shrunk to `FRAMES_RETAIN_CAP`.
    pub(crate) frames: Vec<ParseFrame>,
    /// Reusable `#` comment spans captured during parsing shrunk to `COMMENTS_RETAIN_CAP`.
    pub(crate) comment_spans: Vec<CommentSpan>,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

impl Debug for FlatTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("FlatTreeStorage")
            .field("nodes_cap", &self.nodes.capacity())
            .field("tokens_cap", &self.tokens.capacity())
            .field("draft_cap", &self.draft.capacity())
            .field("frames_cap", &self.frames.capacity())
            .field("comment_spans_cap", &self.comment_spans.capacity())
            .field("comments_cap", &self.comments.capacity())
            .field("diagnostics_cap", &self.diagnostics.capacity())
            .finish_non_exhaustive()
    }
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `FlatTreeReader::comments`.
    Taken,
}

/// Borrowed UTF-8 source text of the parsed Bash file.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'ast>(pub(super) &'ast str);

/// Category of a Bash binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingCategory {
    /// Shell function definition.
    Function,
    /// Script-level or dynamic variable assignment.
    Variable,
    /// Function-local variable declared via `local` / `declare` / `typeset`.
    Local,
    /// Exported environment variable (`export` / `declare -x`).
    Export,
    /// Read-only variable (`readonly` / `declare -r`).
    Readonly,
}

impl From<BindingCategory> for NameText<'static> {
    fn from(category: BindingCategory) -> Self {
        NameText::from(match category {
            BindingCategory::Function => "function",
            BindingCategory::Variable => "variable",
            BindingCategory::Local => "local",
            BindingCategory::Export => "export",
            BindingCategory::Readonly => "readonly",
        })
    }
}

/// Pure data action recorded by `passes::bindings` and replayed into `LexicalScopeServicePort`.
pub(super) enum ScopeAction<'ast> {
    /// Push a child lexical scope frame with `span`.
    PushScope(ByteSpan),
    /// Pop the active lexical scope frame.
    PopScope,
    /// Associate `span` with the active lexical scope.
    RecordNodeScope(ByteSpan),
    /// Declare a variable or function binding and register `anchor` on primary declarations.
    Declare {
        /// Lexical namespace (variable or function).
        namespace: NamespaceId,
        /// Symbol identifier spelling.
        name: &'ast str,
        /// Declaration category.
        category: BindingCategory,
        /// Byte span of the declaring identifier token.
        decl_span: ByteSpan,
        /// Byte span of the enclosing anchor node.
        node_span: ByteSpan,
        /// Scope placement rule.
        placement: DeclPlacement,
        /// Canonical AST anchor node for O(1) `semantic_edge`.
        anchor: BashNode,
    },
    /// Record a symbol reference occurrence.
    RecordRef {
        /// Lexical namespace (variable or function).
        namespace: NamespaceId,
        /// Symbol identifier spelling.
        name: &'ast str,
        /// Reference occurrence byte span.
        span: ByteSpan,
        /// Read/write access mode.
        access: BindingAccess,
        /// Whether this symbol is a Bash built-in variable.
        builtin: BuiltinStatus,
    },
    /// Record a reference if already declared in an active scope; otherwise declare the variable.
    RefOrDeclare {
        /// Variable identifier spelling.
        name: &'ast str,
        /// Variable token span.
        decl_span: ByteSpan,
        /// Enclosing statement/expression span.
        node_span: ByteSpan,
        /// Access mode used if already declared (`Read`, `Write`, or `ReadWrite`).
        ref_access: BindingAccess,
        /// Declaration category used if not yet declared.
        category: BindingCategory,
        /// Scope placement rule used if not yet declared.
        placement: DeclPlacement,
        /// Built-in status.
        builtin: BuiltinStatus,
        /// Canonical AST anchor node.
        anchor: BashNode,
    },
    /// For bare arithmetic `variable_name`: record a read only if `span` was not declared.
    ArithReadIfUndeclared {
        /// Variable identifier spelling.
        name: &'ast str,
        /// Variable token span.
        span: ByteSpan,
        /// Built-in status.
        builtin: BuiltinStatus,
    },
}

/// Lazily constructed Bash lexical scope service paired with O(1) declaration anchors.
pub(super) struct BashBindings<S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `BashNode`.
    pub(super) anchors: FxHashMap<ByteSpan, BashNode>,
}

/// Borrowed parsed flat Bash tree bundle passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct FlatParseView<'ast> {
    /// Validated flat preorder Bash AST nodes.
    pub(super) nodes: &'ast [FlatBashNode],
    /// Direct lexical tokens in source byte order.
    pub(super) tokens: &'ast [FlatToken],
    /// `#` comment spans captured during parsing.
    pub(super) comment_spans: &'ast [CommentSpan],
    /// Exact lexical token-kind bitset accumulated during parsing.
    pub(super) token_kinds: KindMask,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Input bundle for constructing a `FlatTreeReader` via `From`.
pub(super) struct FlatTreeInput<'ast, I, F, S> {
    /// Validated flat preorder Bash AST nodes.
    pub(super) nodes: &'ast [FlatBashNode],
    /// Direct lexical tokens in source byte order.
    pub(super) tokens: &'ast [FlatToken],
    /// `#` comment spans captured during parsing.
    pub(super) comment_spans: &'ast [CommentSpan],
    /// Exact lexical token-kind bitset accumulated during parsing.
    pub(super) token_kinds: KindMask,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'ast I,
    /// Shared lexical scope factory closure.
    pub(super) scope_factory: &'ast F,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
    /// Marker tying the concrete `LexicalScopeServicePort` output type.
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

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
pub(super) struct KeyBuffer(pub(super) String);
