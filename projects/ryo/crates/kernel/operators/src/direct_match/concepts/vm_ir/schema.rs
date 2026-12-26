//! Leaf compiled VM bytecode, kind filter, needle/regex, and dispatch trie IR structures.

use memchr::memmem::Finder;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge, TokenSelection};
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchElement, MatchProperty, Navigation, Wrapper, WrapperField,
};
use ryo_table::table::types::Count;
use std::slice;

/// Sentinel in `InlineKinds` meaning no kind constraint on this slot.
pub(crate) const KIND_WILDCARD: u16 = u16::MAX;

/// Sentinel `TrieId` meaning no trie node.
pub(crate) const TRIE_EMPTY: TrieId = TrieId(u32::MAX);

/// Unique compiled edge identifier within one clause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct EdgeId(pub(crate) u32);

/// Dense 32-bit index into `DirectProgram::trie_arena` (`u32::MAX` = empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrieId(pub(crate) u32);

impl Default for TrieId {
    fn default() -> Self {
        TRIE_EMPTY
    }
}

/// Compact per-clause pre-matcher guard checked only on live clauses reaching a trie leaf.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClauseFastGate {
    pub(crate) min_len: u16,
    pub(crate) needle_a: u8,
    pub(crate) needle_b: u8,
    pub(crate) flags: u8,
    pub(crate) max_end: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum LineExact {
    Any,
    Exact(Count),
}

#[derive(Clone, Debug)]
pub(crate) enum OpSpellingFilter {
    Any,
    OneOf(Box<[Box<[u8]>]>),
    Impossible,
}

