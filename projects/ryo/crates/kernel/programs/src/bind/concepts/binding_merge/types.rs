//! Merge slots, step-phase classification tags, and merged preparation results.

use crate::load::types::{LoadedRuleBinding, RuleRefusal, SharedLoadedPlan};
use ryo_operators::{OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::lower::types::{BindingNumber, StepNodes, WorkerRule};
use ryo_table::table::types::Count;
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a catalog relation is supplied directly by the filesystem engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineSupply {
    /// Supplied directly by the filesystem engine regardless of language claim.
    Filesystem,
    /// Supplied according to language declarations and catalog rules.
    LanguageOrCatalog,
}

/// Which execution phase a step belongs to under the active cut and slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepPhase {
    /// Runs in the per-file worker phase.
    File,
    /// Runs in the closed cross-file phase.
    Closed,
}

/// Outcome slot in original binding call order prior to merged preparation.
pub(crate) enum BindingSlot {
    /// Binding refused before merging; retains its exact load or classification refusal.
    Refused {
        /// Original load ordinal.
        rule: RuleOrdinal,
        /// Actual binding number.
        binding: BindingNumber,
        /// Retained refusal.
        refusal: RuleRefusal,
    },
    /// Binding entered the merged logical call at dense ordinal `dense`.
    Attempted {
        /// Dense position in the merged preparation call.
        dense: Count,
        /// Original load ordinal.
        rule: RuleOrdinal,
        /// Actual binding number.
        binding: BindingNumber,
    },
}

/// Output captured from `Lower::logical` + `Prepare::prepare` or shared-plan reuse over surviving bindings.
pub(crate) struct MergedBuild {
    /// Result of preparing (or reusing) the merged logical graph.
    pub prepared: Result<Arc<PreparedProgram>, OperatorFault>,
    /// Mapping from `(BindingNumber, StepNumber)` to merged `PlanNodeId`.
    pub nodes: StepNodes,
    /// Optional load-time dense rule ordinals when reusing a shared prepared graph.
    pub dense_ordinals: Option<Vec<RuleOrdinal>>,
    /// Optional strong handle retaining a load-wide `FileSlice` [`SharedLoadedPlan`] while `BoundPrograms` lives.
    pub slice_plan: Option<Arc<SharedLoadedPlan>>,
}

/// Deterministic 128-bit content hasher (two independent 64-bit mixing lanes) avoiding pointer
/// identity when keying shared `FileSlice` prepared graphs.
pub(crate) struct FingerprintHasher(pub [u64; 2]);

/// Whether a worker dictionary preserves the load-time seed prefix.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedMatch {
    /// All load-time seed words match in place.
    Matches,
    /// The worker dictionary diverges from the load-time seed.
    Differs,
}

/// Whether a worker binding's `given` aliases override any base relation read by the rule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GivenOverlap {
    /// None of the binding's `given` relations appear as a base step of the rule.
    Disjoint,
    /// At least one `given` relation overrides a base step, or the rule metadata is missing.
    Overlaps,
}

/// Whether a set of bindings is eligible to reuse a load-wide `FileSlice` [`SharedLoadedPlan`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlicePlanEligibility {
    /// Every binding is distinct, slice-compatible, present in `shared`, and free of live `given` overrides.
    Eligible,
    /// Fallback per-group lowering is required.
    Ineligible,
}

/// Canonical worker rules and rule-binding map for building a load-wide `FileSlice` plan.
pub(crate) struct SliceWorkers {
    /// Worker rules covering every load-admitted rule with `FileSlice` where sliceable.
    pub workers: Vec<WorkerRule>,
    /// Mapping from original rule ordinal to its canonical slice binding and dense ordinal.
    pub rule_bindings: HashMap<RuleOrdinal, LoadedRuleBinding>,
}

/// Result of querying `BindService::slice_cache`.
pub(crate) enum SliceCacheHit {
    /// Active shared load-wide `FileSlice` plan.
    Shared(Arc<SharedLoadedPlan>),
    /// Previously observed ineligible/failing canonical slice build.
    Failed,
    /// No active cache entry for this fingerprint.
    Miss,
}

use crate::bind::types::{BindEntry, FilledRead, TreeNeed};
/// Owned gate-vs-tail split emitted only when a binding actually defers tail reads.
#[derive(Debug)]
pub(crate) struct PublishedTailSplit {
    /// Filled catalog relations on gate-required paths.
    pub gate_filled: Box<[FilledRead]>,
    /// Filled catalog relations read only on deferred tail paths.
    pub tail_filled: Box<[FilledRead]>,
    /// Tree needs on gate-required paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// One published binding entry paired with its optional sparse gate-vs-tail split.
#[derive(Debug)]
pub(crate) struct PublishedEntry {
    /// Public bind entry (accepted `BoundRule` or retained refusal).
    pub entry: BindEntry,
    /// Present only when this binding has at least one deferred tail-only filled relation or tree need.
    pub tail_split: Option<PublishedTailSplit>,
}
