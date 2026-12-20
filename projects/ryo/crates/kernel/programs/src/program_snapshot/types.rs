//! Plain-data snapshot types mirroring [`crate::load::types::Programs`] without serialization deps.

use crate::load::types::{Admission, ProgramBase, RuleCoverage};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::snapshot::types::PreparedRestoreFault;
use ryo_operators::snapshot::types::PreparedSnapshot;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::PlanRelation;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_symbols::intern::types::DictionaryRestoreFault;
use ryo_symbols::intern::types::DictionarySnapshot;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;

/// Dense index into [`ProgramsSnapshot::plans`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlanPoolId(pub u32);

/// Dense index into `CompactCatalogSnapshot::step_pool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SnapshotStepIndex(pub u32);

/// One `(rule, index)` mapping entry in a sorted rule-index table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleIndexEntry {
    /// Original load rule ordinal.
    pub rule: RuleOrdinal,
    /// Dense position in the target table.
    pub index: Count,
}

/// One `(binding, node_ids)` mapping entry in [`SharedLoadedPlanSnapshot::binding_nodes`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingNodesEntry {
    /// Dense load-time binding number.
    pub binding: BindingNumber,
    /// Plan node IDs corresponding to each local step of `binding`.
    pub node_ids: Vec<PlanNodeId>,
}

/// Optional remapped cut on an [`AdmittedRecordSnapshot`].
#[derive(Clone, Debug)]
pub enum OptionalRuleCut {
    /// No remapped cut.
    Absent,
    /// Remapped cut for a shared prepared graph.
    Cut(RuleCut),
}

/// Optional reusable load-time merged prepared graph on [`ProgramsSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionalSharedPlan {
    /// No merged shared build.
    Absent,
    /// Reusable shared prepared graph.
    Shared(SharedLoadedPlanSnapshot),
}

/// Plain-data snapshot of one compacted planned rule inside [`CompactCatalogSnapshot`].
#[derive(Clone, Debug)]
pub struct CompactPlannedRuleSnapshot {
    /// Original load rule ordinal.
    pub rule_ordinal: RuleOrdinal,
    /// Indices into `CompactCatalogSnapshot::step_pool` in local step order.
    pub pool_steps: Vec<SnapshotStepIndex>,
    /// Rule emit descriptor.
    pub rule_emit: RuleEmit,
    /// Rule cut descriptor.
    pub rule_cut: RuleCut,
    /// Optional per-file slice descriptor.
    pub rule_slice: RuleSlice,
    /// Ordinary per-step execution scopes.
    pub step_scopes: Vec<StepScope>,
}

/// Plain-data snapshot of one deduplicated lowered catalog plan.
#[derive(Clone, Debug)]
pub struct CompactCatalogSnapshot {
    /// Relation declarations indexed by `RelationInput`.
    pub catalog_relations: Vec<PlanRelation>,
    /// Deduplicated operator call pool shared across all rules in this catalog.
    pub call_pool: Vec<OperatorCall>,
    /// Compact planned rules indexing into `call_pool`.
    pub planned_rules: Vec<CompactPlannedRuleSnapshot>,
}

/// Plain-data snapshot of one admitted rule sharing a prepared plan from [`ProgramsSnapshot::plans`].
#[derive(Clone, Debug)]
pub struct AdmittedRecordSnapshot {
    /// Index into `ProgramsSnapshot::plans`.
    pub plan_id: PlanPoolId,
    /// Base occurrences keeping their prepared-plan node addresses.
    pub rule_bases: Vec<ProgramBase>,
    /// Referenced host declaration indices.
    pub rule_hosted: Vec<HostedNumber>,
    /// Admission flags governing closed vs per-file execution.
    pub rule_admission: Admission,
    /// Optional remapped cut when loaded via a shared graph.
    pub remapped_cut: OptionalRuleCut,
}

/// Plain-data snapshot of one load-time rule-to-binding entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedRuleBindingSnapshot {
    /// Original load rule ordinal.
    pub rule_ordinal: RuleOrdinal,
    /// Load-time dense binding number in `SharedLoadedPlanSnapshot::binding_nodes`.
    pub binding_number: BindingNumber,
    /// Load-time dense rule ordinal in the shared prepared graph.
    pub dense_ordinal: RuleOrdinal,
}