#[derive(Clone, Debug)]
pub(crate) enum CapturePattern {
    Whole,
    Group(Box<Regex>),
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledNeedle {
    Empty,
    Byte(u8),
    NonAscii,
    Finder(Box<[u8]>, Finder<'static>),
}

impl From<Box<[u8]>> for CompiledNeedle {
    fn from(bytes: Box<[u8]>) -> Self {
        match bytes.as_ref() {
            [] => Self::Empty,
            [b] => Self::Byte(*b),
            slice => {
                let finder = Finder::new(slice).into_owned();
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
            Self::Byte(b) => slice::from_ref(b),
            Self::Finder(b, _) => b,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum RequiredNeedle {
    AnyOf(Box<[CompiledNeedle]>),
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledRegex {
    StartsWith(Box<[u8]>),
    EndsWith(Box<[u8]>),
    ExactOneOf(Box<[Box<[u8]>]>),
    SingleByteClass([u64; 2]),
    Full { regex: Regex, min_len: usize },
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledFactConst {
    Number(i64),
    Bytes(Box<[u8]>),
    ByteSet(Box<[Box<[u8]>]>),
    Regex(Box<CompiledRegex>),
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledFactTest {
    pub(crate) property: SyntaxProperty,
    pub(crate) operator: Comparison,
    pub(crate) expected: CompiledFactConst,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CompiledFieldIndexTest {
    pub(crate) operator: Comparison,
    pub(crate) expected: Count,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JoinAffix {
    None,
    StripPrefix(Box<[u8]>),
    StripSuffix(Box<[u8]>),
    Add(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinTarget {
    Slot(Count),
    SelfCand,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinTest {
    pub(crate) other: JoinTarget,
    pub(crate) other_prop: MatchProperty,
    pub(crate) other_affix: JoinAffix,
    pub(crate) self_prop: MatchProperty,
    pub(crate) self_affix: JoinAffix,
    pub(crate) operator: Comparison,
}

/// Whether a keyed child/field self-join requires candidates strictly after the owner's start offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyOrderGuard {
    Any,
    AfterOwnerStart,
}

/// Inline 0/1/2-kind filter (4 bytes) embedded directly inside `FieldNode`/`ParentNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineKinds {
    pub(crate) k0: u16,
    pub(crate) k1: u16,
}

/// Outcome of attempting to represent a `KindFilter` inline in 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineKindsMatch {
    Overflow,
    Inline(InlineKinds),
}

/// General kind membership filter (`KindMask` boxed so it stays 16 bytes).
#[derive(Clone, Debug)]
pub(crate) enum KindFilter {
    Any,
    One(KindBits),
    Two(KindBits, KindBits),
    Mask(Box<KindMask>),
    List(Box<[KindBits]>),
}

impl From<(&[KindBits], TokenSelection)> for KindFilter {
    fn from((kinds, mask): (&[KindBits], TokenSelection)) -> Self {
        match kinds {
            [] => Self::Any,
            [a] => Self::One(*a),
            [a, b] => Self::Two(*a, *b),
            _ => match mask {
                TokenSelection::Only(m) => Self::Mask(Box::new(m)),
                TokenSelection::All | TokenSelection::SignificantOnly => Self::List(kinds.into()),
            },
        }
    }
}

impl From<&KindFilter> for InlineKindsMatch {
    fn from(filter: &KindFilter) -> Self {
        match filter {
            KindFilter::Any => Self::Inline(InlineKinds {
                k0: KIND_WILDCARD,
                k1: KIND_WILDCARD,
            }),
            KindFilter::One(a) if u16::from(*a) != KIND_WILDCARD => Self::Inline(InlineKinds {
                k0: u16::from(*a),
                k1: KIND_WILDCARD,
            }),
            KindFilter::Two(a, b)
                if u16::from(*a) != KIND_WILDCARD && u16::from(*b) != KIND_WILDCARD =>
            {
                Self::Inline(InlineKinds {
                    k0: u16::from(*a),
                    k1: u16::from(*b),
                })
            }
            _ => Self::Overflow,
        }
    }
}

/// Borrowed static kind specification unifying inline and general kind filters without a trait.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KindSpec<'a> {
    Inline(InlineKinds),
    General(&'a KindFilter),
}

/// Whether a child axis restricts traversal to one named AST field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldScope {
    Any,
    Field(FieldCode),
}

/// Optional index into `VmProgram::needles` for descendant pre-filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NeedleSlot {
    Absent,
    At(u16),
}

/// Optional capture slot target on an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotTarget {
    Absent,
    Slot(Count),
}

/// Ancestor stack discipline for a child/parent/ancestor axis (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AncScope {
    None,
    Track,
}

/// Token loading scope for child/descendant axes (resolved at compile time).
#[derive(Clone, Debug)]
pub(crate) enum TokScope {
    Filtered(Box<KindMask>),
    SignificantOnly,
    All,
}

impl From<&TokScope> for TokenSelection {
    #[inline]
    fn from(scope: &TokScope) -> Self {
        match scope {
            TokScope::All => Self::All,
            TokScope::SignificantOnly => Self::SignificantOnly,
            TokScope::Filtered(m) => Self::Only(**m),
        }
    }
}

/// Sibling position pre-filter on a direct child list (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SibPosFilter {
    Any,
    NeedsPrev,
    NeedsNext,
    NeedsBoth,
}

/// Whether a keyed sibling edge keys off the clause root or a nested owner slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyOrigin {
    Nested,
    Root,
}

/// Whether a keyed sibling index can be cached across sibling rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheMode {
    Uncached,
    Cacheable,
}

/// Keyed sibling indexing strategy (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SibKeyMode {
    Unkeyed,
    KeyedRoot {
        sibling: Count,
        owner: Count,
        property: MatchProperty,
        cacheable: AncScope,
    },
    KeyedNested {
        sibling: Count,
        owner: Count,
        property: MatchProperty,
        cacheable: AncScope,
    },
}

/// Compile-time resolved execution strategy for one axis edge (8 bytes, zero flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisExec {
    ProbeExists,
    ProbeAbsent,
    ProbeCount(u32),
    ProbeMoreThan(u32),
    StreamExists,
    StreamFirst,
    CollectLast,
    CollectCount(u32),
    CollectMoreThan(u32),
}

/// Boxed payload for `VmOp::CheckOp`.
#[derive(Clone, Debug)]
pub(crate) struct OpCheckData {
    pub(crate) allow: OpSpellingFilter,
    pub(crate) exclude: Box<[Box<[u8]>]>,
}

/// Boxed payload for `VmOp::CheckSource`.
#[derive(Clone, Debug)]
pub(crate) struct SourceCheckData {
    pub(crate) allow: Box<[Box<[Box<[u8]>]>]>,
    pub(crate) exclude: Box<[Box<[u8]>]>,
}

/// Boxed payload for `VmOp::CheckRegex`.
#[derive(Clone, Debug)]
pub(crate) struct RegexCheckData {
    pub(crate) needles: Box<[RequiredNeedle]>,
    pub(crate) matches: Box<[CompiledRegex]>,
    pub(crate) excludes: Box<[CompiledRegex]>,
}

/// Boxed payload for `VmOp::ChildAxis`.
#[derive(Clone, Debug)]
pub(crate) struct SemanticEdgeData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) edge: SemanticEdge,
    pub(crate) kinds: KindFilter,
    pub(crate) exec: AxisExec,
    pub(crate) anc: AncScope,
}

