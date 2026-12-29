//! Flat register bytecode instructions (`VmOp`) and their boxed payloads.

use super::schema::{
    AncScope, AxisExec, CapturePattern, CompiledFactTest, CompiledFieldIndexTest, CompiledJoinTest,
    CompiledRegex, DescAncDepth, DynNeedleTarget, EdgeId, FieldScope, InlineKinds, KeyOrderGuard,
    KindFilter, LineExact, NeedleSlot, OpSpellingFilter, RequiredNeedle, SibKeyMode, SibPosFilter,
    SlotTarget, TokScope,
};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchElement, MatchProperty, Navigation, Wrapper, WrapperField,
};
use ryo_table::table::types::Count;
use std::cmp::Ordering;

/// Boxed payload for `VmOp::CheckOp`.
#[derive(Clone, Debug)]
pub(crate) struct OpCheckData {
    /// Allowed operator spellings.
    pub(crate) allow: OpSpellingFilter,
    /// Excluded operator spellings.
    pub(crate) exclude: Box<[Box<[u8]>]>,
}

/// One exact-text alternative group (`source in [...]`).
pub(crate) type ByteWordGroup = Box<[Box<[u8]>]>;

/// Boxed payload for `VmOp::CheckSource`.
#[derive(Clone, Debug)]
pub(crate) struct SourceCheckData {
    /// Conjunctive list of allowed byte-slice sets.
    pub(crate) allow: Box<[ByteWordGroup]>,
    /// Excluded exact byte slices.
    pub(crate) exclude: ByteWordGroup,
}

/// Boxed payload for `VmOp::CheckRegex`.
#[derive(Clone, Debug)]
pub(crate) struct RegexCheckData {
    /// Required pre-filter needles checked before regexes.
    pub(crate) needles: Box<[RequiredNeedle]>,
    /// Positive compiled regexes that must all match.
    pub(crate) matches: Box<[CompiledRegex]>,
    /// Negative compiled regexes that must all fail.
    pub(crate) excludes: Box<[CompiledRegex]>,
}

/// One column descriptor for `VmOp::CheckTupleSet`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VmTupleCol {
    /// Bound capture slot ordinal to read from.
    pub(crate) slot: Count,
    /// Property extracted from the bound slot.
    pub(crate) property: MatchProperty,
    /// Whether the extracted text is ASCII-lowercased before hashing.
    pub(crate) lower: Flag,
}

/// Boxed payload for `VmOp::CheckTupleSet` (in-VM filtering before `StructuralHit` allocation).
#[derive(Clone, Debug)]
pub(crate) struct VmTupleSetCheck {
    /// Ordered column descriptors forming the lookup tuple.
    pub(crate) cols: Box<[VmTupleCol]>,
    /// Raised for `not in`, lowered for `in`.
    pub(crate) negated: Flag,
    /// Length-prefixed encoded tuple membership set.
    pub(crate) set: FxHashSet<Box<[u8]>>,
}

/// Boxed payload for `VmOp::SemanticEdge`.
#[derive(Clone, Debug)]
pub(crate) struct SemanticEdgeData {
    /// Source register holding the anchor node.
    pub(crate) src: u8,
    /// Destination register receiving each resolved target node.
    pub(crate) dst: u8,
    /// Sub-program instruction length terminated by `VmOp::EndSub`.
    pub(crate) sub_len: u16,
    /// Unique edge ordinal used for per-session memoization.
    pub(crate) memo_id: EdgeId,
    /// Semantic relation edge kind to traverse.
    pub(crate) edge: SemanticEdge,
    /// Kind filter applied to resolved target nodes.
    pub(crate) kinds: KindFilter,
    /// Quantifier execution strategy for this edge.
    pub(crate) exec: AxisExec,
    /// Ancestor tracking discipline for the sub-program.
    pub(crate) anc: AncScope,
}

