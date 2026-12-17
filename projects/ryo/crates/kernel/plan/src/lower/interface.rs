//! Use-case contract for lowering, logical merging, and judging RyoQL queries.

use crate::lower::errors::PlanError;
use crate::lower::types::JudgedQuery;
use crate::lower::types::LogicalInputs;
use crate::lower::types::LowerRequest;
use crate::lower::types::Plan;
use crate::lower::types::PreparedLogical;
use crate::lower::types::WorkerRule;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::CheckedQuery;

/// The one plan interface: lower a load's packs, merge a worker's rule plans, judge one query.
pub trait LowerServicePort: Send + Sync {
    /// Lowers each compatible catalog group of a load into one plan per rule.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;

    /// Merges the selected bindings' rule plans into one logical program.
    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p>;
    /// Borrow the prepared graph and its input slices for operator preparation.
    fn program<'a>(
        &self,
        prepared: &'a PreparedLogical<'_>,
        inputs: &'a LogicalInputs<'a>,
    ) -> LogicalProgram<'a>;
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

/// Additional policies chosen alongside the caller's primary planner components.
#[derive(Debug)]
pub struct LowerStages<F, H, J, A, L> {
    /// File-local filter pushdown.
    pub cut_filters: F,
    /// Reachability and disconnected step removal.
    pub reachability: H,
    /// Standalone query pack assembly.
    pub query_packs: J,
    /// Pack-wide relation interning and refusal handling.
    pub interner: A,
    /// Borrowed operator graph construction.
    pub programs: L,
}
