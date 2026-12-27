//! Single-clause Stage-2 compilation: conjunct partitioning, join planning, and semi-join liveness.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledCompareClause, CompiledComparePred, CompiledEmitField, CycleId, SubqueryId,
};
use super::compile::{ClauseHoist, RelationInterner};
use super::compile_expr::compile_expr;
use super::compile_join::build_join_plan;
use super::compile_liveness::{DownstreamRefs, assign_semi_join_modes, pred_bindings};
use super::compile_pred::compile_pred;
use crate::direct_match::schema::RuleOrdinal;
use ryo_plan::compare_plan::types::{
    CompareClause, CompareEmitAnchor, CompareExpr, ComparePredicate,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Flatten top-level `ComparePredicate::And` nodes into a linear list of conjuncts (iterative).
fn flatten_conjuncts(pred: &ComparePredicate) -> Vec<&ComparePredicate> {
    let mut out = Vec::with_capacity(8_usize);
    let mut stack = vec![pred];
    while let Some(cur) = stack.pop() {
        match cur {
            ComparePredicate::True => {}
            ComparePredicate::And(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            ComparePredicate::Or(..)
            | ComparePredicate::Compare(_)
            | ComparePredicate::NotExists { .. }
            | ComparePredicate::Exists { .. }
            | ComparePredicate::Count { .. }
            | ComparePredicate::Cyclic { .. } => out.push(cur),
        }
    }
    out
}

/// Partitioned top-level conjuncts extracted from one `CompareClause`.
struct ClauseParts<'a> {
    /// Per-binding single-relation local filters.
    local_filters: Vec<Vec<CompiledComparePred>>,
    /// Top-level hoisted subquery IDs.
    top_subqueries: Vec<SubqueryId>,
    /// Top-level hoisted cycle IDs.
    top_cycles: Vec<CycleId>,
    /// Multi-binding or complex conjuncts handed to join planning.
    general: Vec<&'a ComparePredicate>,
}

impl<'a> ClauseParts<'a> {
    /// Partition flattened top-level conjuncts into local filters, hoisted subqueries/cycles, and joins.
    fn partition(
        conjuncts: &[&'a ComparePredicate],
        binding_count: usize,
        hoist: &mut ClauseHoist<'_>,
    ) -> Result<Self, CompareCompileError> {
        let mut local_filters: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); binding_count];
        let mut top_subqueries = Vec::with_capacity(conjuncts.len());
        let mut top_cycles = Vec::with_capacity(conjuncts.len());
        let mut general = Vec::with_capacity(conjuncts.len());
        let mut refs = BTreeSet::new();
        for &conj in conjuncts {
            match conj {
                ComparePredicate::NotExists { .. }
                | ComparePredicate::Exists { .. }
                | ComparePredicate::Count { .. } => {
                    let CompiledComparePred::Subquery(id) =
                        compile_pred(conj, binding_count, hoist)?
                    else {
                        return Err(CompareCompileError::UnboundedJoin);
                    };
                    top_subqueries.push(id);
                }
                ComparePredicate::Cyclic {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    to_expr,
                } => {
                    let id = hoist.compile_cycle(
                        edge_relation.as_ref(),
                        *src_column,
                        *dst_column,
                        from_expr,
                        to_expr,
                    )?;
                    top_cycles.push(id);
                }
                ComparePredicate::True | ComparePredicate::And(..) => {}
                ComparePredicate::Or(..) | ComparePredicate::Compare(_) => {
                    refs.clear();
                    pred_bindings(conj, binding_count, &mut refs);
                    if refs.len() == 1_usize
                        && let Some(&single_idx) = refs.iter().next()
                        && let Some(bucket) = local_filters.get_mut(single_idx)
                    {
                        bucket.push(compile_pred(conj, binding_count, hoist)?);
                    } else {
                        general.push(conj);
                    }
                }
            }
        }
        Ok(Self {
            local_filters,
            top_subqueries,
            top_cycles,
            general,
        })
    }
}

/// Compile one `CompareClause` into a hash-indexed `CompiledCompareClause`.
pub(super) fn compile_clause(
    rule: RuleOrdinal,
    clause: &CompareClause,
    relations: &mut RelationInterner,
) -> Result<CompiledCompareClause, CompareCompileError> {
    let binding_count = clause.bindings.len();
    if binding_count == 0_usize {
        return Err(CompareCompileError::EmptyBindings);
    }
    let anchor_binding = match clause.anchor {
        CompareEmitAnchor::SpanColumn(col) | CompareEmitAnchor::FileColumn(col) => {
            usize::from(col.binding)
        }
    };
    let seed_idx = if anchor_binding < binding_count {
        anchor_binding
    } else {
        0_usize
    };
    let Some(seed_binding) = clause.bindings.get(seed_idx) else {
        return Err(CompareCompileError::EmptyBindings);
    };
    let seed_relation = relations.intern(seed_binding.relation.as_ref());
    let mut hoist = ClauseHoist::new(relations);
    let conjuncts = flatten_conjuncts(&clause.predicate);
    let parts = ClauseParts::partition(&conjuncts, binding_count, &mut hoist)?;
    let mut built_join = build_join_plan(
        clause,
        seed_idx,
        &parts.general,
        parts.local_filters,
        &mut hoist,
    )?;
    let mut fields = Vec::with_capacity(clause.fields.len());
    for field in &clause.fields {
        if matches!(field.expr, CompareExpr::Tuple(_)) {
            return Err(CompareCompileError::UnsupportedTupleConversion);
        }
        fields.push(CompiledEmitField {
            name: Box::from(field.name.as_ref()),
            expr: compile_expr(&field.expr)?,
        });
    }
    assign_semi_join_modes(
        &DownstreamRefs {
            binding_count,
            seed_binding: seed_idx,
            anchor: clause.anchor,
            fields: &fields,
            residuals: &built_join.residuals,
            top_subqueries: &parts.top_subqueries,
            top_cycles: &parts.top_cycles,
            subqueries: &hoist.subqueries,
            cycles: &hoist.cycles,
        },
        &mut built_join.steps,
    );
    Ok(CompiledCompareClause {
        rule,
        binding_count: Count(binding_count),
        seed_binding: Count(seed_idx),
        seed_relation,
        seed_local_filters: built_join.seed_local.into_boxed_slice(),
        join_steps: built_join.steps.into_boxed_slice(),
        subqueries: hoist.subqueries.into_boxed_slice(),
        cycles: hoist.cycles.into_boxed_slice(),
        top_subqueries: parts.top_subqueries.into_boxed_slice(),
        top_cycles: parts.top_cycles.into_boxed_slice(),
        residual_predicates: built_join.residuals.into_boxed_slice(),
        anchor: clause.anchor,
        fields: fields.into_boxed_slice(),
    })
}