/// One compiled branch of a multi-branch, unfielded, or predicated wrapper step.
#[derive(Clone, Debug)]
pub(crate) struct CompiledWrapperBranch {
    /// Wrapper node kind that activates this peeling branch.
    pub(crate) kind: KindBits,
    /// Inner field to descend through, or any child when unfielded.
    pub(crate) field: WrapperField,
    /// Required operator tag kinds on the wrapper node.
    pub(crate) tags: Box<[KindBits]>,
    /// Allowed operator spellings on the wrapper node.
    pub(crate) op_spellings: OpSpellingFilter,
    /// Excluded operator spellings on the wrapper node.
    pub(crate) exclude_op_spellings: Box<[Box<[u8]>]>,
    /// Allowed exact source text sets on the wrapper node.
    pub(crate) source_one_of: Box<[ByteWordGroup]>,
    /// Excluded exact source texts on the wrapper node.
    pub(crate) exclude_source_one_of: ByteWordGroup,
    /// Pushed single-slot fact predicates on the wrapper node.
    pub(crate) fact_tests: Box<[CompiledFactTest]>,
    /// Positive compiled regexes on the wrapper node.
    pub(crate) matches: Box<[CompiledRegex]>,
    /// Negative compiled regexes on the wrapper node.
    pub(crate) excludes: Box<[CompiledRegex]>,
}

/// Compiled wrapper-traversal policy for `ChildAxisData`.
#[derive(Clone, Debug)]
pub(crate) enum CompiledChildThrough {
    /// Direct child/field edge without wrapper peeling.
    Direct,
    /// Single wrapper kind+field peeling chain.
    Through(Wrapper),
    /// Multi-branch or predicated wrapper peeling set.
    ThroughAny(Box<[CompiledWrapperBranch]>),
}

/// Boxed payload for `VmOp::ChildAxis`.
#[derive(Clone, Debug)]
pub(crate) struct ChildAxisData {
    /// Source register holding the parent node.
    pub(crate) src: u8,
    /// Destination register receiving each matching child/token.
    pub(crate) dst: u8,
    /// Sub-program instruction length terminated by `VmOp::EndSub`.
    pub(crate) sub_len: u16,
    /// Optional field restriction on the child edge.
    pub(crate) field: FieldScope,
    /// Whether this axis yields AST nodes or lexical tokens.
    pub(crate) element: MatchElement,
    /// Kind filter applied to yielded candidates.
    pub(crate) kinds: KindFilter,
    /// Token selection filter used when reading child tokens.
    pub(crate) tok_scope: TokScope,
    /// Optional wrapper-peeling specification.
    pub(crate) through: CompiledChildThrough,
    /// Sibling-position pre-filter applied to direct child lists.
    pub(crate) pos_filter: SibPosFilter,
    /// Quantifier execution strategy for this edge.
    pub(crate) exec: AxisExec,
    /// Ancestor tracking discipline for the sub-program.
    pub(crate) anc: AncScope,
}

/// Compile-time lower span bound extracted from `self.start >/>= other.start/end` on a descendant axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DescLowerBound {
    /// No lower offset pruning bound.
    Unbounded,
    /// Require candidate `start > slot.start`.
    AfterStart(Count),
    /// Require candidate `start >= slot.start`.
    AtLeastStart(Count),
    /// Require candidate `start >= slot.end`.
    AtLeastEnd(Count),
}

/// Compile-time upper span bound extracted from `self.start/end </<= other.start/end` on a descendant axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DescUpperBound {
    /// No upper offset pruning bound.
    Unbounded,
    /// Require candidate `start < slot.start`.
    BeforeStart(Count),
    /// Require candidate `start <= slot.start`.
    AtMostStart(Count),
    /// Require candidate `end < slot.end`.
    BeforeEnd(Count),
}

