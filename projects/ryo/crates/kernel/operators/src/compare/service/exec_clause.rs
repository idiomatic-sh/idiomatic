//! Single-clause Stage-2 execution coordinator: upfront index preparation, joins, and hit emission.

use super::super::errors::CompareExecError;
use super::super::schema::{CompareHit, CompareRow, CompiledCompareClause, CycleId, SubqueryId};
use super::eval::BoundRow;
use super::exec_index::{
    BuiltSubquery, ClauseIndexes, ExecCtx, JoinBudget, all_preds_hold, build_subquery, eval_cycle,
    eval_local_filters, probe_subquery,
};
use super::exec_join::execute_join_step;
use super::exec_pred::project_hit;
use rustc_hash::FxHashSet;
use ryo_language::Flag;

/// Co-mutated program execution state shared across clauses in one `execute_program` call.
pub(super) struct ProgramExecState<'a> {
    /// Validated relation tables and upfront SCC index cache.
    pub(super) ctx: ExecCtx<'a>,
    /// Accumulated emitted hits across all clauses.
    pub(super) hits: Vec<CompareHit>,
    /// Total upfront hoisted subquery index builds across all clauses.
    pub(super) subquery_builds: usize,
    /// Total O(1) key-only probes recorded across all clauses.
    #[cfg(test)]
    pub(super) key_probes: usize,
    /// Total multi-row bucket candidate probes recorded across all clauses.
    #[cfg(test)]
    pub(super) bucket_probes: usize,
}

impl ProgramExecState<'_> {
    /// Record clause probe counters into `self` when running tests.
    #[cfg(test)]
    fn record_budget(&mut self, budget: &JoinBudget) {
        self.key_probes = self.key_probes.saturating_add(budget.key_probes());
        self.bucket_probes = self.bucket_probes.saturating_add(budget.bucket_probes());
    }
}

/// Tail predicate checker probing top-level hoisted subqueries and cycles for one surviving tuple.
struct TailChecker<'a, 'b> {
    /// Immutable view over prebuilt clause indexes.
    indexes: &'b ClauseIndexes<'a, 'b>,
    /// Clause-wide probe budget.
    budget: &'b mut JoinBudget,
}

impl TailChecker<'_, '_> {
    /// Probe all top-level hoisted subqueries for `tuple`, short-circuiting on the first failure.
    fn all_top_subqueries_hold(
        &mut self,
        top_subqueries: &[SubqueryId],
        tuple: &[BoundRow<'_>],
    ) -> Result<Flag, CompareExecError> {
        for &sub_id in top_subqueries {
            if probe_subquery(sub_id, tuple, self.indexes, self.budget)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Probe all top-level hoisted cycle checks for `tuple`, short-circuiting on the first failure.
    fn all_top_cycles_hold(
        &self,
        top_cycles: &[CycleId],
        tuple: &[BoundRow<'_>],
    ) -> Result<Flag, CompareExecError> {
        for &cyc_id in top_cycles {
            if eval_cycle(cyc_id, tuple, self.indexes)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }
}

/// Execute one compiled Stage-2 clause, building ALL SCC and subquery indexes ONCE upfront.
pub(super) fn execute_clause(
    clause: &CompiledCompareClause,
    state: &mut ProgramExecState<'_>,
) -> Result<(), CompareExecError> {
    // 1. Exhaustive SCC preparation across ALL hoisted cycle specs in the clause (top-level & nested).
    for cycle in &clause.cycles {
        state.ctx.ensure_scc(
            cycle.edge_relation,
            usize::from(cycle.src_column),
            usize::from(cycle.dst_column),
        )?;
    }

    let mut budget = JoinBudget::default_budget();

    // 2. Build EVERY hoisted subquery index ONCE upfront in topological post-order.
    let mut built_subqueries: Vec<BuiltSubquery<'_>> = Vec::with_capacity(clause.subqueries.len());
    for spec in &clause.subqueries {
        let built = build_subquery(
            spec,
            &state.ctx,
            &clause.subqueries,
            &built_subqueries,
            &clause.cycles,
            &mut budget,
        )?;
        state.subquery_builds = state.subquery_builds.saturating_add(1_usize);
        built_subqueries.push(built);
    }

    let indexes = ClauseIndexes {
        ctx: &state.ctx,
        subquery_specs: &clause.subqueries,
        subqueries: &built_subqueries,
        cycles: &clause.cycles,
    };

    // 3. Scan seed binding with local filters and deduplicate identical seed rows before joins.
    let binding_count = usize::from(clause.binding_count);
    let seed_idx = usize::from(clause.seed_binding);
    let seed_table = indexes.ctx.table(clause.seed_relation)?;
    let mut seen_seeds: FxHashSet<&CompareRow> = FxHashSet::default();
    let mut surviving: Vec<Vec<BoundRow<'_>>> = Vec::with_capacity(seed_table.rows.len());
    for row in &seed_table.rows {
        if !seen_seeds.insert(row) {
            continue;
        }
        if eval_local_filters(
            &clause.seed_local_filters,
            seed_idx,
            row,
            &indexes,
            &mut budget,
        )? == Flag::Lowered
        {
            continue;
        }
        let mut tuple = vec![BoundRow::Empty; binding_count];
        if let Some(slot) = tuple.get_mut(seed_idx) {
            *slot = BoundRow::Row(row);
        }
        surviving.push(tuple);
    }

    // 4. Execute connected equi-join / deduplicated semi-join steps.
    for step in &clause.join_steps {
        surviving = execute_join_step(step, surviving, &indexes, &mut budget)?;
        if surviving.is_empty() {
            #[cfg(test)]
            state.record_budget(&budget);
            return Ok(());
        }
    }

    // 5. Evaluate remaining residuals, top-level hoisted subqueries, and cycles; emit hits.
    {
        let mut checker = TailChecker {
            indexes: &indexes,
            budget: &mut budget,
        };
        for tuple in &surviving {
            if all_preds_hold(
                &clause.residual_predicates,
                tuple,
                checker.indexes,
                checker.budget,
            )? == Flag::Lowered
            {
                continue;
            }
            if checker.all_top_subqueries_hold(&clause.top_subqueries, tuple)? == Flag::Lowered {
                continue;
            }
            if checker.all_top_cycles_hold(&clause.top_cycles, tuple)? == Flag::Raised {
                state.hits.push(project_hit(clause, tuple)?);
            }
        }
    }
    #[cfg(test)]
    state.record_budget(&budget);
    Ok(())
}
