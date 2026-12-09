//! Intermediate assembly payload handed to [`crate::load::service::programs`].

use crate::load::types::{LoadEntry, RefusedRule};
use ryo_operators::{OperatorFault, PreparedProgram};
use ryo_plan::{Plan, StepNodes};
use ryo_symbols::{FrozenDictionary, TextId};

/// Output of preparing a single rule's own plan inside `Lower::logical`.
pub(crate) struct OwnPlanBuild {
    /// Result of preparing the rule's logical graph.
    pub prepared: Result<PreparedProgram, OperatorFault>,
    /// Step-to-node mapping for the own-plan binding.
    pub nodes: StepNodes,
}

/// Assembled outputs ready to hand to [`crate::load::service::programs`].
pub(crate) struct AssembledLoad {
    /// Frozen load dictionary retaining the seed and single-rule words.
    pub symbols: FrozenDictionary,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
    /// Lowered catalog plans.
    pub catalogs: Vec<Plan>,
    /// Ordered load entries for reported rules.
    pub entries: Vec<LoadEntry>,
    /// Ordered refusals for reported rules.
    pub refused: Vec<RefusedRule>,
}