/// Boxed payload for `VmOp::DescendantAxis`.
#[derive(Clone, Debug)]
pub(crate) struct DescAxisData {
    /// Source register holding the subtree root.
    pub(crate) src: u8,
    /// Destination register receiving each matching descendant.
    pub(crate) dst: u8,
    /// Sub-program instruction length terminated by `VmOp::EndSub`.
    pub(crate) sub_len: u16,
    /// Unique edge ordinal used for keyed descendant index caching.
    pub(crate) edge_id: EdgeId,
    /// Whether this axis yields AST nodes or lexical tokens.
    pub(crate) element: MatchElement,
    /// Kind filter applied to yielded descendants.
    pub(crate) kinds: KindFilter,
    /// Token selection filter used when reading descendant tokens.
    pub(crate) tok_scope: TokScope,
    /// Boundary node kinds that halt further descent (`outside(...)`).
    pub(crate) stops: Box<[KindBits]>,
    /// Grammar closure mask of subtrees that can reach `kinds`.
    pub(crate) skip_mask: Box<KindMask>,
    /// Unkeyed vs hash-keyed descendant lookup mode.
    pub(crate) key_mode: SibKeyMode,
    /// Optional pre-filter needle table index in `VmProgram::needles`.
    pub(crate) needles_idx: NeedleSlot,
    /// Optional dynamic needle slot whose text must appear in the target or subtree.
    pub(crate) dyn_needle: DynNeedleTarget,
    /// Lower byte-offset pruning bound relative to a previously bound slot.
    pub(crate) min_bound: DescLowerBound,
    /// Upper byte-offset pruning bound relative to a previously bound slot.
    pub(crate) max_bound: DescUpperBound,
    /// Raised when tokens can be scanned flat without nested AST traversal.
    pub(crate) flat_tokens: Flag,
    /// Quantifier execution strategy for this edge.
    pub(crate) exec: AxisExec,
    /// Ancestor tracking discipline for the sub-program.
    pub(crate) anc: AncScope,
    /// Compile-time ancestor-chain reconstruction depth for keyed descendant candidates.
    pub(crate) anc_depth: DescAncDepth,
}

/// Exact ordinal space selected by a sibling operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DirectItemsGranularity {
    /// Only direct AST child nodes are cached.
    NodesOnly,
    /// Significant predecessors before projecting any token ordinals.
    SignificantTokens,
    /// Direct AST child nodes interleaved with all tokens including trivia.
    AllTokens,
}

/// Candidate set for a non-binding range predicate.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SiblingRange {
    /// Each sibling may independently satisfy the subprogram.
    All,
    /// Only a new prefix extremum can turn a failed ordered comparison into a match.
    PriorExtreme(OrderedProbe),
}

/// A sibling name ordered against the name of its own root.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OrderedProbe {
    /// Ordering that replaces the current witness.
    pub(crate) improves: Ordering,
    /// Capture binding on the right side of the comparison.
    pub(crate) other: Count,
    /// Original comparison, including strictness.
    pub(crate) operator: Comparison,
}

/// Boxed payload for `VmOp::SiblingAxis`.
#[derive(Clone, Debug)]
pub(crate) struct SibAxisData {
    /// Source register holding the anchor sibling.
    pub(crate) src: u8,
    /// Destination register receiving each matching sibling.
    pub(crate) dst: u8,
    /// Sub-program instruction length terminated by `VmOp::EndSub`.
    pub(crate) sub_len: u16,
    /// Unique edge ordinal used for keyed sibling index caching.
    pub(crate) edge_id: EdgeId,
    /// Sibling navigation direction (`After`, `Before`, `Prev`, `Next`, `Prior`, `Leading`).
    pub(crate) nav: Navigation,
    /// Whether this axis yields AST nodes, tokens, or source lines.
    pub(crate) element: MatchElement,
    /// Kind filter applied to yielded siblings.
    pub(crate) kinds: KindFilter,
    /// Unkeyed vs hash-keyed sibling lookup mode.
    pub(crate) key_mode: SibKeyMode,
    /// Range reduction proved by the complete sibling subprogram.
    pub(crate) range: SiblingRange,
    /// Optional monotonic offset guard for keyed sibling self-joins.
    pub(crate) order_guard: KeyOrderGuard,
    /// Quantifier execution strategy for this edge.
    pub(crate) exec: AxisExec,
    /// Ancestor tracking discipline for the sub-program.
    pub(crate) anc: AncScope,
}

