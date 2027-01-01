//! Validated relation table registry, upfront SCC caching, and complexity budget checks.

use super::super::super::super::errors::ExecError;
use super::super::super::super::schema::{EvalProgram, RelationSet};
use super::super::super::ir::schema::{
    BucketId, ProbeCount, RelationId, RelationLookup, ScalarInt, SubqueryId,
};
use super::super::constants::{
    DEFAULT_MAX_BUCKET_PROBES, DEFAULT_MAX_INTERMEDIATE_ROWS, DEFAULT_MAX_KEY_BUCKET_PROBES,
};
use super::super::types::{ExecCtx, JoinBudget, KeyCell, SccCacheKey};
use super::graph;
use ryo_language::Flag;
use std::collections::BTreeMap;

/// Validate `tables` against `program.relations` and construct an `ExecCtx`.
pub(super) fn build_exec_ctx<'a>(
    program: &EvalProgram,
    tables: &'a [RelationSet],
) -> Result<ExecCtx<'a>, ExecError> {
    let mut by_name: BTreeMap<RelationLookup<'a>, &'a RelationSet> = BTreeMap::new();
    for table in tables {
        if by_name
            .insert(RelationLookup(table.name.as_ref()), table)
            .is_some()
        {
            return Err(ExecError::DuplicateRelation);
        }
    }
    let mut resolved = Vec::with_capacity(program.relations.len());
    for rel_name in &program.relations {
        let Some(&table) = by_name.get(&RelationLookup(rel_name.as_ref())) else {
            return Err(ExecError::MissingRelation);
        };
        resolved.push(table);
    }
    Ok(ExecCtx {
        tables: resolved.into_boxed_slice(),
        scc_cache: BTreeMap::new(),
        reach_cache: BTreeMap::new(),
    })
}

/// Look up a validated `RelationSet` by dense `RelationId`.
pub(super) fn lookup_table<'a>(
    ctx: &ExecCtx<'a>,
    id: RelationId,
) -> Result<&'a RelationSet, ExecError> {
    ctx.tables
        .get(id.0)
        .copied()
        .ok_or(ExecError::MissingRelation)
}

/// Ensure the Tarjan SCC index for `key` is prebuilt and cached inside `ctx`.
pub(super) fn ensure_scc(ctx: &mut ExecCtx<'_>, key: SccCacheKey) -> Result<(), ExecError> {
    if ctx.scc_cache.contains_key(&key) {
        return Ok(());
    }
    let table = lookup_table(ctx, key.edge_relation)?;
    let built = graph::build_scc_index(table, key.src_column, key.dst_column)?;
    drop(ctx.scc_cache.insert(key, built));
    Ok(())
}

/// Probe a prebuilt SCC cache entry for directed cycle membership in O(1).
pub(super) fn check_cyclic(
    ctx: &ExecCtx<'_>,
    key: SccCacheKey,
    from: &KeyCell,
    to: &KeyCell,
) -> Result<Flag, ExecError> {
    let Some(index) = ctx.scc_cache.get(&key) else {
        return Err(ExecError::MissingSccIndex);
    };
    Ok(graph::query_cycle(index, from, to))
}

/// Ensure the reachability count index for `key` is prebuilt and cached inside `ctx`.
pub(super) fn ensure_reachability(
    ctx: &mut ExecCtx<'_>,
    key: SccCacheKey,
) -> Result<(), ExecError> {
    if ctx.reach_cache.contains_key(&key) {
        return Ok(());
    }
    let table = lookup_table(ctx, key.edge_relation)?;
    let built = graph::build_reachability_index(table, key.src_column, key.dst_column)?;
    drop(ctx.reach_cache.insert(key, built));
    Ok(())
}

/// Probe a prebuilt reachability cache entry for distinct reachable destination vertex count in O(1).
pub(super) fn query_reachable_count(
    ctx: &ExecCtx<'_>,
    key: SccCacheKey,
    from: &KeyCell,
) -> Result<ScalarInt, ExecError> {
    let Some(index) = ctx.reach_cache.get(&key) else {
        return Err(ExecError::MissingSccIndex);
    };
    Ok(graph::query_reachable_count(index, from))
}

/// Initialize a fresh per-clause `JoinBudget` with default safety ceilings.
pub(super) const fn fresh_join_budget() -> JoinBudget {
    JoinBudget {
        key_probes: ProbeCount(0_usize),
        bucket_probes: ProbeCount(0_usize),
        max_probes: ProbeCount(DEFAULT_MAX_BUCKET_PROBES),
        max_key_bucket_probes: ProbeCount(DEFAULT_MAX_KEY_BUCKET_PROBES),
        max_intermediate_rows: ProbeCount(DEFAULT_MAX_INTERMEDIATE_ROWS),
        subquery_key_probes: Vec::new(),
    }
}

/// Charge one multi-row bucket candidate probe against `budget`.
pub(super) fn charge_probe(budget: &mut JoinBudget) -> Result<(), ExecError> {
    budget.bucket_probes = ProbeCount(budget.bucket_probes.0.saturating_add(1_usize));
    if budget.bucket_probes.0 > budget.max_probes.0 {
        return Err(ExecError::JoinExplosion);
    }
    Ok(())
}

/// Verify a single repeated key's cumulative probe fanout stays within ceiling.
pub(super) fn check_key_fanout(
    budget: &JoinBudget,
    key_probes: ProbeCount,
) -> Result<(), ExecError> {
    if key_probes.0 > budget.max_key_bucket_probes.0 {
        return Err(ExecError::JoinExplosion);
    }
    Ok(())
}

/// Charge one multi-row bucket probe against `(subquery, bucket_id)`'s per-key fanout budget.
pub(super) fn charge_key_bucket(
    budget: &mut JoinBudget,
    subquery: SubqueryId,
    bucket_id: BucketId,
) -> Result<(), ExecError> {
    if budget.subquery_key_probes.len() <= subquery.0 {
        budget
            .subquery_key_probes
            .resize_with(subquery.0 + 1_usize, Vec::new);
    }
    let next_count = if let Some(per_bucket) = budget.subquery_key_probes.get_mut(subquery.0) {
        if per_bucket.len() <= bucket_id.0 {
            per_bucket.resize(bucket_id.0 + 1_usize, ProbeCount(0_usize));
        }
        match per_bucket.get_mut(bucket_id.0) {
            Some(count) => {
                *count = ProbeCount(count.0.saturating_add(1_usize));
                *count
            }
            None => ProbeCount(0_usize),
        }
    } else {
        ProbeCount(0_usize)
    };
    check_key_fanout(budget, next_count)
}

/// Verify an intermediate joined tuple count stays within the bounded row budget.
pub(super) fn check_intermediate_rows(
    budget: &JoinBudget,
    count: ProbeCount,
) -> Result<(), ExecError> {
    if count.0 > budget.max_intermediate_rows.0 {
        return Err(ExecError::JoinExplosion);
    }
    Ok(())
}
