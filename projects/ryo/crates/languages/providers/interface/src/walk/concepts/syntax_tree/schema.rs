//! Pure language-fact data returned by a native syntax tree view.

use crate::author::types::ByteSlice;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::{ByteSpan, FieldCode, Flag, KindBits};
use compact_str::CompactString;
use core::ops::Index;

/// Fixed 1,024-bit vocabulary kind membership set (matching the kernel vocabulary limit).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct KindMask {
    /// Sixteen 64-bit words covering kind codes `0..1024`.
    pub(crate) words: [u64; 16],
}

/// Empty kind membership mask with all 1,024 bits cleared.
pub const EMPTY_KIND_MASK: KindMask = KindMask { words: [0_u64; 16] };

/// File-level guaranteed-absent AST production kind mask when supported by an adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum AbsentNodeMask {
    /// Adapter does not precompute a file-level absent-node kind mask.
    Unsupported,
    /// Bitset whose raised bits are guaranteed absent from this file's AST productions.
    Supported(KindMask),
}

/// Whether a file-level kind mask was precomputed by the syntax tree adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MaskAvailability {
    /// Adapter does not precompute this mask.
    Unsupported,
    /// Mask is populated for this file.
    Supported,
}

/// File-level lexical token kind masks when supported by an adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct TokenKindMasks {
    /// Whether `present` and `adjacent` masks are populated for this file.
    pub availability: MaskAvailability,
    /// Lexical token kinds present anywhere in the file.
    pub present: KindMask,
    /// Lexical token kinds appearing as two consecutive significant tokens in the file.
    pub adjacent: KindMask,
}

/// Sentinel value for adapters that do not precompute file-level token kind masks.
pub const UNSUPPORTED_TOKEN_KIND_MASKS: TokenKindMasks = TokenKindMasks {
    availability: MaskAvailability::Unsupported,
    present: EMPTY_KIND_MASK,
    adjacent: EMPTY_KIND_MASK,
};

impl Extend<KindBits> for KindMask {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = KindBits>,
    {
        for kind in iter {
            let id = usize::from(u16::from(kind));
            debug_assert!(id < 1024, "KindMask supports kind codes 0..1024, got {id}");
            if let Some(word) = self.words.get_mut(id >> 6_u32) {
                *word |= 1_u64 << (id & 63);
            }
        }
    }
}

impl FromIterator<KindBits> for KindMask {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = KindBits>,
    {
        let mut mask = EMPTY_KIND_MASK;
        mask.extend(iter);
        mask
    }
}

impl Index<KindBits> for KindMask {
    type Output = Flag;

    fn index(&self, index: KindBits) -> &Self::Output {
        let id = usize::from(u16::from(index));
        if self
            .words
            .get(id >> 6_u32)
            .is_some_and(|word| (word & (1_u64 << (id & 63))) != 0)
        {
            &Flag::Raised
        } else {
            &Flag::Lowered
        }
    }
}

impl AsRef<[u64; 16]> for KindMask {
    fn as_ref(&self) -> &[u64; 16] {
        &self.words
    }
}

/// Whether a production has direct sibling productions before and/or after it in its parent.
///
/// Pure language-neutral tree boundary fact (`Both` is the sound conservative value).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SiblingEdges {
    /// May have both preceding and following sibling productions (or unknown).
    Both,
    /// First child in its parent's direct child list (cannot have a preceding sibling).
    NoPrev,
    /// Last child in its parent's direct child list (cannot have a following sibling).
    NoNext,
    /// Sole child in its parent's direct child list (neither preceding nor following sibling).
    Neither,
}

/// Direct cardinality-1 lookup result for a named child role.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum FieldChild<Node> {
    /// No direct child occupies this field.
    Absent,
    /// Exactly one direct child occupies this field.
    Single(Node),
    /// Multiple children (or a multi-child role) occupy this field; caller should read via `field_children`.
    Multiple,
}

/// Pure language-neutral semantic node-to-node edge resolved lazily in O(1).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SemanticEdge {
    /// Primary lexical declaration production bound to `node` (use -> def).
    Declaration,
    /// Nearest enclosing-scope binding shadowed by `node`'s lexical binding (inner -> outer).
    Shadowed,
}

/// Result of resolving an O(1) single-target semantic node-to-node link.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum NodeLookup<Node> {
    /// No target node exists for this semantic link.
    Absent,
    /// Resolved target production in this file's syntax tree.
    Found(Node),
}

/// Engine-owned traversal decision returned after visiting one AST production.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WalkDecision {
    /// Descend into direct child productions in grammar order using active interest.
    Descend,
    /// Descend into direct child productions in grammar order using `structural_interest`
    /// (for example when token-root spans do not overlap this subtree).
    DescendStructuralOnly,
    /// Skip all descendants of this production.
    SkipSubtree,
}

/// Engine-owned pre-materialization interest for one AST production kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum NodeInterest {
    /// Neither this kind nor any of its descendants can match; skip the entire subtree immediately.
    SkipSubtree,
    /// This kind itself needs no callback, but descendants may; recurse directly into children.
    DescendOnly,
    /// This kind cannot match, but non-leaf nodes may be needed as ancestors; skip leaves completely.
    AncestorsOnly,
    /// Materialize `NodeFacts` and invoke `PreorderVisitor::enter` (and `leave` when descending).
    Visit,
}