/// One compiled branch of a multi-branch, unfielded, or predicated wrapper step.
#[derive(Clone, Debug)]
pub(crate) struct CompiledWrapperBranch {
    pub(crate) kind: KindBits,
    pub(crate) field: WrapperField,
    pub(crate) tags: Box<[KindBits]>,
    pub(crate) op_spellings: OpSpellingFilter,
    pub(crate) exclude_op_spellings: Box<[Box<[u8]>]>,
    pub(crate) source_one_of: Box<[Box<[Box<[u8]>]>]>,
    pub(crate) exclude_source_one_of: Box<[Box<[u8]>]>,
    pub(crate) fact_tests: Box<[CompiledFactTest]>,
    pub(crate) matches: Box<[CompiledRegex]>,
    pub(crate) excludes: Box<[CompiledRegex]>,
}

/// Compiled wrapper-traversal policy for `ChildAxisData`.
#[derive(Clone, Debug)]
pub(crate) enum CompiledChildThrough {
    Direct,
    Through(Wrapper),
    ThroughAny(Box<[CompiledWrapperBranch]>),
}

#[derive(Clone, Debug)]
pub(crate) struct ChildAxisData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) field: FieldScope,
    pub(crate) element: MatchElement,
    pub(crate) kinds: KindFilter,
    pub(crate) tok_scope: TokScope,
    pub(crate) through: CompiledChildThrough,
    pub(crate) pos_filter: SibPosFilter,
    pub(crate) exec: AxisExec,
    pub(crate) anc: AncScope,
}

/// Boxed payload for `VmOp::DescendantAxis`.
#[derive(Clone, Debug)]
pub(crate) struct DescAxisData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) element: MatchElement,
    pub(crate) kinds: KindFilter,
    pub(crate) tok_scope: TokScope,
    pub(crate) stops: Box<[KindBits]>,
    pub(crate) skip_mask: Box<KindMask>,
    pub(crate) needles_idx: NeedleSlot,
    pub(crate) dyn_needle_slot: SlotTarget,
    pub(crate) exec: AxisExec,
}

/// Boxed payload for `VmOp::SiblingAxis`.
#[derive(Clone, Debug)]
pub(crate) struct SibAxisData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) edge_id: EdgeId,
    pub(crate) nav: Navigation,
    pub(crate) element: MatchElement,
    pub(crate) kinds: KindFilter,
    pub(crate) key_mode: SibKeyMode,
    pub(crate) order_guard: KeyOrderGuard,
    pub(crate) exec: AxisExec,
    pub(crate) anc: AncScope,
}

/// Boxed payload for multi-kind (>2) `FieldNodeMulti` / `ParentNodeMulti` / `NearestNode` / `AncestorNode`.
#[derive(Clone, Debug)]
pub(crate) struct NodeAxisData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) field: FieldCode,
    pub(crate) kinds: KindFilter,
    pub(crate) stops: Box<[KindBits]>,
    pub(crate) exec: AxisExec,
    pub(crate) anc: AncScope,
}

