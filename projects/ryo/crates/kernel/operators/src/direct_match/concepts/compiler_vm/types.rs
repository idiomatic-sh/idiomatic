//! Scalar indices and execution-mode enums for flat VM bytecode emission.

use crate::direct_match::concepts::vm_trie::schema::LeafOverride;
use ryo_language::Count;

/// Virtual machine register index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmReg(
    /// Register slot number.
    pub(crate) u8,
);

/// Priority rank ordering fact tests during VM emission.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FactRank(
    /// Lower values execute earlier.
    pub(crate) u8,
);

/// Compact 16-bit capture slot ordinal stored in `DirectPlan` / `DagResumeSpec` handoffs.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CaptureSlotU16(
    /// Underlying 16-bit capture slot index.
    pub(crate) u16,
);

/// Dense local node ordinal (`0..MAX_DAG_RESUME_NODES`) inside one `DagResumeSpec`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DenseNodeIdx(
    /// Underlying 8-bit dense node ordinal.
    pub(crate) u8,
);

/// Compact 16-bit table index into `direct_plans` or `resume_specs`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlanTableId(
    /// Underlying 16-bit interned table index.
    pub(crate) u16,
);

/// 32-bit bitmask of VM registers (`0..MAX_VM_REGS`) read before being written.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LiveRegMask(
    /// Raw 32-bit live-in register mask.
    pub(crate) u32,
);

/// Instruction offset inside `VmBuilder::ops`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct VmOpIdx(
    /// Underlying instruction index.
    pub(crate) usize,
);

/// 32-bit cardinality bound for `ProbeCount` / `CollectCount` / `MoreThan` VM axes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AxisBoundU32(
    /// Underlying 32-bit cardinality threshold.
    pub(crate) u32,
);

/// Node index inside the flattened `CacheGraph` arena.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GraphNodeIdx(
    /// Underlying arena node index.
    pub(crate) usize,
);

/// Edge index inside the flattened `CacheGraph` arena.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GraphEdgeIdx(
    /// Underlying arena edge index.
    pub(crate) usize,
);

/// Upward or downward step count tracked by `DescAncScanner`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AncStepCount(
    /// Raw 16-bit step count.
    pub(crate) u16,
);

/// Conservatively estimated peak simultaneous VM register count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PeakRegCount(
    /// Estimated register count.
    pub(crate) usize,
);

/// Distinguishes root-level VM emission from nested edge target emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VmRootStep {
    /// Emitting instructions for the clause root shape.
    Root,
    /// Emitting instructions for a nested edge target shape.
    Nested,
}

/// Token filtering granularity required by a token-axis VM step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenScopeNeed {
    /// Only tokens matching a specific kind filter.
    Filtered,
    /// Only non-trivia significant tokens.
    SignificantOnly,
    /// All tokens including trivia.
    All,
}

/// Outcome of interning a `DirectPlan` or `DagResumeSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InternedId {
    /// Table capacity exhausted.
    Full,
    /// Assigned 16-bit table index (or `DIRECT_PLAN_ROOT_SLOT0`).
    Id(PlanTableId),
}

/// Outcome of attempting to build a per-leaf override for one clause entry.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryOverride {
    /// Entry remains on the standard `VmTail` matcher path.
    None,
    /// Entry upgraded to a `DirectLeaf` or `ResumeLeaf` override.
    Override(LeafOverride),
}

/// Provenance of a clause executing on the standard `VmTail` path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClauseOrigin {
    /// AST node-only clause counted in `DagCoverageSummary::matcher_leaf_entries`.
    NodeOnly,
    /// Passthrough clause (token, file, line, mixed-element, or binding-root).
    Passthrough,
}

/// Whether a dynamic text needle scan item sits on the target root or a nested descendant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NeedleOrigin {
    /// Directly on the target root shape itself.
    Root,
    /// Inside a strict descendant of the target root.
    Nested,
}

/// Optional capture slot ordinal bound directly on a shape node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotLookup {
    /// Node binds no capture slot.
    Absent,
    /// Node binds the enclosed capture slot ordinal.
    Found(Count),
}

/// Walk sub-phase owning a clause's root visits for chunk-local streaming deduplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClauseStreamPhase {
    /// Clause cannot guarantee chunk-local deduplication across chunk boundaries.
    NonStreamable,
    /// Preorder AST node-root visit (flushed only between distinct AST nodes).
    AstNode,
    /// Binding-root indexed visit (flushed only between distinct binding nodes).
    BindingRoot,
    /// AST-owned token-root visit (flushed only between distinct owner AST nodes).
    AstToken,
    /// Flat token-root visit (flushed only between distinct token spans).
    FlatToken,
    /// Current-line `line_dispatch` visit (flushed only between distinct lines).
    LineDirect,
}

/// Per-rule accumulated streaming phase classification across emit clauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuleStreamState {
    /// No emit clauses observed yet for this rule.
    Empty,
    /// All emit clauses seen so far share this single streamable phase.
    Phase(ClauseStreamPhase),
    /// At least one clause disqualifies chunk streaming or spans multiple phases.
    Disqualified,
}
