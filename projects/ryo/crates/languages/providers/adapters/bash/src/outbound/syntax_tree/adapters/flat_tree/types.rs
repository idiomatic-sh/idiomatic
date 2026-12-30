//! Nominal zero-cost data types for the pure-Rust iterative O(1)-stack flat-preorder Bash adapter.

use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, KindBits, Offset};

/// Opaque 4-byte handle indexing into the flat preorder Bash AST node array.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BashNode(pub(crate) u32);

/// Validated `u32` UTF-8 byte offset into source text.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BashBytePos(pub(crate) u32);

/// Dense `u32` index into the draft or flat preorder AST node arena.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeIdx(pub(crate) u32);

/// Byte cursor index inside the active parser source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourcePos(pub(crate) usize);

/// Byte length of a matched keyword, operator, or identifier.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ByteLen(pub(crate) usize);

/// Bounded item, statement, assignment, or nesting count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ItemCount(pub(crate) u32);

/// Lexical scope nesting depth (`0` at script root).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ScopeDepth(pub(super) usize);

/// Operator precedence level for arithmetic and conditional expressions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PrecLevel(pub(crate) u8);

/// Single raw byte read from the UTF-8 Bash source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BashAsciiByte(pub(crate) u8);

/// Borrowed raw byte slice of Bash source or keyword/operator literal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BashBytes<'a>(pub(crate) &'a [u8]);

/// Monotonic cursor index into `tokens: &[FlatToken]`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TokenIdx(pub(super) usize);

/// Index into a worklist stack or here-document queue slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SliceIdx(pub(crate) usize);

/// Numeric literal radix (`2..=36`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Radix(pub(super) u32);

/// Unsigned integer literal magnitude decoded from a Bash `number`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IntMagnitude(pub(super) u128);

/// Single character inspected during Bash string-escape decoding.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EscChar(pub(super) char);

/// Count of parsed hexadecimal or octal escape digits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DigitCount(pub(super) usize);

/// Accumulated Unicode scalar or byte codepoint during escape decoding.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CodePoint(pub(super) u32);

/// Decoded single ASCII octal or hexadecimal digit value (`0..=15`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DigitByte(pub(super) u8);

/// Borrowed UTF-8 text slice extracted from Bash source or AST facts.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BashTextSlice<'ast>(pub(super) &'ast str);

/// Typed symbol identifier key used in Bash lexical-scope sets and actions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct SymbolName<'ast>(pub(super) &'ast str);

/// Owned UTF-8 text buffer used for decoded strings and canonical expression keys.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OwnedText(pub(super) String);

/// Optional `NodeIdx` flat or draft node index avoiding bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionalIdx {
    /// No node index present.
    Absent,
    /// Valid flat or draft node index.
    At(NodeIdx),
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
        start: BashBytePos,
        /// Exclusive byte end of the operator token.
        end: BashBytePos,
    },
    /// Node owns a child `Node::TestOperator` AST production at `start..end`.
    TestOp {
        /// Inclusive byte start of the test operator node.
        start: BashBytePos,
        /// Exclusive byte end of the test operator node.
        end: BashBytePos,
    },
}

/// Compact flat preorder Bash AST node stored in a single contiguous worker buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatBashNode {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(crate) start: BashBytePos,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(crate) end: BashBytePos,
    /// Exclusive preorder node index marking the end of this node's subtree.
    pub(crate) subtree_end: NodeIdx,
    /// Parent flat preorder index (`0` at root).
    pub(crate) parent: NodeIdx,
    /// Concrete Bash AST production kind.
    pub(crate) kind: Node,
    /// Incoming grammar field role from parent.
    pub(crate) field: Field,
    /// Precomputed O(1) sibling boundary edges within parent container.
    pub(crate) edges: SiblingEdges,
    /// Optional direct operator descriptor (token or test-operator child).
    pub(crate) op: OpToken,
}

/// Linked draft AST node built in O(1) during iterative parsing before flattening to preorder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftNode {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(crate) start: BashBytePos,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(crate) end: BashBytePos,
    /// Index of first child in `draft`, or `NONE_NODE`.
    pub(crate) first_child: NodeIdx,
    /// Index of last child in `draft`, or `NONE_NODE`.
    pub(crate) last_child: NodeIdx,
    /// Index of next sibling in `draft`, or `NONE_NODE`.
    pub(crate) next_sibling: NodeIdx,
    /// Concrete Bash AST production kind.
    pub(crate) kind: Node,
    /// Incoming grammar field role from parent.
    pub(crate) field: Field,
    /// Optional direct operator descriptor.
    pub(crate) op: OpToken,
}

/// Direct lexical token or `#` comment emitted during parsing in source byte order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatToken {
    /// Inclusive UTF-8 byte start offset in source text.
    pub(crate) start: BashBytePos,
    /// Exclusive UTF-8 byte end offset in source text.
    pub(crate) end: BashBytePos,
    /// Vocabulary lexical token kind.
    pub(crate) kind: Token,
    /// Incoming grammar field (`Field::Operator`, `Field::Termination`, `Field::Fallthrough`, or `Field::None`).
    pub(crate) field: Field,
    /// Whether this token is significant or comment trivia.
    pub(crate) significance: TokenSignificance,
}

/// Byte range of a `# ...` Bash comment captured during parsing in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommentSpan {
    /// Inclusive UTF-8 byte start offset (at `#`).
    pub(crate) start: BashBytePos,
    /// Exclusive UTF-8 byte end offset.
    pub(crate) end: BashBytePos,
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
        start: BashBytePos,
        /// Exclusive end byte offset.
        end: BashBytePos,
    },
}

/// Worker-local bounded pure-Rust parser and flat-AST storage retained across Bash files.
#[derive(Debug)]
pub(crate) struct FlatTreeStorage<F> {
    /// Reusable flat preorder Bash AST node arena shrunk to `NODES_RETAIN_CAP` between files.
    pub(crate) nodes: Vec<FlatBashNode>,
    /// Reusable flat lexical token stream shrunk to `TOKENS_RETAIN_CAP` between files.
    pub(crate) tokens: Vec<FlatToken>,
    /// Reusable linked draft AST arena shrunk to `DRAFT_RETAIN_CAP` between files.
    pub(crate) draft: Vec<DraftNode>,
    /// Reusable explicit iterative parser continuation stack shrunk to `FRAMES_RETAIN_CAP`.
    pub(crate) frames: Vec<F>,
    /// Reusable `#` comment spans captured during parsing shrunk to `COMMENTS_RETAIN_CAP`.
    pub(crate) comment_spans: Vec<CommentSpan>,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `FlatTreeReader::comments`.
    Taken,
}

/// Borrowed UTF-8 source text of the parsed Bash file.
#[repr(transparent)]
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
        name: SymbolName<'ast>,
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
        name: SymbolName<'ast>,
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
        name: SymbolName<'ast>,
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
        name: SymbolName<'ast>,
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

/// Borrowed parsed flat Bash tree passed to `SyntaxTreeViewOutboundPort::view`.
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
