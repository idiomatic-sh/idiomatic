//! Leaf compiled kind filter, needle/regex, join, and axis-mode IR contracts for `vm_ir`.

use crate::direct_match::concepts::vm_search::schema::{CompiledByteFinder, CompiledByteRegex};
use memchr::memmem::Finder;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};
use ryo_table::table::types::Count;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::slice;

/// Zero-sized marker node type used on lexical-only walks (zero AST nodes ever allocated or fabricated).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LexicalNoNode;

impl Display for LexicalNoNode {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("LexicalNoNode")
    }
}

/// Zero-copy borrowed UTF-8 source byte slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceBytes<'a>(pub(crate) &'a [u8]);

impl<'a> From<&'a [u8]> for SourceBytes<'a> {
    #[inline]
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
}

/// Zero-copy borrowed slice of admitted-clause bitmask words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct AdmittedMask<'a>(pub(crate) &'a [u64]);

/// Deduplication generation counter for trie multi-child dispatch.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DedupGen(pub(crate) u32);

/// Single 64-bit bitmask word for clause admission bitsets.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitWord(pub(crate) u64);

/// Per-kind active/descend/token-cache flag byte.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KindFlagBits(pub(crate) u8);

/// Empty per-kind flag byte with no activity, descent, or token-cache bits set.
pub const KIND_FLAG_EMPTY: KindFlagBits = KindFlagBits(0);

/// Per-kind active root-token clause count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KindTokCount(pub(crate) u16);

/// Fast-gate flag bitmask wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GateFlags(pub(crate) u8);

/// Monotonic nanosecond duration wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Nanos(pub(crate) u64);

/// Zero-based flat clause index inside a compiled program.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClauseId(pub(crate) usize);

/// Bitset of AST kind codes whose subtrees may contain active clause roots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescendBits(pub(crate) [u64; 16]);

/// Empty descend bitset with no active kind bits.
pub const DESCEND_BITS_EMPTY: DescendBits = DescendBits([0_u64; 16]);

/// Optional adjacent same-kind lexical token kind required by a clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequiredAdjacentToken {
    /// Clause does not require adjacent same-kind tokens.
    Any,
    /// Clause requires at least one pair of adjacent tokens of this kind.
    Kind(KindBits),
}

/// Sentinel in `InlineKinds` meaning no kind constraint on this slot.
pub(crate) const KIND_WILDCARD: u16 = u16::MAX;

/// Sentinel `TrieId` meaning no trie node.
pub(crate) const TRIE_EMPTY: TrieId = TrieId(u32::MAX);

/// Unrestricted zero-initialized fast gate.
pub(crate) const CLAUSE_FAST_GATE_EMPTY: ClauseFastGate = ClauseFastGate {
    min_len: 0,
    needle_a: 0,
    needle_b: 0,
    flags: 0,
    max_end: 0,
};

/// Unique compiled edge identifier within one clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EdgeId(pub(crate) u32);

/// Dense 32-bit index into `DirectProgram::trie_arena` (`u32::MAX` = empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrieId(pub(crate) u32);

/// Compact per-clause pre-matcher guard checked only on live clauses reaching a trie leaf.
#[derive(Clone, Copy, Debug)]
pub struct ClauseFastGate {
    /// Minimum required byte length of the anchor node/token.
    pub(crate) min_len: u16,
    /// Primary required byte (`0` = unused).
    pub(crate) needle_a: u8,
    /// Secondary required byte (`0` = unused).
    pub(crate) needle_b: u8,
    /// Bitmask of `FG_*` fast-gate flags.
    pub(crate) flags: u8,
    /// Maximum allowed end byte offset when `FG_HAS_MAX_END` is set.
    pub(crate) max_end: u32,
}

/// Optional exact 1-based line-number requirement on a shape.
#[derive(Clone, Copy, Debug)]
pub(crate) enum LineExact {
    /// Any line number is accepted.
    Any,
    /// Anchor must start on this exact 1-based line number.
    Exact(Count),
}

