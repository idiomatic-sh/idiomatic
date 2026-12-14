//! Use-case contract for lowering, logical merging, and judging RyoQL queries.

use crate::lower::errors::PlanError;
use crate::lower::types::{JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule};
use ryo_operators::LogicalProgram;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// The one plan interface: lower a load's packs, merge a worker's rule plans, judge one query.
pub trait Lower: Send + Sync {
    /// Lowers each compatible catalog group of a load into one plan per rule.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;

    /// Merges the selected bindings' rule plans into one logical program.
    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T;

    /// Lowers one checked query with placeholder parameters, runs full typed checks, and checks kinds.
    ///
    /// # Errors
    ///
    /// Returns [`PlanError`] when typed checks, lowering, admission, emit presence, or kind checks fail.
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError>;
}

pub use crate::lower::concepts::canonical::interface::{
    CanonicalServicePort, MergeKeyServicePort, ProjectionColumnsServicePort,
    ScanConditionServicePort, SelectNormalizationServicePort,
};
pub use crate::lower::concepts::merge::interface::MergeServicePort;