/// Pure language-fact filter specifying which direct token kinds the caller requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum TokenSelection {
    /// Return every direct lexical token and trivia slice owned by the node.
    All,
    /// Return every direct significant lexical token owned by the node, omitting trivia.
    SignificantOnly,
    /// Return only direct tokens/trivia whose vocabulary kind is set in the mask.
    Only(KindMask),
}

/// Key identifying a candidate lexical token checked against a [`TokenSelection`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct TokenProbe {
    /// Vocabulary kind of the candidate token.
    pub kind: KindBits,
    /// Whether the candidate token is significant or trivia.
    pub significance: TokenSignificance,
}

impl Index<TokenProbe> for TokenSelection {
    type Output = Flag;

    #[inline]
    fn index(&self, probe: TokenProbe) -> &Self::Output {
        match self {
            Self::All => &Flag::Raised,
            Self::SignificantOnly => match probe.significance {
                TokenSignificance::Significant => &Flag::Raised,
                TokenSignificance::Trivia => &Flag::Lowered,
            },
            Self::Only(mask) => &mask[probe.kind],
        }
    }
}

/// Direct operator token of a production resolved lazily in O(1) without scanning child tokens.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum NodeOperator {
    /// This production has no direct operator token.
    Absent,
    /// Direct operator token with its vocabulary kind, incoming grammar field, and source span.
    Present {
        /// Vocabulary kind of the operator token.
        kind: KindBits,
        /// Incoming grammar field code (for example `op` or `operator`).
        field: FieldCode,
        /// Half-open UTF-8 byte span of the operator in the file source.
        span: ByteSpan,
    },
}

/// Grammar-specific operator or modifier tag when present on a production.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum OperatorTag {
    /// This production carries no operator or modifier tag.
    Absent,
    /// Vocabulary kind of the operator or modifier token.
    Kind(KindBits),
}

/// Effect declared by a scoped syntax directive.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DirectiveEffect {
    /// Suppress diagnostics matching the directive target within scope.
    Suppress,
    /// Report warnings for diagnostics matching the directive target within scope.
    Warn,
    /// Escalate diagnostics matching the directive target within scope.
    Deny,
}

/// Target selected by a scoped syntax directive.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum DirectiveTarget {
    /// Directive targeting one named diagnostic or group.
    Named(String),
    /// Directive targeting all warning-level diagnostics within scope.
    AllWarnings,
}

/// Pure language-fact scoped directive attached to a syntax range.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct ScopedDirective {
    /// Half-open UTF-8 byte span governed by this directive.
    pub scope: ByteSpan,
    /// Diagnostic identifier or wildcard targeted by this directive.
    pub target: DirectiveTarget,
    /// Effect applied across `scope`.
    pub effect: DirectiveEffect,
}

/// File-level bitmask summarizing semantic and control-flow facts present in a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SemanticSummaryMask(pub u32);

/// Empty summary mask with no semantic flags raised.
pub const SEMANTIC_SUMMARY_EMPTY: SemanticSummaryMask = SemanticSummaryMask(0_u32);
/// File contains at least one binding with zero total reads.
pub const SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 0_u32);
/// File contains at least one binding with zero value-position reads.
pub const SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 1_u32);
/// File contains at least one binding with a single read.
pub const SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 2_u32);
/// File contains at least one unbound identifier reference.
pub const SEMANTIC_SUMMARY_HAS_UNBOUND_NAME: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 3_u32);
/// File contains at least one binding with multiple alternative declarations.
pub const SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 4_u32);
/// File contains at least one binding shadowing an enclosing-scope binding.
pub const SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 5_u32);
/// File contains at least one unreachable control-flow block.
pub const SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 6_u32);
/// File contains at least one control-flow block with an implicit return.
pub const SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 7_u32);
/// File contains at least one binding write without a corresponding read.
pub const SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ: SemanticSummaryMask =
    SemanticSummaryMask(1_u32 << 8_u32);

impl From<SemanticSummaryMask> for u32 {
    #[inline]
    fn from(mask: SemanticSummaryMask) -> Self {
        mask.0
    }
}

impl From<u32> for SemanticSummaryMask {
    #[inline]
    fn from(bits: u32) -> Self {
        Self(bits)
    }
}

/// Availability and value of a file-level semantic summary mask.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum FileSemanticSummary {
    /// Provider does not compute a file-level semantic summary mask.
    Unsupported,
    /// Populated file-level semantic summary mask.
    Supported(SemanticSummaryMask),
}

/// Filter selecting indexed semantic binding nodes for `SyntaxTreeServicePort::binding_nodes`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum BindingNodeFilter {
    /// Bindings with zero total reads.
    ZeroRead,
    /// Bindings with zero value-position reads.
    ZeroValueRead,
    /// Bindings with a single read.
    SingleRead,
    /// Unbound name references.
    Unbound,
    /// Bindings with multiple alternative declarations.
    AlternativeDeclarations,
    /// Bindings that shadow an enclosing-scope binding.
    Shadowed,
    /// Bindings written without a corresponding read.
    WriteWithoutRead,
    /// Every indexed binding node in the file.
    AllBindings,
}

