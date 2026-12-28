//! Register-carrying fused decision-DAG leaf payloads, direct-emit plans, and VM resume specs.

use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_ir::trie::ClauseSet;
use ryo_language::Flag;

/// Sentinel `plan_id` for the zero-indirection root-only slot-0 `DirectLeaf` fast path.
pub(crate) const DIRECT_PLAN_ROOT_SLOT0: u16 = u16::MAX;

/// Maximum number of live trail nodes carried inline in one `DagResumeHit<Node>`.
pub(crate) const MAX_DAG_RESUME_NODES: usize = 8;

/// One capture slot populated directly from the active `DagTrail` into `HitSlab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirectSlotBind {
    /// Target capture slot ordinal.
    pub(crate) slot: u16,
    /// Index inside `DagTrail` (`0` = root, `1..MAX_VM_REGS` = descended child/parent).
    pub(crate) trail_idx: u8,
}

/// Direct-emit hit specification for a 100% DAG-proven clause (zero `matcher` call).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirectPlan {
    /// Ordered `(slot, trail_idx)` bindings written into `HitSlab`.
    pub(crate) binds: Box<[DirectSlotBind]>,
    /// Raised iff at least one binding reads a non-root trail entry (`trail_idx > 0`).
    pub(crate) captures_child: Flag,
}

/// Pre-seeded VM register mapping one live register to an index in `DagResumeHit::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagRegBind {
    /// Target VM register index (`0..MAX_VM_REGS`).
    pub(crate) reg: u8,
    /// Index inside `DagResumeHit::nodes` (`0..MAX_DAG_RESUME_NODES`).
    pub(crate) node_idx: u8,
}

/// Pre-seeded capture slot mapping one slot to an index in `DagResumeHit::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagSlotBind {
    /// Target capture slot ordinal.
    pub(crate) slot: u16,
    /// Index inside `DagResumeHit::nodes` (`0..MAX_DAG_RESUME_NODES`).
    pub(crate) node_idx: u8,
}

/// Pre-seeded prefix handoff specification for resuming a clause in `matcher` at `resume_pc`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagResumeSpec {
    /// First VM instruction index after the DAG-proven prefix.
    pub(crate) resume_pc: u16,
    /// Trail indices copied into `DagResumeHit::nodes` (`1..=MAX_DAG_RESUME_NODES`).
    pub(crate) trail_indices: Box<[u8]>,
    /// VM registers pre-seeded from `DagResumeHit::nodes` before executing `resume_pc`.
    pub(crate) regs: Box<[DagRegBind]>,
    /// Capture slots pre-seeded from `DagResumeHit::nodes` before executing `resume_pc`.
    pub(crate) slots: Box<[DagSlotBind]>,
    /// Indices into `DagResumeHit::nodes` pushed onto `extra_ancestors` before executing `resume_pc`.
    pub(crate) extra_anc_nodes: Box<[u8]>,
    /// Raised iff the skipped prefix contained a non-capturing `ProbeExists` edge.
    pub(crate) probe_once: Flag,
    /// Raised iff the skipped prefix traversed at least one non-root `Field` edge.
    pub(crate) streams_child: Flag,
}

/// Compact single-clause direct-emit leaf payload (100% DAG-proven, zero `matcher` call).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectLeafData {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Admitted-mask word index (`cid >> 6`).
    pub(crate) word: u16,
    /// Admitted-mask bit (`1 << (cid & 63)`).
    pub(crate) bit: u64,
    /// Inline fast-gate pre-check.
    pub(crate) gate: ClauseFastGate,
    /// Index into `DirectProgramBody::direct_plans`, or [`DIRECT_PLAN_ROOT_SLOT0`].
    pub(crate) plan_id: u16,
}

/// Compact single-clause resume leaf payload (DAG-matched prefix handed off at `resume_pc`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResumeLeafData {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Admitted-mask word index (`cid >> 6`).
    pub(crate) word: u16,
    /// Admitted-mask bit (`1 << (cid & 63)`).
    pub(crate) bit: u64,
    /// Inline fast-gate pre-check.
    pub(crate) gate: ClauseFastGate,
    /// Index into `DirectProgramBody::resume_specs`.
    pub(crate) spec_id: u16,
}

/// Per-clause execution override attached to a multi-clause `TrieNode::Leaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafOverride {
    /// Emit directly into `HitSlab` using `DirectProgramBody::direct_plans[plan_id]`.
    Direct(u16),
    /// Resume in `matcher` using `DirectProgramBody::resume_specs[spec_id]`.
    Resume(u16),
}

/// Multi-clause leaf payload pairing the clause bitset with an index slice into `leaf_overrides`.
#[derive(Clone, Debug)]
pub(crate) struct MultiLeafData {
    /// Packed bitset of candidate clauses reaching this leaf.
    pub(crate) clauses: ClauseSet,
    /// Start index into `DirectProgramBody::leaf_overrides`.
    pub(crate) overrides_start: u32,
    /// Number of sorted `(cid, LeafOverride)` entries in `DirectProgramBody::leaf_overrides`.
    pub(crate) overrides_len: u16,
}

impl MultiLeafData {
    /// Construct a plain multi-clause leaf with zero direct/resume overrides.
    pub(crate) const fn plain(clauses: ClauseSet) -> Self {
        Self {
            clauses,
            overrides_start: 0,
            overrides_len: 0,
        }
    }

    /// Look up an optional per-clause direct/resume override via binary search on `cid`.
    #[inline]
    pub(crate) fn lookup_override(
        &self,
        table: &[(u16, LeafOverride)],
        cid: u16,
    ) -> LeafOverrideLookup {
        if self.overrides_len == 0 {
            return LeafOverrideLookup::Matcher;
        }
        let Ok(lo) = usize::try_from(self.overrides_start) else {
            return LeafOverrideLookup::Matcher;
        };
        let Some(hi) = lo.checked_add(usize::from(self.overrides_len)) else {
            return LeafOverrideLookup::Matcher;
        };
        let Some(slice) = table.get(lo..hi) else {
            return LeafOverrideLookup::Matcher;
        };
        match slice.binary_search_by_key(&cid, |&(id, _)| id) {
            Ok(idx) => match slice.get(idx) {
                Some(&(_, LeafOverride::Direct(plan_id))) => LeafOverrideLookup::Direct(plan_id),
                Some(&(_, LeafOverride::Resume(spec_id))) => LeafOverrideLookup::Resume(spec_id),
                None => LeafOverrideLookup::Matcher,
            },
            Err(_) => LeafOverrideLookup::Matcher,
        }
    }
}

/// Result of looking up a clause's execution mode inside a multi-clause `TrieNode::Leaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafOverrideLookup {
    /// Run standard `matcher::match_root` from `pc = 0`.
    Matcher,
    /// Emit directly into `HitSlab` using `plan_id`.
    Direct(u16),
    /// Resume in `matcher` using `spec_id`.
    Resume(u16),
}