/// Boxed payload for multi-kind (>2) `FieldNodeMulti` / `ParentNodeMulti` / `NearestNode` / `AncestorNode`.
#[derive(Clone, Debug)]
pub(crate) struct NodeAxisData {
    /// Source register holding the anchor node.
    pub(crate) src: u8,
    /// Destination register receiving each matching node.
    pub(crate) dst: u8,
    /// Sub-program instruction length terminated by `VmOp::EndSub`.
    pub(crate) sub_len: u16,
    /// Unique edge ordinal used for ancestor/parent memoization.
    pub(crate) memo_id: EdgeId,
    /// Named field code for `FieldNodeMulti` (`FieldCode(0)` otherwise).
    pub(crate) field: FieldCode,
    /// Kind filter applied to yielded nodes.
    pub(crate) kinds: KindFilter,
    /// Boundary node kinds that halt upward traversal (`outside(...)`).
    pub(crate) stops: Box<[KindBits]>,
    /// Quantifier execution strategy for this edge.
    pub(crate) exec: AxisExec,
    /// Ancestor tracking discipline for the sub-program.
    pub(crate) anc: AncScope,
}

/// One compact flat bytecode instruction in a compiled `VmProgram` (`<= 24` bytes).
#[derive(Clone, Debug)]
pub(crate) enum VmOp {
    /// Inline fast-path named field child traversal with at most 2 target kinds.
    FieldNode {
        /// Source register holding the parent node.
        src: u8,
        /// Destination register receiving the child node.
        dst: u8,
        /// Named AST field code to look up.
        field: FieldCode,
        /// Inline 0/1/2-kind filter.
        kinds: InlineKinds,
        /// Sub-program instruction length terminated by `VmOp::EndSub`.
        sub_len: u16,
        /// Quantifier execution strategy.
        exec: AxisExec,
        /// Ancestor tracking discipline.
        anc: AncScope,
    },
    /// Named field child traversal with a general `KindFilter`.
    FieldNodeMulti(Box<NodeAxisData>),
    /// Inline fast-path immediate parent traversal with at most 2 target kinds.
    ParentNode {
        /// Source register holding the child node.
        src: u8,
        /// Destination register receiving the parent node.
        dst: u8,
        /// Inline 0/1/2-kind filter.
        kinds: InlineKinds,
        /// Sub-program instruction length terminated by `VmOp::EndSub`.
        sub_len: u16,
        /// Quantifier execution strategy.
        exec: AxisExec,
        /// Ancestor tracking discipline.
        anc: AncScope,
    },
    /// Immediate parent traversal with a general `KindFilter`.
    ParentNodeMulti(Box<NodeAxisData>),
    /// Nearest enclosing ancestor matching `kinds` before any stop kind.
    NearestNode(Box<NodeAxisData>),
    /// All enclosing ancestors matching `kinds` before any stop kind.
    AncestorNode(Box<NodeAxisData>),
    /// Provider-backed semantic relation edge traversal.
    SemanticEdge(Box<SemanticEdgeData>),
    /// Bind the full node or token in `reg` into capture slot `slot`.
    CaptureWhole {
        /// Register holding the candidate to bind.
        reg: u8,
        /// Target capture slot ordinal.
        slot: Count,
    },
    /// Bind either the whole candidate or regex capture group spans into `slot`.
    CapturePattern {
        /// Register holding the candidate to inspect.
        reg: u8,
        /// Target capture slot ordinal (or absent for pure existence check).
        slot: SlotTarget,
        /// Whole-span vs regex capture group specification.
        pattern: Box<CapturePattern>,
    },
    /// Require the candidate's source text to start with `prefix`.
    CheckPrefix {
        /// Register holding the candidate.
        reg: u8,
        /// Required byte prefix.
        prefix: Box<[u8]>,
    },
    /// Reject candidates whose source text starts with `prefix`.
    ExcludePrefix {
        /// Register holding the candidate.
        reg: u8,
        /// Forbidden byte prefix.
        prefix: Box<[u8]>,
    },
    /// Single provider fact comparison. The constant type determines how the value is tested.
    CheckFact {
        /// Register holding the candidate.
        reg: u8,
        /// Boxed fact predicate.
        test: Box<CompiledFactTest>,
    },
    /// Disjunctive single-slot fact predicate group (`t0 || t1 || ...`).
    CheckFactOr {
        /// Register holding the candidate.
        reg: u8,
        /// Alternative fact predicates where at least one must hold.
        tests: Box<[CompiledFactTest]>,
    },
    /// Compare the candidate's zero-based positional field index.
    CheckFieldIndex {
        /// Register holding the candidate.
        reg: u8,
        /// Field-index comparison test.
        test: CompiledFieldIndexTest,
    },
    /// Require the candidate's operator tag kind to appear in `tags`.
    CheckTag {
        /// Register holding the candidate.
        reg: u8,
        /// Allowed operator tag kind codes.
        tags: Box<[KindBits]>,
    },
    /// Check allowed and excluded operator spellings on `reg`.
    CheckOp {
        /// Register holding the candidate.
        reg: u8,
        /// Boxed operator spelling allow/exclude sets.
        data: Box<OpCheckData>,
    },
    /// Check allowed and excluded exact source text sets on `reg`.
    CheckSource {
        /// Register holding the candidate.
        reg: u8,
        /// Boxed source text allow/exclude sets.
        data: Box<SourceCheckData>,
    },
    /// Check line-head alignment and/or exact 1-based line number on `reg`.
    CheckLine {
        /// Register holding the candidate.
        reg: u8,
        /// `AncScope::Track` when line-head alignment is required.
        line_head: AncScope,
        /// Exact line number requirement, if any.
        exact: LineExact,
    },
    /// Check needles, positive regexes, and negative regexes on `reg`.
    CheckRegex {
        /// Register holding the candidate.
        reg: u8,
        /// Boxed regex check payload.
        data: Box<RegexCheckData>,
    },
    /// Evaluate a pushed two-slot join predicate indexed in `VmProgram::joins`.
    CheckJoin {
        /// Register holding the current candidate (`self`).
        self_reg: u8,
        /// Zero-based index into `VmProgram::joins`.
        join_idx: u16,
    },
    /// Evaluate a pushed multi-slot tuple membership check.
    CheckTupleSet(Box<VmTupleSetCheck>),
    /// General child, field-with-wrapper, or child-token axis traversal.
    ChildAxis(Box<ChildAxisData>),
    /// Subtree descendant node or token traversal with pruning bounds.
    DescendantAxis(Box<DescAxisData>),
    /// Sibling axis traversal (`after`, `before`, `prev`, `next`, `prior`, `leading`).
    SiblingAxis(Box<SibAxisData>),
    /// Return control to the enclosing axis loop at the end of a sub-program.
    EndSub,
    /// Emit one `StructuralHit` from the current bound slots.
    Emit,
}

/// Compiled flat register bytecode program for one clause.
#[derive(Clone, Debug)]
pub(crate) struct VmProgram {
    /// Linear instruction stream executed from `pc = 0`.
    pub(crate) ops: Box<[VmOp]>,
    /// Side table of two-slot join predicates referenced by `VmOp::CheckJoin`.
    pub(crate) joins: Box<[CompiledJoinTest]>,
    /// Side table of descendant needle sets referenced by `DescAxisData::needles_idx`.
    pub(crate) needles: Box<[Box<[RequiredNeedle]>]>,
}

impl VmProgram {
    /// Create an empty bytecode program.
    pub(crate) fn empty() -> Self {
        Self {
            ops: Box::new([]),
            joins: Box::new([]),
            needles: Box::new([]),
        }
    }
}