/// Structural identity and location of one grammar production.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct NodeFacts {
    /// Vocabulary kind of this production.
    pub kind: KindBits,
    /// Incoming grammar role from the parent, zero at the root.
    pub field: FieldCode,
    /// Operator or modifier tag when present.
    pub tag: OperatorTag,
    /// Half-open original byte range in the file source.
    pub span: ByteSpan,
}

/// Owned byte payload for a computed fact whose lifetime is not tied to the tree or source.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SyntaxFactOwnedBytes(pub Box<[u8]>);

impl AsRef<[u8]> for SyntaxFactOwnedBytes {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Single-value textual or structural key language fact returned without heap allocation
/// on borrowed source/AST slices and short inline UTF-8 keys (`<= 24` bytes via `CompactString`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxFactBytes<'a> {
    /// Fact was absent or non-textual on this node.
    Absent,
    /// Zero-allocation byte slice borrowed directly from source bytes or parsed tree storage.
    Borrowed(ByteSlice<'a>),
    /// Computed UTF-8 text (inline up to 24 bytes with zero heap allocation via `CompactString`).
    Text(CompactString),
    /// Owned byte payload for computed non-UTF-8 or raw byte facts.
    Owned(SyntaxFactOwnedBytes),
}

impl From<&str> for SyntaxFactBytes<'static> {
    #[inline]
    fn from(value: &str) -> Self {
        Self::Text(CompactString::new(value))
    }
}

impl From<String> for SyntaxFactBytes<'static> {
    #[inline]
    fn from(value: String) -> Self {
        Self::Text(value.into())
    }
}

impl From<SyntaxValue> for SyntaxFactBytes<'static> {
    #[inline]
    fn from(value: SyntaxValue) -> Self {
        match value {
            SyntaxValue::Text(text) => Self::Text(text),
            SyntaxValue::Expression(expr) => Self::Text(expr.shape.into()),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Self::Absent,
        }
    }
}

/// Borrowed byte view extracted from a [`SyntaxFactBytes`] value without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxFactBytesView<'a> {
    /// Fact was absent or non-textual.
    Absent,
    /// Borrowed UTF-8 or raw byte slice.
    Bytes(ByteSlice<'a>),
}

impl<'b, 'a: 'b> From<&'b SyntaxFactBytes<'a>> for SyntaxFactBytesView<'b> {
    #[inline]
    fn from(value: &'b SyntaxFactBytes<'a>) -> Self {
        match value {
            SyntaxFactBytes::Absent => Self::Absent,
            SyntaxFactBytes::Borrowed(slice) => Self::Bytes(*slice),
            SyntaxFactBytes::Text(text) => Self::Bytes(ByteSlice::from(text.as_bytes())),
            SyntaxFactBytes::Owned(owned) => Self::Bytes(ByteSlice::from(owned.0.as_ref())),
        }
    }
}

/// Whether a lexical element is significant or trivia.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum TokenSignificance {
    /// Whitespace or comment.
    Trivia,
    /// Meaningful lexical token.
    Significant,
}

/// One direct lexical token or trivia slice exposed lazily on demand.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SyntaxToken {
    /// Vocabulary kind of this lexical element.
    pub kind: KindBits,
    /// Incoming grammar role from the enclosing production, zero when unfielded.
    pub field: FieldCode,
    /// Half-open original byte range in the file source.
    pub span: ByteSpan,
    /// Whether this element is significant or trivia.
    pub significance: TokenSignificance,
}

/// Ordered list of syntax tree node handles populated by tree navigation methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeList<N>(pub Vec<N>);

/// Ordered list of lexical syntax tokens populated by tree or lexical-file methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxTokenList(pub Vec<SyntaxToken>);

/// Ordered list of semantic diagnostic source spans populated by a syntax tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticSpanList(pub Vec<ByteSpan>);

/// Ordered list of scoped syntax directives declared in a parsed file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedDirectiveList(pub Vec<ScopedDirective>);

/// Collect lexical tokens in preorder over any [`super::interface::SyntaxTreeServicePort`] subtree.
#[macro_export]
macro_rules! collect_tree_tokens {
    ($tree:expr, $node:expr, $selection:expr, $out:expr) => {{
        let tree = $tree;
        let selection = $selection;
        let out = $out;
        let mut stack = ::std::vec![$node];
        let mut children =
            $crate::walk::concepts::syntax_tree::schema::NodeList(::std::vec::Vec::new());
        while let ::core::option::Option::Some(cur) = stack.pop() {
            $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::tokens(
                tree, cur, selection, out,
            );
            if $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::is_leaf(
                tree, cur,
            ) == $crate::Flag::Lowered
            {
                children.0.clear();
                $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::children(
                    tree,
                    cur,
                    &mut children,
                );
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }};
}
