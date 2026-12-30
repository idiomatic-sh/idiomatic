//! Internal zero-copy handles, decoded numeric values, and worker storage for `ra_tree`.

use crate::domain::syntax::types::LexemeText;
use core::borrow::Borrow;
use core::hash::{Hash, Hasher};
use core::ops::Deref;
use ra_ap_syntax::{GreenNode, SyntaxKind};
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{SemanticSummaryMask, SiblingEdges};
use ryo_language::{ByteSpan, ChildOrdinal, FieldCode, Flag, NameText, Offset};

/// Zero-copy borrowed Rowan green node view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GreenView<'ast>(pub &'ast <GreenNode as Deref>::Target);

/// Whether a handle refers to the file root or a nested grammar child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodePosition {
    /// Outermost `SourceFile` node (starts at byte 0, includes optional UTF-8 BOM).
    Root,
    /// Any descendant node inside the file.
    Child,
}

/// Zero-copy opaque handle into the borrowed `GreenNode` tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RaNode<'ast> {
    /// Borrowed immutable Rowan green node.
    pub green: GreenView<'ast>,
    /// Byte offset where this node starts in the repaired source.
    pub start: Offset,
    /// Incoming grammar field code under the parent.
    pub field: FieldCode,
    /// Child ordinal under the parent (0 for root) to disambiguate zero-width nodes.
    pub ordinal: ChildOrdinal,
    /// Root vs child position marker for BOM span accounting.
    pub position: NodePosition,
    /// Exact sibling boundary edges in parent's Rowan child list.
    pub sib_edges: SiblingEdges,
}

impl PartialEq for RaNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.start == other.start
            && self.ordinal == other.ordinal
            && self.position == other.position
            && self.green.0.kind() == other.green.0.kind()
            && self.green.0.text_len() == other.green.0.text_len()
    }
}

impl Eq for RaNode<'_> {}
impl Hash for RaNode<'_> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        self.start.hash(state);
        self.ordinal.hash(state);
        self.green.0.kind().hash(state);
        self.green.0.text_len().hash(state);
    }
}

/// Domain byte-span key indexing lazily resolved qualified names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct QualifiedSpanKey {
    /// Inclusive byte start offset.
    pub start: Offset,
    /// Exclusive byte end offset.
    pub end: Offset,
}

/// Owned qualified Rust path text cached per resolved path span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QualifiedText(pub Box<str>);

/// Reusable UTF-8 repair buffer held in worker storage across files.
#[derive(Debug)]
pub(crate) struct RepairedBuffer(pub String);

/// Owned attribute path key buffer built while decoding decorations.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct AttrKey(pub String);

/// Owned lint path buffer reused while decoding scoped directive attributes.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct DirectivePathBuf(pub String);

/// Owned `::`-separated path prefix buffer reused while flattening `use` trees.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct UsePrefix(pub String);

/// Owned structural expression-key buffer accumulated during serialization.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct ShapeBuffer(pub String);

/// Owned lexical ordering key for numeric literal comparisons.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct OrderKey(pub String);

/// Saved prefix byte length inside a reusable string buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct PrefixLen(pub usize);

/// Active inline-module base index inside the qualified-name scope stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ScopeBase(pub usize);

/// Active lexical scope nesting depth inside the binding collector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ScopeDepth(pub usize);

/// Saved worklist stack length marking a slice to reverse for LIFO source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct RaStackMark(pub usize);

/// Borrowed direct child yielded while stepping through a Rowan green node.
#[derive(Clone, Copy)]
pub(super) enum GreenChild<'ast> {
    /// Direct child grammar production.
    Node {
        /// Borrowed child green node view.
        green: GreenView<'ast>,
        /// Exact source byte length of the child node.
        len: Offset,
    },
    /// Direct child lexical token.
    Token {
        /// Raw Rowan syntax kind of the token.
        kind: SyntaxKind,
        /// Exact source byte length of the token.
        len: Offset,
        /// Borrowed token text slice.
        text: LexemeText<'ast>,
    },
}

/// Identifier or keyword token extracted directly from a `NAME_REF` green node.
#[derive(Clone, Copy)]
pub(super) enum NameRefToken<'a> {
    /// No identifier or keyword token found inside the `NAME_REF` node.
    Absent,
    /// Matched identifier or keyword token with its relative byte offset and length.
    Found {
        /// Token text slice borrowed from the green tree.
        text: LexemeText<'a>,
        /// `ra_ap_syntax::SyntaxKind` of the matched token.
        kind: SyntaxKind,
        /// Byte offset from the start of the `NAME_REF` node.
        offset: Offset,
        /// Byte length of the matched token.
        len: Offset,
    },
}