/// Allowed operator spelling filter on a shape.
#[derive(Clone, Debug)]
pub(crate) enum OpSpellingFilter {
    /// Any operator spelling is accepted.
    Any,
    /// Operator spelling must equal one of these exact byte slices.
    OneOf(Box<[Box<[u8]>]>),
    /// Unsatisfiable intersection of operator spelling filters.
    Impossible,
}

/// Capture strategy for a bound shape (`whole` span vs regex capture group 1).
#[derive(Clone, Debug)]
pub(crate) enum CapturePattern {
    /// Capture the full node/token span.
    Whole,
    /// Capture group 1 from each match of the compiled byte regex.
    Group(Box<CompiledByteRegex>),
}

/// Single compiled substring/byte/non-ASCII needle for fast pre-filtering.
#[derive(Clone, Debug)]
pub(crate) enum CompiledNeedle {
    /// Empty needle (always matches).
    Empty,
    /// Single-byte needle checked with `memchr`.
    Byte(u8),
    /// Matches any slice containing at least one non-ASCII byte.
    NonAscii,
    /// Multi-byte SIMD substring finder paired with its raw needle bytes.
    Finder(Box<[u8]>, CompiledByteFinder),
}

impl From<Box<[u8]>> for CompiledNeedle {
    fn from(bytes: Box<[u8]>) -> Self {
        match bytes.as_ref() {
            [] => Self::Empty,
            [single] => Self::Byte(*single),
            slice => {
                let finder = CompiledByteFinder(Finder::new(slice).into_owned());
                Self::Finder(bytes, finder)
            }
        }
    }
}

impl AsRef<[u8]> for CompiledNeedle {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Empty | Self::NonAscii => &[],
            Self::Byte(single) => slice::from_ref(single),
            Self::Finder(bytes, _) => bytes,
        }
    }
}

/// Disjunctive needle group where at least one alternative must occur in the haystack.
#[derive(Clone, Debug)]
pub(crate) enum RequiredNeedle {
    /// Haystack must match at least one needle in the slice.
    AnyOf(Box<[CompiledNeedle]>),
}

/// Payload for anchored `^<prefix><ascii_class>{min_rep,}$` fast regexes (boxed to keep `CompiledRegex` 24 bytes).
#[derive(Clone, Debug)]
pub(crate) struct PrefixAsciiClassData {
    /// Fixed leading byte prefix.
    pub(crate) prefix: Box<[u8]>,
    /// 128-bit ASCII character class mask for trailing bytes.
    pub(crate) class: [u64; 2],
    /// Minimum number of trailing class repetitions after `prefix`.
    pub(crate) min_rep: u8,
}

/// Payload for unanchored `<ascii_class> | <lit1> | ...` fast regexes (boxed to keep `CompiledRegex` 24 bytes).
#[derive(Clone, Debug)]
pub(crate) struct AnyAsciiOrWordsData {
    /// 128-bit ASCII byte class mask where any matching byte satisfies the regex.
    pub(crate) mask: [u64; 2],
    /// Additional literal substrings where any match satisfies the regex.
    pub(crate) words: Box<[Box<[u8]>]>,
}

/// Payload for anchored `^(?:<lit1>|<lit2>|...)` fast prefix alternations (boxed to keep `CompiledRegex` 24 bytes).
#[derive(Clone, Debug)]
pub(crate) struct StartsWithOneOfData {
    /// Candidate leading prefixes.
    pub(crate) prefixes: Box<[Box<[u8]>]>,
    /// 128-bit ASCII first-byte pre-filter mask.
    pub(crate) first_byte: [u64; 2],
    /// Raised when `first_byte` is a valid narrowing mask.
    pub(crate) has_first_byte: Flag,
    /// Minimum byte length across all prefixes.
    pub(crate) min_len: usize,
}

