//! Flat register bytecode VM representation for zero-alloc structural matching.
//!
//! Zero runtime mode flags: every predicate is a discrete opcode and every axis
//! carries a compile-time resolved `AxisExec` strategy. Hot opcodes (`FieldNode`,
//! `ParentNode`, `CaptureWhole`) live inline (`<= 24` bytes, zero `Box` chase).

use super::{
    ByteSet, CapturePattern, CompiledFactTest, CompiledFieldIndexTest, CompiledJoinTest,
    CompiledRegex, EdgeId, LineExact, OpSpellingFilter, RequiredNeedle,
};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgeKey, EdgePath, MatchElement, Navigation};

/// Maximum number of live lexically-scoped node/token registers in one VM frame.
pub(crate) const MAX_VM_REGS: usize = 24;

/// Maximum number of bound capture slots in one match row.
pub(crate) const MAX_VM_SLOTS: usize = 24;

/// Sentinel in `InlineKinds` meaning no kind constraint on this slot.
pub(crate) const KIND_WILDCARD: u16 = u16::MAX;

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

/// Inline 0/1/2-kind filter (4 bytes) embedded directly inside `FieldNode`/`ParentNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineKinds {
    pub(crate) k0: u16,
    pub(crate) k1: u16,
}

impl InlineKinds {
    #[inline]
    pub(crate) fn matches(self, kind: KindBits) -> bool {
        if self.k0 == KIND_WILDCARD {
            return true;
        }
        let raw = u16::from(kind);
        raw == self.k0 || (self.k1 != KIND_WILDCARD && raw == self.k1)
    }
}

/// Static kind membership check shared by inline and general kind filters (zero `dyn`).
pub(crate) trait KindMatcher: Copy {
    fn matches_kind(self, kind: KindBits) -> bool;
}

impl KindMatcher for InlineKinds {
    #[inline]
    fn matches_kind(self, kind: KindBits) -> bool {
        self.matches(kind)
    }
}

impl KindMatcher for &KindFilter {
    #[inline]
    fn matches_kind(self, kind: KindBits) -> bool {
        self.matches(kind)
    }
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

impl KindFilter {
    pub(crate) fn from_kinds(kinds: &[KindBits], mask: TokenSelection) -> Self {
        match kinds {
            [] => Self::Any,
            [a] => Self::One(*a),
            [a, b] => Self::Two(*a, *b),
            _ => match mask {
                TokenSelection::Only(m) => Self::Mask(Box::new(m)),
                TokenSelection::All => Self::List(kinds.into()),
            },
        }
    }