/// Plain-data snapshot of `crate::load::types::SharedLoadedPlan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedLoadedPlanSnapshot {
    /// Index into `ProgramsSnapshot::plans` (re-shared with every matching admitted rule).
    pub shared_plan_id: PlanPoolId,
    /// Ordered step-to-node entries sorted by `BindingNumber`.
    pub binding_nodes: Vec<BindingNodesEntry>,
    /// Ordered rule-to-binding entries sorted by original `RuleOrdinal`.
    pub loaded_bindings: Vec<LoadedRuleBindingSnapshot>,
}

/// Plain-data snapshot of a planned rule's catalog and rule indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanLocationSnapshot {
    /// Original load rule ordinal.
    pub rule_ordinal: RuleOrdinal,
    /// Index into `ProgramsSnapshot::catalogs`.
    pub catalog_index: Count,
    /// Index into `catalog.planned_rules`.
    pub planned_index: Count,
}

/// Complete plain-data snapshot of an accepted (refusal-free) [`crate::load::types::Programs`].
#[derive(Clone, Debug)]
pub struct ProgramsSnapshot {
    /// Frozen load dictionary snapshot.
    pub symbols: DictionarySnapshot,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
    /// Deduplicated prepared programs (typically 1 shared `Arc<PreparedProgram>`).
    pub plans: Vec<PreparedSnapshot>,
    /// Owned compacted catalog plans.
    pub catalogs: Vec<CompactCatalogSnapshot>,
    /// Original load ordinal to index in `admitted`, sorted by `RuleOrdinal`.
    pub admitted_index: Vec<RuleIndexEntry>,
    /// Owned admitted rule payloads.
    pub admitted: Vec<AdmittedRecordSnapshot>,
    /// Original load ordinal to index in `emits`, sorted by `RuleOrdinal`.
    pub emit_index: Vec<RuleIndexEntry>,
    /// Written emit descriptors.
    pub emits: Vec<PlanEmit>,
    /// Original load ordinal to ordinary coverage index in `coverages`, sorted by `RuleOrdinal`.
    pub ordinary_coverage: Vec<RuleIndexEntry>,
    /// Original load ordinal to file-slice coverage index in `coverages`, sorted by `RuleOrdinal`.
    pub slice_coverage: Vec<RuleIndexEntry>,
    /// Coverage descriptors.
    pub coverages: Vec<RuleCoverage>,
    /// Original load ordinal to catalog and rule indices, sorted by `RuleOrdinal`.
    pub plan_index: Vec<PlanLocationSnapshot>,
    /// Reusable load-time merged prepared graph for zero-copy `Bind::bind` reuse.
    pub shared_build: OptionalSharedPlan,
}

/// Why [`crate::program_snapshot::interface::ProgramSnapshotServicePort::snapshot_programs`] refused to snapshot a [`crate::load::types::Programs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramsSnapshotFault {
    /// Only refusal-free loads may be snapshotted and cached.
    HasRefusals,
    /// A plan number or dictionary offset cannot be encoded in the snapshot.
    CapacityExceeded,
}

/// Why a [`ProgramsSnapshot`] could not be restored into a [`crate::load::types::Programs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramsRestoreFault {
    /// Dictionary snapshot failed validation.
    InvalidSymbols(DictionaryRestoreFault),
    /// Reserved `absent` `TextId` fell outside the restored dictionary.
    InvalidAbsentWord,
    /// One prepared program snapshot failed validation.
    InvalidPrepared(PreparedRestoreFault),
    /// A `PlanPoolId` referenced an entry outside `plans`.
    InvalidPlanIndex,
    /// A `PlanNodeId` referenced a node outside its target `PreparedProgram`.
    InvalidNodeIndex,
    /// A `SnapshotStepIndex` referenced an entry outside `catalog.call_pool`, or rule scopes/emit mismatched.
    InvalidCatalogStep,
    /// An index table (`admitted_index`, `emit_index`, coverage, `plan_index`, or `loaded_bindings`) was out of bounds or duplicated.
    InvalidIndexTable,
}