/// Payload for general compiled regexes with fast length and anchored ASCII first-byte pre-filters.
#[derive(Clone, Debug)]
pub(crate) struct FullRegexData {
    /// Kernel-owned compiled byte regex wrapper.
    pub(crate) regex: CompiledByteRegex,
    /// Minimum byte length required for a match.
    pub(crate) min_len: usize,
    /// 128-bit ASCII first-byte pre-filter mask.
    pub(crate) first_byte: [u64; 2],
    /// Raised when `first_byte` is a valid narrowing mask.
    pub(crate) has_first_byte: Flag,
}

/// Specialized fast-path or general compiled byte regex.
#[derive(Clone, Debug)]
pub(crate) enum CompiledRegex {
    /// Anchored prefix match (`^lit`).
    StartsWith(Box<[u8]>),
    /// Anchored suffix match (`lit$`).
    EndsWith(Box<[u8]>),
    /// Exact full-slice membership in a finite literal set.
    ExactOneOf(Box<[Box<[u8]>]>),
    /// Exact single-byte ASCII class match.
    SingleByteClass([u64; 2]),
    /// Anchored prefix followed by an ASCII character class repetition.
    PrefixAsciiClass(Box<PrefixAsciiClassData>),
    /// Unanchored ASCII byte class or literal alternation.
    AnyAsciiOrWords(Box<AnyAsciiOrWordsData>),
    /// Anchored alternation of literal prefixes.
    StartsWithOneOf(Box<StartsWithOneOfData>),
    /// General compiled byte regex with length and first-byte pre-filters.
    Full(Box<FullRegexData>),
}

/// Constant right-hand operand of a pushed single-slot fact test.
#[derive(Clone, Debug)]
pub(crate) enum CompiledFactConst {
    /// Signed integer constant.
    Number(i64),
    /// Exact UTF-8 byte constant.
    Bytes(Box<[u8]>),
    /// Exact UTF-8 byte set (`in` / `not in`).
    ByteSet(Box<[Box<[u8]>]>),
    /// Lowercased ASCII byte constant for `lower(fact) = "..."`.
    BytesCi(Box<[u8]>),
    /// Lowercased ASCII byte set for `lower(fact) in [...]`.
    ByteSetCi(Box<[Box<[u8]>]>),
    /// Compiled regex for `fact matches "..."` / `fact excludes "..."`.
    Regex(Box<CompiledRegex>),
}

/// Single-slot provider fact predicate pushed into structural matching.
#[derive(Clone, Debug)]
pub(crate) struct CompiledFactTest {
    /// Provider fact property to query on the candidate.
    pub(crate) property: SyntaxProperty,
    /// Comparison operator.
    pub(crate) operator: Comparison,
    /// Constant right-hand value or matcher.
    pub(crate) expected: CompiledFactConst,
}

/// Pushed positional field-index predicate (`node.field_index <op> N`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompiledFieldIndexTest {
    /// Comparison operator.
    pub(crate) operator: Comparison,
    /// Zero-based positional index constant.
    pub(crate) expected: Count,
}

/// Optional scalar transform applied to one side of a pushed two-slot join predicate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JoinAffix {
    /// Identity transform.
    None,
    /// Strip a literal byte prefix before comparison.
    StripPrefix(Box<[u8]>),
    /// Strip a literal byte suffix before comparison.
    StripSuffix(Box<[u8]>),
    /// Add a signed integer delta before comparison.
    Add(i64),
}

/// Which slot supplies the reference side of a pushed two-slot join predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinTarget {
    /// Reference an already-bound capture slot.
    Slot(Count),
    /// Reference the current candidate (`self`).
    SelfCand,
}

