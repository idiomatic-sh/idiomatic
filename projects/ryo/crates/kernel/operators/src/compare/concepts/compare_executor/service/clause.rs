//! Single-clause Stage-2 execution coordinator.

use super::super::super::super::errors::ExecError;
use super::super::super::super::schema::EvalRow;
use super::super::super::ir::schema::{
    BindingIndex, ColumnIndex, CompiledCompareClause, CompiledCycleSpec, ProbeCount,
};
use super::super::types::{
    BoundRow, BuiltSubquery, ClauseIndexes, JoinBudget, ProgramExecState, SccCacheKey,
};
use super::{ctx, cycle, join, pred, subquery, tail};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;

impl JoinBudget {
    /// Scan `clause.seed_relation` with row deduplication and local filters to produce initial tuples.
    fn scan_seed_rows<'a, 'p>(
        &mut self,
        clause: &'p CompiledCompareClause,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<Vec<Vec<BoundRow<'a>>>, ExecError> {
        let binding_count = usize::from(clause.binding_count);
        let seed_idx = BindingIndex(usize::from(clause.seed_binding));
        let seed_table = ctx::lookup_table(indexes.ctx, clause.seed_relation)?;
        let mut seen_seeds: FxHashSet<&EvalRow> = FxHashSet::with_hasher(FxBuildHasher);
        let mut surviving: Vec<Vec<BoundRow<'a>>> = Vec::with_capacity(seed_table.rows.len());
        for row in &seed_table.rows {
            if !seen_seeds.insert(row) {
                continue;
            }
            if pred::eval_local_filters(
                clause.seed_local_filters.as_ref(),
                seed_idx,
                row,
                indexes,
                self,
            )? == Flag::Lowered
            {
                continue;
            }
            let mut tuple = vec![BoundRow::Empty; binding_count];
            if let Some(slot) = tuple.get_mut(seed_idx.0) {
                *slot = BoundRow::Row(row);
            }
            surviving.push(tuple);
        }
        Ok(surviving)
    }
}

/// Execute one compiled Stage-2 clause and append projected hits to `state.hits`.
pub(super) fn execute_clause(
    clause: &CompiledCompareClause,
    state: &mut ProgramExecState<'_>,
) -> Result<(), ExecError> {
    for cycle_spec in &clause.cycles {
        match cycle_spec {
            CompiledCycleSpec::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                ..
            } => {
                ctx::ensure_scc(
                    &mut state.ctx,
                    SccCacheKey {
                        edge_relation: *edge_relation,
                        src_column: ColumnIndex(usize::from(*src_column)),
                        dst_column: ColumnIndex(usize::from(*dst_column)),
                    },
                )?;
            }
            CompiledCycleSpec::ReachableCount {
                edge_relation,
                src_column,
                dst_column,
                ..
            } => {
                ctx::ensure_reachability(
                    &mut state.ctx,
                    SccCacheKey {
                        edge_relation: *edge_relation,
                        src_column: ColumnIndex(usize::from(*src_column)),
                        dst_column: ColumnIndex(usize::from(*dst_column)),
                    },
                )?;
            }
        }
    }
    let mut clause_budget = ctx::fresh_join_budget();
    let mut built_subqueries: Vec<BuiltSubquery<'_>> = Vec::with_capacity(clause.subqueries.len());
    for spec in &clause.subqueries {
        let built = subquery::build_subquery(
            spec,
            &state.ctx,
            clause.subqueries.as_ref(),
            built_subqueries.as_slice(),
            clause.cycles.as_ref(),
            &mut clause_budget,
        )?;
        state.subquery_builds = ProbeCount(state.subquery_builds.0.saturating_add(1_usize));
        built_subqueries.push(built);
    }
    let indexes = ClauseIndexes {
        ctx: &state.ctx,
        subquery_specs: &clause.subqueries,
        subqueries: &built_subqueries,
        cycles: &clause.cycles,
    };
    let mut surviving = clause_budget.scan_seed_rows(clause, &indexes)?;
    for step in &clause.join_steps {
        surviving = join::execute_join_step(step, surviving, &indexes, &mut clause_budget)?;
        if surviving.is_empty() {
            break;
        }
    }
    for tuple in &surviving {
        if tail::check_tuple_tail(clause, tuple.as_slice(), &indexes, &mut clause_budget)?
            == Flag::Raised
        {
            state
                .hits
                .push(cycle::project_compare_hit(clause, tuple.as_slice())?);
        }
    }
    #[cfg(test)]
    {
        state.key_probes = ProbeCount(
            state
                .key_probes
                .0
                .saturating_add(clause_budget.key_probes.0),
        );
        state.bucket_probes = ProbeCount(
            state
                .bucket_probes
                .0
                .saturating_add(clause_budget.bucket_probes.0),
        );
    }
    Ok(())
}