/// One compact flat bytecode instruction in a compiled `VmProgram` (`<= 24` bytes).
#[derive(Clone, Debug)]
pub(crate) enum VmOp {
    FieldNode {
        src: u8,
        dst: u8,
        field: FieldCode,
        kinds: InlineKinds,
        sub_len: u16,
        exec: AxisExec,
        anc: AncScope,
    },
    FieldNodeMulti(Box<NodeAxisData>),
    ParentNode {
        src: u8,
        dst: u8,
        kinds: InlineKinds,
        sub_len: u16,
        exec: AxisExec,
        anc: AncScope,
    },
    ParentNodeMulti(Box<NodeAxisData>),
    NearestNode(Box<NodeAxisData>),
    AncestorNode(Box<NodeAxisData>),
    SemanticEdge(Box<SemanticEdgeData>),
    CaptureWhole { reg: u8, slot: Count },
    CapturePattern {
        reg: u8,
        slot: SlotTarget,
        pattern: Box<CapturePattern>,
    },
    CheckPrefix { reg: u8, prefix: Box<[u8]> },
    ExcludePrefix { reg: u8, prefix: Box<[u8]> },
    CheckFactNum {
        reg: u8,
        prop: SyntaxProperty,
        op: Comparison,
        expected: i64,
    },
    CheckFactBytes {
        reg: u8,
        prop: SyntaxProperty,
        op: Comparison,
        expected: Box<[u8]>,
    },
    CheckFact { reg: u8, test: Box<CompiledFactTest> },
    CheckFactOr {
        reg: u8,
        tests: Box<[CompiledFactTest]>,
    },
    CheckFieldIndex {
        reg: u8,
        test: CompiledFieldIndexTest,
    },
    CheckTag { reg: u8, tags: Box<[KindBits]> },
    CheckOp { reg: u8, data: Box<OpCheckData> },
    CheckSource { reg: u8, data: Box<SourceCheckData> },
    CheckLine {
        reg: u8,
        line_head: AncScope,
        exact: LineExact,
    },
    CheckRegex { reg: u8, data: Box<RegexCheckData> },
    CheckJoin { self_reg: u8, join_idx: u16 },
    ChildAxis(Box<ChildAxisData>),
    DescendantAxis(Box<DescAxisData>),
    SiblingAxis(Box<SibAxisData>),
    EndSub,
    Emit,
}

/// Compiled flat register bytecode program for one clause.
#[derive(Clone, Debug, Default)]
pub(crate) struct VmProgram {
    pub(crate) ops: Box<[VmOp]>,
    pub(crate) joins: Box<[CompiledJoinTest]>,
    pub(crate) needles: Box<[Box<[RequiredNeedle]>]>,
}

/// Packed `(word_idx, mask)` bitmask over contiguous-kind `ClauseId`s with inline 1-word fast-path.
#[derive(Clone, Debug)]
pub(crate) struct ClauseSet {
    pub(crate) word0: u16,
    pub(crate) mask0: u64,
    pub(crate) extra: Box<[(u16, u64)]>,
}

impl Default for ClauseSet {
    fn default() -> Self {
        Self {
            word0: 0,
            mask0: 0,
            extra: Box::new([]),
        }
    }
}

impl From<Vec<u16>> for ClauseSet {
    fn from(mut ids: Vec<u16>) -> Self {
        if ids.is_empty() {
            return Self::default();
        }
        ids.sort_unstable();
        ids.dedup();
        let mut words: Vec<(u16, u64)> = Vec::new();
        for id in ids {
            let w = id >> 6;
            let bit = 1_u64 << (id & 63);
            if let Some(last) = words.last_mut()
                && last.0 == w
            {
                last.1 |= bit;
            } else {
                words.push((w, bit));
            }
        }
        let (word0, mask0) = words[0];
        let extra = if words.len() > 1 {
            words[1..].to_vec().into_boxed_slice()
        } else {
            Box::new([])
        };
        Self {
            word0,
            mask0,
            extra,
        }
    }
}

/// Fast byte-slice to `TrieId` lookup with length, exact-length bitmask, and ASCII edge-byte pre-filters.
#[derive(Clone, Debug, Default)]
pub(crate) enum TextTrie {
    #[default]
    Empty,
    Small(Box<[(Box<[u8]>, TrieId)]>),
    Hash {
        min_len: u16,
        max_len: u16,
        len_mask: u64,
        first_byte: [u64; 2],
        last_byte: [u64; 2],
        map: FxHashMap<Box<[u8]>, TrieId>,
    },
}