    pub(crate) fn as_inline(&self) -> Option<InlineKinds> {
        match self {
            Self::Any => Some(InlineKinds {
                k0: KIND_WILDCARD,
                k1: KIND_WILDCARD,
            }),
            Self::One(a) if u16::from(*a) != KIND_WILDCARD => Some(InlineKinds {
                k0: u16::from(*a),
                k1: KIND_WILDCARD,
            }),
            Self::Two(a, b)
                if u16::from(*a) != KIND_WILDCARD && u16::from(*b) != KIND_WILDCARD =>
            {
                Some(InlineKinds {
                    k0: u16::from(*a),
                    k1: u16::from(*b),
                })
            }
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn matches(&self, kind: KindBits) -> bool {
        match self {
            Self::Any => true,
            Self::One(a) => kind == *a,
            Self::Two(a, b) => kind == *a || kind == *b,
            Self::Mask(m) => m.contains(kind) == Flag::Raised,
            Self::List(ls) => ls.contains(&kind),
        }
    }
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
    All,
}

impl TokScope {
    #[inline]
    pub(crate) fn selection(&self) -> TokenSelection {
        match self {
            Self::All => TokenSelection::All,
            Self::Filtered(m) => TokenSelection::Only(**m),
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

/// Keyed sibling indexing strategy (resolved at compile time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SibKeyMode {
    Unkeyed,
    KeyedRoot {
        sibling: Count,
        owner: Count,
        property: ryo_plan::pattern_plan::types::MatchProperty,
        cacheable: AncScope,
    },
    KeyedNested {
        sibling: Count,
        owner: Count,
        property: ryo_plan::pattern_plan::types::MatchProperty,
        cacheable: AncScope,
    },
}

/// Boxed payload for `VmOp::CheckOp`.
#[derive(Clone, Debug)]
pub(crate) struct OpCheckData {
    pub(crate) allow: OpSpellingFilter,
    pub(crate) exclude: ByteSet,
}

/// Boxed payload for `VmOp::CheckSource`.
#[derive(Clone, Debug)]
pub(crate) struct SourceCheckData {
    pub(crate) allow: Box<[ByteSet]>,
    pub(crate) exclude: ByteSet,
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
pub(crate) struct ChildAxisData {
    pub(crate) src: u8,
    pub(crate) dst: u8,
    pub(crate) sub_len: u16,
    pub(crate) field: Option<FieldCode>,
    pub(crate) element: MatchElement,
    pub(crate) kinds: KindFilter,
    pub(crate) tok_scope: TokScope,
    pub(crate) through: EdgePath,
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
    pub(crate) needles_idx: Option<u16>,
    /// Optional already-bound outer slot whose exact `.text` bytes must appear inside the owner subtree.
    pub(crate) dyn_needle_slot: Option<Count>,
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
    pub(crate) exec: AxisExec,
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
    /// Inline hot `Node`-only `Field(field)` with 0/1/2 kinds (zero `Box` indirection!).
    FieldNode {
        src: u8,
        dst: u8,
        field: FieldCode,
        kinds: InlineKinds,
        sub_len: u16,
        exec: AxisExec,
        anc: AncScope,
    },
    /// Multi-kind (>2) `Node`-only `Field(field)`.
    FieldNodeMulti(Box<NodeAxisData>),
    /// Inline hot `Node`-only `Parent` with 0/1/2 kinds (zero `Box` indirection!).
    ParentNode {
        src: u8,
        dst: u8,
        kinds: InlineKinds,
        sub_len: u16,
        exec: AxisExec,
        anc: AncScope,
    },
    /// Multi-kind (>2) `Node`-only `Parent`.
    ParentNodeMulti(Box<NodeAxisData>),
    /// Direct `Node`-only `Nearest` ancestor navigation.
    NearestNode(Box<NodeAxisData>),
    /// Direct `Node`-only `Ancestor` navigation.
    AncestorNode(Box<NodeAxisData>),
    /// Inline hot whole-span capture into `slot` (zero `Box`, zero recursion!).
    CaptureWhole { reg: u8, slot: Count },
    /// Sub-span regex/escape-pair capture or pure pattern test.
    CapturePattern {
        reg: u8,
        slot: Option<Count>,
        pattern: Box<CapturePattern>,
    },
    /// Source span starts with `prefix`.
    CheckPrefix { reg: u8, prefix: Box<[u8]> },
    /// Source span does not start with `prefix`.
    ExcludePrefix { reg: u8, prefix: Box<[u8]> },
    /// Inline numeric fact check on `regs[reg]`.
    CheckFactNum {
        reg: u8,
        prop: SyntaxProperty,
        op: Comparison,
        expected: i64,
    },
    /// Inline exact bytes fact check on `regs[reg]`.
    CheckFactBytes {
        reg: u8,
        prop: SyntaxProperty,
        op: Comparison,
        expected: Box<[u8]>,
    },
    /// General fact test (ByteSet / Regex) on `regs[reg]`.
    CheckFact { reg: u8, test: Box<CompiledFactTest> },
    /// Disjunctive fact OR group on `regs[reg]`.
    CheckFactOr {
        reg: u8,
        tests: Box<[CompiledFactTest]>,
    },
    /// Field ordinal check on `regs[reg]`.
    CheckFieldIndex {
        reg: u8,
        test: CompiledFieldIndexTest,
    },
    /// Operator tag membership check on `regs[reg]`.
    CheckTag { reg: u8, tags: Box<[KindBits]> },
    /// Operator spelling include/exclude check on `regs[reg]`.
    CheckOp { reg: u8, data: Box<OpCheckData> },
    /// Exact source text include/exclude check on `regs[reg]`.
    CheckSource { reg: u8, data: Box<SourceCheckData> },
    /// Line number / line-head check on `regs[reg]`.
    CheckLine {
        reg: u8,
        line_head: AncScope,
        exact: LineExact,
    },
    /// Positive/negative regex + required needle check on `regs[reg]`.
    CheckRegex { reg: u8, data: Box<RegexCheckData> },
    /// Join test comparing `regs[self_reg]` against an already-bound slot in `slots`.
    CheckJoin { self_reg: u8, join_idx: u16 },
    /// General child/field/token/`through` navigation.
    ChildAxis(Box<ChildAxisData>),
    /// `Descendant` navigation with grammar `skip_mask`, `Outside` stops, and owner needles.
    DescendantAxis(Box<DescAxisData>),
    /// Sibling navigation (`After`/`Before`/`Prev`/`Prior`/`Next`/`Leading`).
    SiblingAxis(Box<SibAxisData>),
    /// End of a sealed sub-block.
    EndSub,
    /// Emit current capture row directly into `hits`.
    Emit,
}

/// Compiled flat register bytecode program for one clause.
#[derive(Clone, Debug, Default)]
pub(crate) struct VmProgram {
    pub(crate) ops: Box<[VmOp]>,
    pub(crate) joins: Box<[CompiledJoinTest]>,
    pub(crate) needles: Box<[Box<[RequiredNeedle]>]>,
}

/// Helper converting `EdgeKey` into `SibKeyMode` at compile time.
pub(crate) const fn resolve_sib_key(
    key: EdgeKey,
    key_is_root: bool,
    cacheable: bool,
) -> SibKeyMode {
    let c = if cacheable {
        AncScope::Track
    } else {
        AncScope::None
    };
    match key {
        EdgeKey::Unkeyed => SibKeyMode::Unkeyed,
        EdgeKey::Equal {
            sibling,
            owner,
            property,
        } if key_is_root => SibKeyMode::KeyedRoot {
            sibling,
            owner,
            property,
            cacheable: c,
        },
        EdgeKey::Equal {
            sibling,
            owner,
            property,
        } => SibKeyMode::KeyedNested {
            sibling,
            owner,
            property,
            cacheable: c,
        },
    }
}