/// Active depth of `DescendStructuralOnly` scopes during preorder traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct StructuralDepth(pub usize);

/// Split digits and suffix slices of a numeric literal token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LiteralParts<'a> {
    /// Digit portion of the literal without radix prefix or type suffix.
    pub digits: LexemeText<'a>,
    /// Optional trailing type suffix slice (empty when absent).
    pub suffix: LexemeText<'a>,
}

/// Owned decoded UTF-8 fact text returned when a literal or shape cannot be borrowed zero-copy.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct OwnedFactText(pub Box<str>);

/// Borrowed or decoded text result for zero-copy `with_fact_bytes` literal lookups.
pub(super) enum BorrowedLiteralFact<'a> {
    /// Property does not apply or literal was malformed.
    Absent,
    /// Zero-copy slice borrowed directly from the Rowan green token.
    Borrowed(LexemeText<'a>),
    /// Unescaped string text when a string literal contains escape sequences or CR.
    Owned(OwnedFactText),
}

/// Lookup result for a lazily resolved `SyntaxProperty::QualifiedName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QualifiedLookup<'a> {
    /// Node is not a path or has no resolved qualified name.
    Absent,
    /// Resolved qualified name borrowed from the file's lazy cache.
    Found(LexemeText<'a>),
}

/// Signed 64-bit integer value decoded in the query integer domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SignedValue(pub i64);

/// Worker-local reusable scratch retained across Rust files.
#[derive(Debug)]
pub(crate) struct RaTreeStorage {
    /// Reusable UTF-8 repair buffer for files containing malformed byte sequences.
    pub repaired: RepairedBuffer,
}

/// Whether a source file has a malformed frontmatter boundary that trips `ra_ap_parser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrontmatterBoundary {
    /// Source is safe to pass to `ra_ap_parser`.
    Valid,
    /// Source has a non-char-boundary byte-2 hyphen line inside frontmatter.
    Malformed,
}

/// Whether a numeric literal denotes an integer or floating-point value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumericForm {
    /// Integer scalar literal.
    Integer,
    /// Floating-point scalar literal.
    Float,
}

/// Sign prefix folded while reading numeric literal ordering or scalar values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Signedness {
    /// Non-negative value.
    Positive,
    /// Negated value.
    Negative,
}

/// Failure while extracting a node-local language fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Malformed or incomplete syntax node.
    Syntax,
    /// Property is valid for Rust generally but does not apply to this node.
    Inapplicable,
    /// Numeric value exceeds the query integer domain.
    Overflow,
}

/// The value of an integer literal: every Rust integer literal fits in 128 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IntegerValue(pub u128);

/// What a numeric literal's digits stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumberValue {
    /// An integer.
    Integer(IntegerValue),
    /// A float, as the binary64 value of its digits (`f32` literals rounded to `f32`).
    Float(FloatBits),
}

/// Optional type suffix written after a numeric literal's digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumericSuffix<'a> {
    /// No type suffix was written.
    Absent,
    /// Explicit type suffix text.
    Present(NameText<'a>),
}

/// A numeric literal as Rust reads it: its value, and the type suffix written after its digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecodedNumber<'a> {
    /// The value its digits stand for.
    pub value: NumberValue,
    /// The suffix written after the digits.
    pub suffix: NumericSuffix<'a>,
}

/// The base an integer literal's digits are written in: 2, 8, 10 or 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Radix(pub u32);

/// Where a decimal literal's digits end in its text: the byte offset of its suffix, or its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DigitsEnd(pub usize);

/// Whether a decimal literal's digits are an integer's or a float's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notation {
    /// Digits alone.
    Integer,
    /// Digits with a fraction or an exponent.
    Float,
}

/// Where the decimal number at the start of a literal's text ends, and its notation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecimalEnd {
    /// The byte offset its digits end at.
    pub end: DigitsEnd,
    /// Whether they are an integer's or a float's.
    pub notation: Notation,
}

/// Count of direct child productions and optional separator child ordinal for contextual parents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SeparatorIndex {
    /// No separator keyword or range operator was observed among direct children.
    Absent,
    /// Number of direct child productions occurring before the first separator token.
    At(ChildOrdinal),
}

/// Contextual sibling counts scanned once per contextual parent production.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParentShape {
    /// Total direct child productions (`0` when parent is non-contextual).
    pub total_nodes: ChildOrdinal,
    /// Direct child production ordinal of the first separator token, if any.
    pub separator: SeparatorIndex,
}