/// Two-slot scalar comparison pushed into VM execution.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinTest {
    /// Reference side slot (or self).
    pub(crate) other: JoinTarget,
    /// Property read from `other`.
    pub(crate) other_prop: MatchProperty,
    /// Optional affix/offset transform on `other`.
    pub(crate) other_affix: JoinAffix,
    /// Property read from the current candidate.
    pub(crate) self_prop: MatchProperty,
    /// Optional affix/offset transform on the current candidate.
    pub(crate) self_affix: JoinAffix,
    /// Comparison operator (`self <op> other`).
    pub(crate) operator: Comparison,
}

/// Whether a keyed child/field self-join requires candidates strictly after the owner's start offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyOrderGuard {
    /// No monotonic offset constraint.
    Any,
    /// Require candidate `start > owner.start`.
    AfterOwnerStart,
}

/// Inline 0/1/2-kind filter (4 bytes) embedded directly inside `FieldNode`/`ParentNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineKinds {
    /// First allowed kind code, or `KIND_WILDCARD`.
    pub(crate) k0: u16,
    /// Second allowed kind code, or `KIND_WILDCARD`.
    pub(crate) k1: u16,
}

/// Outcome of attempting to represent a `KindFilter` inline in 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineKindsMatch {
    /// Filter has more than two kinds or uses `KIND_WILDCARD` as a real code.
    Overflow,
    /// Filter fits cleanly in 4 inline bytes.
    Inline(InlineKinds),
}

/// General kind membership filter (`KindMask` boxed so it stays 16 bytes).
#[derive(Clone, Debug)]
pub(crate) enum KindFilter {
    /// Match any kind code.
    Any,
    /// Match one specific kind code.
    One(KindBits),
    /// Match either of two specific kind codes.
    Two(KindBits, KindBits),
    /// Match any kind whose bit is set in the 1024-bit `KindMask`.
    Mask(Box<KindMask>),
}

impl From<&KindFilter> for InlineKindsMatch {
    fn from(filter: &KindFilter) -> Self {
        match filter {
            KindFilter::Any => Self::Inline(InlineKinds {
                k0: KIND_WILDCARD,
                k1: KIND_WILDCARD,
            }),
            KindFilter::One(first) if u16::from(*first) != KIND_WILDCARD => {
                Self::Inline(InlineKinds {
                    k0: u16::from(*first),
                    k1: KIND_WILDCARD,
                })
            }
            KindFilter::Two(first, second)
                if u16::from(*first) != KIND_WILDCARD && u16::from(*second) != KIND_WILDCARD =>
            {
                Self::Inline(InlineKinds {
                    k0: u16::from(*first),
                    k1: u16::from(*second),
                })
            }
            KindFilter::One(_) | KindFilter::Two(..) | KindFilter::Mask(_) => Self::Overflow,
        }
    }
}

/// Borrowed static kind specification unifying inline and general kind filters without a trait.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KindSpec<'a> {
    /// Inline 0/1/2-kind specification.
    Inline(InlineKinds),
    /// General borrowed `KindFilter`.
    General(&'a KindFilter),
}

/// Whether a child axis restricts traversal to one named AST field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldScope {
    /// Match any child regardless of field name.
    Any,
    /// Match only children belonging to this named field.
    Field(FieldCode),
}

/// Optional index into `VmProgram::needles` for descendant pre-filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NeedleSlot {
    /// No pre-filter needles attached.
    Absent,
    /// Index into `VmProgram::needles`.
    At(u16),
}

/// Optional capture slot target on an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotTarget {
    /// Do not bind a capture slot.
    Absent,
    /// Bind into this capture slot ordinal.
    Slot(Count),
}

/// Dynamic outer-slot text needle discovered for descendant pre-filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DynNeedleTarget {
    /// No dynamic text needle discovered.
    Absent,
    /// Exact `.text` equality on the target node itself (`target.start <= max_start` bounds `target.end`).
    Root(Count),
    /// Exact `.text` equality on a nested descendant inside `target`'s subtree (unbounded by `target.start`).
    Nested(Count),
}