impl From<Vec<(Box<[u8]>, TrieId)>> for TextTrie {
    fn from(mut entries: Vec<(Box<[u8]>, TrieId)>) -> Self {
        if entries.is_empty() {
            return Self::Empty;
        }
        if entries.len() <= 3 {
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            return Self::Small(entries.into_boxed_slice());
        }
        let mut min_len = usize::MAX;
        let mut max_len = 0_usize;
        let mut len_mask = 0_u64;
        let mut first_byte = [0_u64; 2];
        let mut last_byte = [0_u64; 2];
        let mut all_first_ascii = true;
        let mut all_last_ascii = true;
        let raw: FxHashMap<Box<[u8]>, TrieId> = entries.into_iter().collect();
        for k in raw.keys() {
            let len = k.len();
            min_len = min_len.min(len);
            max_len = max_len.max(len);
            if len < 64 {
                len_mask |= 1_u64 << len;
            }
            match k.first().copied() {
                Some(b) if b < 128 => {
                    first_byte[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                }
                _ => all_first_ascii = false,
            }
            match k.last().copied() {
                Some(b) if b < 128 => {
                    last_byte[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                }
                _ => all_last_ascii = false,
            }
        }
        if !all_first_ascii {
            first_byte = [u64::MAX; 2];
        }
        if !all_last_ascii {
            last_byte = [u64::MAX; 2];
        }
        Self::Hash {
            min_len: u16::try_from(min_len).unwrap_or(0),
            max_len: u16::try_from(max_len).unwrap_or(u16::MAX),
            len_mask,
            first_byte,
            last_byte,
            map: raw,
        }
    }
}

/// Compact `u16 -> TrieId` dispatch table (inline 0/1/2 entries, dense LUT for `>= 3`).
#[derive(Clone, Debug, Default)]
pub(crate) enum KindLut {
    #[default]
    Empty,
    One(u16, TrieId),
    Two(u16, TrieId, u16, TrieId),
    Table {
        kind_to_slot: Box<[u8]>,
        slots: Box<[TrieId]>,
    },
}

impl From<Vec<(u16, TrieId)>> for KindLut {
    fn from(pairs: Vec<(u16, TrieId)>) -> Self {
        match pairs.as_slice() {
            [] => Self::Empty,
            &[(k0, id0)] => Self::One(k0, id0),
            &[(k0, id0), (k1, id1)] => Self::Two(k0, id0, k1, id1),
            _ => {
                let table_len = pairs
                    .iter()
                    .map(|&(k, _)| usize::from(k) + 1)
                    .max()
                    .unwrap_or(0);
                let mut kind_to_slot = vec![u8::MAX; table_len];
                let mut slots = Vec::with_capacity(pairs.len());
                for (k, id) in pairs {
                    if let Ok(slot) = u8::try_from(slots.len())
                        && slot < u8::MAX
                    {
                        kind_to_slot[usize::from(k)] = slot;
                        slots.push(id);
                    }
                }
                Self::Table {
                    kind_to_slot: kind_to_slot.into_boxed_slice(),
                    slots: slots.into_boxed_slice(),
                }
            }
        }
    }
}

/// Same-node single-key discriminator behind `TrieNode::Split`.
#[derive(Clone, Debug)]
pub(crate) enum SplitKey {
    Tag(KindLut),
    Text(TextTrie),
    StaticName(TextTrie),
    QualifiedName(TextTrie),
    BindingState(TextTrie),
    BindingAccess(TextTrie),
    BindingKind(TextTrie),
    Op(TextTrie),
    ParentKind(KindLut),
    FirstByte {
        lut: Box<[u8; 128]>,
        buckets: Box<[TrieId]>,
        non_ascii: TrieId,
    },
    HasByte {
        byte: u8,
        next: TrieId,
    },
}

/// One node stored contiguously inside `DirectProgram::trie_arena` (zero `Box<GuardedTrie>` hops).
#[derive(Clone, Debug)]
pub(crate) enum TrieNode {
    SingleLeaf {
        cid: u16,
        word: u16,
        bit: u64,
        gate: ClauseFastGate,
    },
    Leaf(ClauseSet),
    Split {
        live: ClauseSet,
        key: SplitKey,
        fallback: TrieId,
    },
    Field {
        live: ClauseSet,
        field: FieldCode,
        by_kind: KindLut,
        any_kind: TrieId,
        absent: TrieId,
        fallback: TrieId,
    },
    ChildKind {
        live: ClauseSet,
        by_kind: KindLut,
        fallback: TrieId,
    },
    ResetToRoot { live: ClauseSet, next: TrieId },
}