/// Whether finishing an iterative preorder walk frame notifies `visitor.leave`.
pub(super) enum FrameLeave<'ast> {
    /// Descend-only frame: do not emit `leave`.
    None,
    /// Entered frame: emit `leave(node)` when children complete.
    Leave(RaNode<'ast>),
    /// Entered frame that activated a `DescendStructuralOnly` scope: restore depth and emit `leave(node)`.
    LeaveStructural(RaNode<'ast>),
}

/// Field selection filter applied while scanning direct green-tree children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RaFieldFilter {
    /// Emit children across every field.
    All,
    /// Emit only children matching the requested field code.
    Only(FieldCode),
}

/// Monotonic synthetic scope-span sequence counter preventing same-span collisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SynthScopeSeq(pub u32);

/// Owned identifier key tracking names bound directly in the active Rust scope frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FrameIdent(pub Box<str>);

impl Borrow<str> for FrameIdent {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// Declaration category of a Rust intra-file lexical binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RaBindingKind {
    /// Pattern variable (`let`, `let-else`, `if let`, `while let`, `for`, `match`).
    Variable,
    /// Function or closure parameter (including `self`).
    Parameter,
    /// Local or module `fn` item.
    Function,
    /// Local or module `struct`, `enum`, `trait`, `type`, or generic type parameter.
    Type,
    /// Local or module `const` item or const generic parameter.
    Const,
    /// Local or module `static` item.
    Static,
    /// Local or module `mod` item.
    Module,
    /// Local or module `use` import.
    Import,
}

/// Pure-data binding query facts used to classify one node into `RaBindingIndex` buckets.
pub(super) struct BindingNodeFacts {
    /// Result of querying `SyntaxProperty::BindingReads`.
    pub reads: SyntaxValue,
    /// Result of querying `SyntaxProperty::BindingWrites`.
    pub writes: SyntaxValue,
    /// Result of querying `SyntaxProperty::BindingState`.
    pub state: SyntaxValue,
    /// Whether this node has a resolved `SemanticEdge::Shadowed` anchor.
    pub is_shadowed: Flag,
}

/// Indexed per-filter binding node lists and sound file-level semantic summary for Rust.
pub(super) struct RaBindingIndex<'ast> {
    /// Sound file-level semantic summary bitmask.
    pub summary: SemanticSummaryMask,
    /// All indexed binding/reference AST nodes in deterministic preorder order.
    pub all_bindings: Vec<RaNode<'ast>>,
    /// Nodes whose `BindingReads == 0` (and `BindingValueReads == 0`).
    pub zero_read: Vec<RaNode<'ast>>,
    /// Nodes whose `BindingReads == 1`.
    pub single_read: Vec<RaNode<'ast>>,
    /// Unbound identifier references (`BindingState::Unbound`).
    pub unbound: Vec<RaNode<'ast>>,
    /// Nodes whose symbol has multiple declarations (`BindingState::AlternativeDeclarations`).
    pub alt_decl: Vec<RaNode<'ast>>,
    /// Nodes with `has_semantic_edge(Shadowed) == Flag::Raised`.
    pub shadowed: Vec<RaNode<'ast>>,
    /// Nodes whose `BindingWrites > 0 && BindingReads == 0`.
    pub write_without_read: Vec<RaNode<'ast>>,
}

/// Lazily computed per-file Rust lexical scope service paired with declaration anchor kinds and index.
pub(super) struct RaBindings<'ast, S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its exact target `SyntaxKind`.
    pub anchor_kinds: FxHashMap<ByteSpan, SyntaxKind>,
    /// Indexed per-filter binding node buckets and file-level semantic summary mask.
    pub index: RaBindingIndex<'ast>,
}

/// Per-file parsed syntax view arguments passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct PreparedView<'ast> {
    /// Borrowed immutable root green node view.
    pub root: GreenView<'ast>,
    /// Borrowed repaired UTF-8 source text aligned with token byte offsets.
    pub source: LexemeText<'ast>,
    /// Byte length of the leading UTF-8 BOM excluded from lexer offsets.
    pub bom: Offset,
}

/// Inputs bundled to construct a borrowed `SyntaxTreeRaTreeService`.
pub(super) struct RaTreeInput<'ast, I, F, B> {
    /// Borrowed immutable root green node view.
    pub root: GreenView<'ast>,
    /// Borrowed repaired UTF-8 source text aligned with token byte offsets.
    pub source: LexemeText<'ast>,
    /// Byte length of the leading UTF-8 BOM excluded from lexer offsets.
    pub bom: Offset,
    /// Grammar field classifier.
    pub fields: &'ast F,
    /// Exclusive measurement kit.
    pub instruments: &'ast I,
    /// Shared lexical scope service factory.
    pub scope_factory: &'ast B,
}
