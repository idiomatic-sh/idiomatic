//! Intermediate assembly payload handed to [`crate::load::types::Programs`].

use crate::load::errors::RuleRefusal;
use crate::load::types::AdmittedRecord;
use crate::load::types::CompactCatalog;
use crate::load::types::RefusedRule;
use crate::load::types::RuleCoverage;
use crate::load::types::SharedLoadedPlan;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::types::StepNodes;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
use std::sync::Arc;

/// Output of preparing the shared logical graph for all valid rules inside `Lower::logical`.
pub(crate) struct SharedPlanBuild {
    /// Result of preparing the shared logical graph.
    pub prepared: Result<Arc<PreparedProgram>, OperatorFault>,
    /// Step-to-node mapping for every candidate rule's binding.
    pub nodes: StepNodes,
}

/// Admitted rule record, coverages, and remapped emit descriptor produced by shared assembly.
pub(crate) struct PreparedRuleAdmission {
    /// Admitted rule payload sharing the load's prepared graph.
    pub record: AdmittedRecord,
    /// Reachability for the original rule.
    pub ordinary: RuleCoverage,
    /// Additional coverage when a file slice is proved safe.
    pub sliced: Option<RuleCoverage>,
    /// New shared graph address for the existing emit descriptor.
    pub emit_step: StepNumber,
}

/// Outcome of one rule in original request order produced by `AssemblyService::assemble_load`.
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