/// Compile-time ancestor-chain reconstruction depth required for keyed descendant candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DescAncDepth {
    /// No `extra_ancestors` frames need to be pushed (O(1) `cand_anc_counts` only when active).
    None,
    /// Push at most `u16` immediate ancestor frames from `anc_pool` (O(1) bounded by query depth).
    Bounded(u16),
    /// Push the full relative ancestor chain (`nearest`, `ancestor`, or semantic edge present).
    Full,
}

/// Ancestor stack discipline for a child/parent/ancestor axis (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AncScope {
    /// Sub-program does not inspect ancestors; skip stack push/pop.
    None,
    /// Maintain the ancestor stack frame across the sub-program.
    Track,
}

/// Token loading scope for child/descendant axes (resolved at compile time).
#[derive(Clone, Debug)]
pub(crate) enum TokScope {
    /// Load only tokens whose kind bit is set in the mask.
    Filtered(Box<KindMask>),
    /// Load only significant (non-trivia) tokens.
    SignificantOnly,
    /// Load all tokens including trivia/comments.
    All,
}

impl From<&TokScope> for TokenSelection {
    #[inline]
    fn from(scope: &TokScope) -> Self {
        match scope {
            TokScope::All => Self::All,
            TokScope::SignificantOnly => Self::SignificantOnly,
            TokScope::Filtered(mask) => Self::Only(**mask),
        }
    }
}

/// Sibling position pre-filter on a direct child list (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SibPosFilter {
    /// Accept any child index.
    Any,
    /// Skip index `0` because the sub-program requires a preceding sibling.
    NeedsPrev,
    /// Skip the final child because the sub-program requires a following sibling.
    NeedsNext,
    /// Require both a preceding and a following sibling.
    NeedsBoth,
}

/// Whether a keyed sibling edge keys off the clause root or a nested owner slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyOrigin {
    /// Key value comes from a nested bound slot.
    Nested,
    /// Key value comes from the clause root node.
    Root,
}

/// Keyed sibling indexing strategy (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SibKeyMode {
    /// Linear unkeyed sibling scan.
    Unkeyed,
    /// Hash-indexed sibling lookup keyed off the clause root slot.
    KeyedRoot {
        /// Sibling slot ordinal supplying the build-side key.
        sibling: Count,
        /// Owner slot ordinal supplying the probe-side key.
        owner: Count,
        /// Indexed property used as the hash key.
        property: MatchProperty,
        /// `AncScope::Track` when the hash index is cacheable across sibling roots.
        cacheable: AncScope,
    },
    /// Hash-indexed sibling lookup keyed off a nested owner slot.
    KeyedNested {
        /// Sibling slot ordinal supplying the build-side key.
        sibling: Count,
        /// Owner slot ordinal supplying the probe-side key.
        owner: Count,
        /// Indexed property used as the hash key.
        property: MatchProperty,
        /// `AncScope::Track` when the hash index is cacheable across siblings.
        cacheable: AncScope,
    },
}

/// Compile-time resolved execution strategy for one axis edge (8 bytes, zero flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisExec {
    /// Existential probe without emitting sub-bindings.
    ProbeExists,
    /// Negated existential probe (`not exists`).
    ProbeAbsent,
    /// Exact cardinality probe (`count(...) = N`) without sub-bindings.
    ProbeCount(u32),
    /// Lower-bounded cardinality probe (`count(...) > N`) without sub-bindings.
    ProbeMoreThan(u32),
    /// Streaming existential join emitting every matching witness.
    StreamExists,
    /// Streaming first-witness join stopping after the first match.
    StreamFirst,
    /// Retain only the final matching witness (`last`).
    CollectLast,
    /// Collect witnesses and emit only when exact cardinality equals `N`.
    CollectCount(u32),
    /// Collect witnesses and emit only when cardinality exceeds `N`.
    CollectMoreThan(u32),
}
