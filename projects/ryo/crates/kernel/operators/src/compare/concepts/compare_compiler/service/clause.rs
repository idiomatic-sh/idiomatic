//! Single-clause Stage-2 `CompareClause` -> `CompiledCompareClause` lowering pass.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::ir::schema::{
    BindingIndex, CompareBindingCount, CompiledCompareClause, CompiledComparePred,
    CompiledEmitField, FieldName, RelationLookup,
};
use super::super::types::{
    ClauseHoist, CycleCompileInput, DownstreamRefs, JoinPlanInput, PartitionedClause,
    ReachableCompileInput, RelationCatalog,
};
use super::{CompareCompilerService, expr, liveness};
use instrumentation::Instruments;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::{
    CompareClause, CompareEmitAnchor, CompareExpr, ComparePredicate,
};
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Flatten a top-level `ComparePredicate::And` tree into a linear conjunct slice.
fn flatten_conjuncts(root: &ComparePredicate) -> Vec<&ComparePredicate> {
    let mut out = Vec::with_capacity(8_usize);
    let mut stack = vec![root];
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
            | ComparePredicate::Cyclic { .. }
            | ComparePredicate::ReachableCount { .. } => out.push(cur),
        }
    }
    out
}

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Partition top-level conjuncts into local single-binding filters, hoisted checks, and join conjuncts.
    fn partition_clause<'a>(
        &self,
        hoist: &mut ClauseHoist<'_>,
        conjuncts: &[&'a ComparePredicate],
        binding_count: CompareBindingCount,
    ) -> Result<PartitionedClause<'a>, PlanCompileError> {
        let mut local_filters: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); binding_count.0];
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
                        self.compile_pred(conj, binding_count, hoist)?
                    else {
                        return Err(PlanCompileError::UnboundedJoin);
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
                    let id = expr::register_cycle(
                        hoist,
                        CycleCompileInput {
                            edge_relation: RelationLookup(edge_relation.as_ref()),
                            src_column: *src_column,
                            dst_column: *dst_column,
                            from_expr,
                            to_expr,
                        },
                    )?;
                    top_cycles.push(id);
                }
                ComparePredicate::ReachableCount {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    comparison,
                    rhs,
                } => {
                    let id = expr::register_reachable(
                        hoist,
                        ReachableCompileInput {
                            edge_relation: RelationLookup(edge_relation.as_ref()),
                            src_column: *src_column,
                            dst_column: *dst_column,
                            from_expr,
                            comparison: *comparison,
                            rhs,
                        },
                    )?;
                    top_cycles.push(id);
                }
                ComparePredicate::True | ComparePredicate::And(..) => {}
                ComparePredicate::Or(..) | ComparePredicate::Compare(_) => {
                    refs.clear();
                    liveness::collect_pred_bindings(conj, binding_count, &mut refs);
                    if refs.len() == 1_usize
                        && let Some(&single_idx) = refs.iter().next()
                        && let Some(bucket) = local_filters.get_mut(single_idx.0)
                    {
                        bucket.push(self.compile_pred(conj, binding_count, hoist)?);
                    } else {
                        general.push(conj);
                    }
                }
            }
        }
        Ok(PartitionedClause {
            local_filters,
            top_subqueries,
            top_cycles,
            general,
        })
    }

    /// Compile one planned `CompareClause` into a `CompiledCompareClause`.
    pub(super) fn compile_clause(
        &self,
        rule: Count,
        clause: &CompareClause,
        relations: &mut RelationCatalog,
    ) -> Result<CompiledCompareClause, PlanCompileError> {
        let binding_count = CompareBindingCount(clause.bindings.len());
        if binding_count.0 == 0_usize {
            return Err(PlanCompileError::EmptyBindings);
        }
        let anchor_binding = match clause.anchor {
            CompareEmitAnchor::SpanColumn(col) | CompareEmitAnchor::FileColumn(col) => {
                usize::from(col.binding)
            }
        };
        let seed_idx = BindingIndex(if anchor_binding < binding_count.0 {
            anchor_binding
        } else {
            0_usize
        });
        let Some(seed_binding) = clause.bindings.get(seed_idx.0) else {
            return Err(PlanCompileError::EmptyBindings);
        };
        let seed_relation =
            expr::intern_relation(relations, RelationLookup(seed_binding.relation.as_ref()));
        let mut hoist = ClauseHoist {
            relations,
            subqueries: Vec::new(),
            cycles: Vec::new(),
        };
        let conjuncts = flatten_conjuncts(&clause.predicate);
        let parts = self.partition_clause(&mut hoist, conjuncts.as_slice(), binding_count)?;
        let mut built_join = self.build_join_plan(
            JoinPlanInput {
                clause,
                seed_binding: seed_idx,
                general_conjuncts: parts.general.as_slice(),
                local_filters: parts.local_filters,
            },
            &mut hoist,
        )?;
        let mut fields = Vec::with_capacity(clause.fields.len());
        for field in &clause.fields {
            if matches!(field.expr, CompareExpr::Tuple(_)) {
                return Err(PlanCompileError::UnsupportedTupleConversion);
            }
            fields.push(CompiledEmitField {
                name: FieldName(Box::from(field.name.as_ref())),
                expr: expr::compile_expr(&field.expr)?,
            });
        }
        let refs = DownstreamRefs {
            binding_count,
            seed_binding: seed_idx,
            anchor: clause.anchor,
            witness: clause.witness,
            fields: &fields,
            residuals: &built_join.residuals,
            top_subqueries: &parts.top_subqueries,
            top_cycles: &parts.top_cycles,
            subqueries: &hoist.subqueries,
            cycles: &hoist.cycles,
        };
        liveness::assign_semi_join_modes(&refs, built_join.steps.as_mut_slice());
        Ok(CompiledCompareClause {
            rule,
            binding_count: Count(binding_count.0),
            seed_binding: Count(seed_idx.0),
            seed_relation,
            seed_local_filters: built_join.seed_local.into_boxed_slice(),
            join_steps: built_join.steps.into_boxed_slice(),
            subqueries: hoist.subqueries.into_boxed_slice(),
            cycles: hoist.cycles.into_boxed_slice(),
            top_subqueries: parts.top_subqueries.into_boxed_slice(),
            top_cycles: parts.top_cycles.into_boxed_slice(),
            residual_predicates: built_join.residuals.into_boxed_slice(),
            anchor: clause.anchor,
            witness: clause.witness,
            fields: fields.into_boxed_slice(),
        })
    }
}
