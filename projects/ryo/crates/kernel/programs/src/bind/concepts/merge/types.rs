//! Merge slots, step-phase classification tags, and merged preparation results.

use crate::load::types::RuleRefusal;
use ryo_operators::{OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, StepNodes};
use ryo_table::Count;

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

/// Output captured from `Lower::logical` + `Prepare::prepare` over surviving bindings.
pub(crate) struct MergedBuild {
    /// Result of preparing the merged logical graph.
    pub prepared: Result<PreparedProgram, OperatorFault>,
    /// Mapping from `(BindingNumber, StepNumber)` to merged `PlanNodeId`.
    pub nodes: StepNodes,
}
