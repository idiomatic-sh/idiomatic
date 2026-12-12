//! Intermediate assembly payload handed to [`crate::load::service::programs`].

use crate::load::types::{
    AdmittedRecord, CompactCatalog, RefusedRule, RuleCoverage, RuleRefusal, SharedLoadedPlan,
};
use ryo_operators::{OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingSlice, PlanEmit, StepNodes, WorkerRule};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::sync::Arc;

/// Output of preparing the shared logical graph for all valid rules inside `Lower::logical`.
pub(crate) struct SharedPlanBuild {
    /// Result of preparing the shared logical graph.
    pub prepared: Result<Arc<PreparedProgram>, OperatorFault>,
    /// Step-to-node mapping for every candidate rule's binding.
    pub nodes: StepNodes,
}

/// Pre-preparation classification for one non-observed rule in original request order.
pub(crate) enum CandidateSlot {
    /// Already refused before shared preparation (parse, module, unplanned, or missing emit).
    Refused {
        /// Original request ordinal.
        rule: RuleOrdinal,
        /// Reason the rule was refused.
        refusal: RuleRefusal,
    },
    /// Planned rule with a written emit included in the shared preparation batch.
    Ready {
        /// Original request ordinal.
        rule: RuleOrdinal,
        /// Index into `Plan::rules`.
        plan_pos: Count,
        /// Dense worker ordinal and binding index within the shared batch.
        dense: Count,
    },
}

/// Partitioned request-order candidate slots paired with the dense workers to prepare together.
pub(crate) struct ClassifiedCandidates {
    /// Pre-preparation slots in original request order.
    pub slots: Vec<CandidateSlot>,
    /// Worker descriptors passed to a single shared `Lower::logical` + `Prepare::prepare` call.
    pub workers: Vec<WorkerRule>,
}

/// Coverage record paired with the binding slice it describes.
pub(crate) struct SliceRuleCoverage {
    /// Binding slice covered by `coverage`.
    pub slice: BindingSlice,
    /// Reachability and negative dependency coverage for `slice`.
    pub coverage: RuleCoverage,
}

/// Admitted rule record, coverages, and remapped emit descriptor produced by shared assembly.
pub(crate) struct PreparedRuleAdmission {
    /// Admitted rule payload sharing the load's prepared graph.
    pub record: AdmittedRecord,
    /// Coverage for the ordinary cut and each eligible file slice.
    pub coverage: Vec<SliceRuleCoverage>,
    /// Emit descriptor with `step` remapped to the shared prepared graph's node address.
    pub emit: PlanEmit,
}

/// Outcome of one rule in original request order produced by `LoadService::assemble_load`.
pub(crate) struct AssembledEntry {
    /// Original request ordinal used by all rule reads.
    pub rule: RuleOrdinal,
    /// Shared-plan admission or the reason the rule cannot run.
    pub result: Result<PreparedRuleAdmission, RuleRefusal>,
}

/// Assembled outputs ready to construct [`crate::load::types::Programs`].
pub(crate) struct AssembledLoad {
    /// Frozen load dictionary retaining the seed and shared-plan words.
    pub symbols: FrozenDictionary,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
    /// Compacted catalog plans with deduplicated operator call pools.
    pub catalogs: Vec<CompactCatalog>,
    /// Ordered load entries for reported rules.
    pub entries: Vec<AssembledEntry>,
    /// Ordered refusals for reported rules.
    pub refused: Vec<RefusedRule>,
    /// Shared load-time prepared graph retained for zero-copy reuse in `BindService::bind`.
    pub shared_build: Option<SharedLoadedPlan>,
}
