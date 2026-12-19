//! Bound steps of the clauses pass.

use crate::screen::concepts::clauses::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseAnswer, ClauseTable,
};
use crate::screen::types::ParseRecovery;
use crate::screen::types::{Screens, Verdict};
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
/// Bound steps of the clauses pass.
pub(crate) trait ClauseEvaluationServicePort {
    /// Project present fields.
    fn project_present_fields(&mut self);
    /// Clause needs field load.
    fn clause_needs_field_load(&mut self, clause: &BoundShapeClause) -> Presence;
    /// Eval shape clause loaded.
    fn eval_shape_clause_loaded(&mut self, clause: &BoundShapeClause) -> ClauseAnswer;
    /// Word clause missing.
    fn word_clause_missing(&mut self, clause: &BoundWordClause) -> ClauseAnswer;
    /// Reset contents scratch.
    fn reset_contents_scratch(&mut self, clause_table: &ClauseTable);
    /// Record binding verdict.
    fn record_binding_verdict(
        &mut self,
        binding: BindingNumber,
        plan: &BindingClausePlan,
        excluded: Presence,
        parse: ParseRecovery,
        partials: &[Relation],
        verdict: &mut Verdict,
    ) -> Presence;
    /// Shape clause missing.
    fn shape_clause_missing(&mut self, clause: &BoundShapeClause) -> ClauseAnswer;
    /// Run contents pass.
    fn run_contents_pass(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count;
}
