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
    /// Build a borrowed program with the graph attached to its input lists.
    /// The binding map remains available while the program is live.
    ///
    /// ```
    /// use ryo_plan::lower::interface::LowerServicePort;
    /// use ryo_plan::lower::types::{LogicalInputs, PreparedLogical, StepNodes};
    /// fn prepare(service: &impl LowerServicePort, graph: &PreparedLogical<'_>) {
    ///     let inputs = LogicalInputs::from(graph);
    ///     let program = service.program(&inputs);
    ///     let bindings: &StepNodes = graph.as_ref();
    ///     let pair = (&program, bindings);
    /// }
    /// ```
    ///
    /// Input lists cannot be applied to another graph.
    ///
    /// ```compile_fail,E0061
    /// use ryo_plan::lower::interface::LowerServicePort;
    /// use ryo_plan::lower::types::{LogicalInputs, PreparedLogical};
    /// fn mix(service: &impl LowerServicePort, a: &PreparedLogical<'_>, b: &PreparedLogical<'_>) {
    ///     let inputs = LogicalInputs::from(a);
    ///     let program = service.program(b, &inputs);
    /// }
    /// ```
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a>;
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
