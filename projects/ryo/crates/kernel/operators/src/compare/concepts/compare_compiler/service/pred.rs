//! Single-worklist Stage-2 predicate compiler and equi-join key extractor.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::ir::schema::{
    ArityCount, BindingIndex, CompareBindingCount, CompiledAntijoin, CompiledComparePred,
    CompiledGroupCount, CompiledJoinKeyPair, CompiledSubquery, ExistencePolarity, RelationLookup,
    StackOffset,
};
use super::super::types::{
    ActiveSubquery, ActiveSubqueryKind, ClauseHoist, CompilePredFrame, CycleCompileInput,
    EquiMatch, PoppedSubqueryFilters, PredWorkState, ReachableCompileInput,
};
use super::{CompareCompilerService, expr, liveness};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::{CompareExpr, ComparePredicate, ScalarEquiDir};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::table::types::Count;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Extract non-constant equi-join key pairs connecting `joined` to `next_binding` from `pred`.
    pub(super) fn extract_equi_keys(
        &self,
        pred: &ComparePredicate,
        joined: &BTreeSet<BindingIndex>,
        next_binding: BindingIndex,
        out: &mut Vec<CompiledJoinKeyPair>,
    ) -> Result<EquiMatch, PlanCompileError> {
        let ComparePredicate::Compare(comp) = pred else {
            return Ok(EquiMatch::None);
        };
        if comp.operator != Comparison::Equal {
            return Ok(EquiMatch::None);
        }
        let raw_joined: Vec<Count> = joined.iter().map(|idx| Count(idx.0)).collect();
        if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
            (&comp.left_expr, &comp.right_expr)
        {
            if left_items.len() != right_items.len() {
                return Ok(EquiMatch::None);
            }
            let before = out.len();
            let mut all_matched = Flag::Raised;
            for (l_item, r_item) in left_items.iter().zip(right_items) {
                match self.compare_lower.classify_scalar_equi_pair(
                    l_item,
                    r_item,
                    raw_joined.as_slice(),
                    Count(next_binding.0),
                ) {
                    ScalarEquiDir::LeftProbeRightBuild => out.push(CompiledJoinKeyPair {
                        probe_expr: expr::compile_expr(l_item)?,
                        build_expr: expr::compile_expr(r_item)?,
                    }),
                    ScalarEquiDir::RightProbeLeftBuild => out.push(CompiledJoinKeyPair {
                        probe_expr: expr::compile_expr(r_item)?,
                        build_expr: expr::compile_expr(l_item)?,
                    }),
                    ScalarEquiDir::None => {
                        all_matched = Flag::Lowered;
                    }
                }
            }
            if out.len() == before {
                return Ok(EquiMatch::None);
            }
            return Ok(if all_matched == Flag::Raised {
                EquiMatch::Full
            } else {
                EquiMatch::Partial
            });
        }
        match self.compare_lower.classify_scalar_equi_pair(
            &comp.left_expr,
            &comp.right_expr,
            raw_joined.as_slice(),
            Count(next_binding.0),
        ) {
            ScalarEquiDir::LeftProbeRightBuild => {
                out.push(CompiledJoinKeyPair {
                    probe_expr: expr::compile_expr(&comp.left_expr)?,
                    build_expr: expr::compile_expr(&comp.right_expr)?,
                });
                Ok(EquiMatch::Full)
            }
            ScalarEquiDir::RightProbeLeftBuild => {
                out.push(CompiledJoinKeyPair {
                    probe_expr: expr::compile_expr(&comp.right_expr)?,
                    build_expr: expr::compile_expr(&comp.left_expr)?,
                });
                Ok(EquiMatch::Full)
            }
            ScalarEquiDir::None => Ok(EquiMatch::None),
        }
    }

    /// Flatten and partition one subquery conjunct into inner-local, key-pair, or residual stacks.
    fn flatten_subquery_step<'a>(
        &self,
        state: &mut PredWorkState<'a, '_, '_>,
        cur: &'a ComparePredicate,
    ) -> Result<(), PlanCompileError> {
        match cur {
            ComparePredicate::True => Ok(()),
            ComparePredicate::And(lhs, rhs) => {
                state
                    .work
                    .push(CompilePredFrame::FlattenSubqueryConjunct(rhs));
                state
                    .work
                    .push(CompilePredFrame::FlattenSubqueryConjunct(lhs));
                Ok(())
            }
            ComparePredicate::Or(..)
            | ComparePredicate::Compare(_)
            | ComparePredicate::NotExists { .. }
            | ComparePredicate::Exists { .. }
            | ComparePredicate::Count { .. }
            | ComparePredicate::Cyclic { .. }
            | ComparePredicate::ReachableCount { .. } => {
                let Some(outer_bindings) =
                    state.active_subqueries.last().map(|act| act.outer_bindings)
                else {
                    return Err(PlanCompileError::UnboundedJoin);
                };
                if liveness::has_binding_ref(cur, outer_bindings) == Flag::Lowered {
                    state.sub_inner_local.push(cur);
                    return Ok(());
                }
                match state.outer_set_len.0.cmp(&outer_bindings.0) {
                    Ordering::Less => {
                        state
                            .outer_set
                            .extend((state.outer_set_len.0..outer_bindings.0).map(BindingIndex));
                        state.outer_set_len = outer_bindings;
                    }
                    Ordering::Greater => {
                        drop(state.outer_set.split_off(&BindingIndex(outer_bindings.0)));
                        state.outer_set_len = outer_bindings;
                    }
                    Ordering::Equal => {}
                }
                let Some(active) = state.active_subqueries.last_mut() else {
                    return Err(PlanCompileError::UnboundedJoin);
                };
                active.correlated = Flag::Raised;
                match self.extract_equi_keys(
                    cur,
                    &state.outer_set,
                    BindingIndex(outer_bindings.0),
                    &mut state.sub_key_pairs,
                )? {
                    EquiMatch::Full => {}
                    EquiMatch::Partial | EquiMatch::None => state.sub_residual.push(cur),
                }
                Ok(())
            }
        }
    }

    /// Expand one `ComparePredicate` node onto the worklist.
    fn expand_pred_node<'a>(
        &self,
        state: &mut PredWorkState<'a, '_, '_>,
        cur: &'a ComparePredicate,
        outer: CompareBindingCount,
    ) -> Result<(), PlanCompileError> {
        match cur {
            ComparePredicate::And(lhs, rhs) => {
                state.work.push(CompilePredFrame::CombineAnd);
                state.work.push(CompilePredFrame::Compile {
                    pred: rhs,
                    outer_bindings: outer,
                });
                state.work.push(CompilePredFrame::Compile {
                    pred: lhs,
                    outer_bindings: outer,
                });
            }
            ComparePredicate::Or(lhs, rhs) => {
                state.work.push(CompilePredFrame::CombineOr);
                state.work.push(CompilePredFrame::Compile {
                    pred: rhs,
                    outer_bindings: outer,
                });
                state.work.push(CompilePredFrame::Compile {
                    pred: lhs,
                    outer_bindings: outer,
                });
            }
            ComparePredicate::True => state.built.push(CompiledComparePred::True),
            ComparePredicate::Compare(comp) => {
                state.built.push(CompiledComparePred::Compare(Arc::new(
                    self.compile_comparison(comp)?,
                )));
            }
            ComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => {
                let id = expr::register_cycle(
                    state.hoist,
                    CycleCompileInput {
                        edge_relation: RelationLookup(edge_relation.as_ref()),
                        src_column: *src_column,
                        dst_column: *dst_column,
                        from_expr,
                        to_expr,
                    },
                )?;
                state.built.push(CompiledComparePred::Cycle(id));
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
                    state.hoist,
                    ReachableCompileInput {
                        edge_relation: RelationLookup(edge_relation.as_ref()),
                        src_column: *src_column,
                        dst_column: *dst_column,
                        from_expr,
                        comparison: *comparison,
                        rhs,
                    },
                )?;
                state.built.push(CompiledComparePred::Cycle(id));
            }
            ComparePredicate::NotExists {
                relation,
                predicate,
            }
            | ComparePredicate::Exists {
                relation,
                predicate,
            } => {
                let polarity = if matches!(cur, ComparePredicate::Exists { .. }) {
                    ExistencePolarity::Present
                } else {
                    ExistencePolarity::Absent
                };
                state.push_subquery_start(
                    ActiveSubqueryKind::Antijoin(polarity),
                    RelationLookup(relation.as_ref()),
                    predicate.as_ref(),
                    outer,
                );
            }
            ComparePredicate::Count {
                relation,
                distinct,
                predicate,
                comparison,
                rhs,
            } => {
                let compiled_rhs = expr::compile_expr(rhs)?;
                state.push_subquery_start(
                    ActiveSubqueryKind::GroupCount {
                        distinct: *distinct,
                        comparison: *comparison,
                        rhs: compiled_rhs,
                    },
                    RelationLookup(relation.as_ref()),
                    predicate.as_ref(),
                    outer,
                );
            }
        }
        Ok(())
    }

    /// Compile one `ComparePredicate` iteratively while hoisting every nested subquery and cycle.
    pub(super) fn compile_pred(
        &self,
        pred: &ComparePredicate,
        outer_bindings: CompareBindingCount,
        hoist: &mut ClauseHoist<'_>,
    ) -> Result<CompiledComparePred, PlanCompileError> {
        let mut work = Vec::with_capacity(8_usize);
        work.push(CompilePredFrame::Compile {
            pred,
            outer_bindings,
        });
        let mut state = PredWorkState {
            hoist,
            work,
            built: Vec::with_capacity(4_usize),
            active_subqueries: Vec::with_capacity(2_usize),
            sub_inner_local: Vec::with_capacity(8_usize),
            sub_key_pairs: Vec::with_capacity(4_usize),
            sub_residual: Vec::with_capacity(4_usize),
            outer_set: BTreeSet::new(),
            outer_set_len: CompareBindingCount(0_usize),
        };
        while let Some(frame) = state.work.pop() {
            match frame {
                CompilePredFrame::FlattenSubqueryConjunct(cur) => {
                    self.flatten_subquery_step(&mut state, cur)?;
                }
                CompilePredFrame::BeginSubqueryCompile => {
                    state.begin_subquery_step()?;
                }
                CompilePredFrame::Compile {
                    pred: cur,
                    outer_bindings: outer,
                } => {
                    self.expand_pred_node(&mut state, cur, outer)?;
                }
                CompilePredFrame::CombineAnd
                | CompilePredFrame::CombineOr
                | CompilePredFrame::FinishAntijoin { .. }
                | CompilePredFrame::FinishGroupCount { .. } => {
                    state.finish_pred_frame(frame)?;
                }
            }
        }
        state.built.pop().ok_or(PlanCompileError::UnboundedJoin)
    }
}

impl<'a> PredWorkState<'a, '_, '_> {
    /// Validate a completed subquery partition and push compilation frames for its conjuncts.
    fn begin_subquery_step(&mut self) -> Result<(), PlanCompileError> {
        let Some(active) = self.active_subqueries.pop() else {
            return Err(PlanCompileError::UnboundedJoin);
        };
        let key_pairs = self.sub_key_pairs.split_off(active.keys_base.0);
        if active.correlated == Flag::Raised && key_pairs.is_empty() {
            return Err(PlanCompileError::UnboundedJoin);
        }
        let inner_len = ArityCount(
            self.sub_inner_local
                .len()
                .saturating_sub(active.inner_base.0),
        );
        let residual_len = ArityCount(
            self.sub_residual
                .len()
                .saturating_sub(active.residual_base.0),
        );
        let inner_outer = CompareBindingCount(active.outer_bindings.0 + 1_usize);
        let finish = match active.kind {
            ActiveSubqueryKind::Antijoin(polarity) => CompilePredFrame::FinishAntijoin {
                polarity,
                relation: active.relation,
                inner_binding: Count(active.outer_bindings.0),
                key_pairs,
                correlated: active.correlated,
                inner_len,
                residual_len,
            },
            ActiveSubqueryKind::GroupCount {
                distinct,
                comparison,
                rhs,
            } => CompilePredFrame::FinishGroupCount {
                relation: active.relation,
                inner_binding: Count(active.outer_bindings.0),
                distinct,
                key_pairs,
                correlated: active.correlated,
                comparison,
                rhs,
                inner_len,
                residual_len,
            },
        };
        self.work.push(finish);
        self.work.extend(
            self.sub_residual
                .drain(active.residual_base.0..)
                .rev()
                .map(|pred| CompilePredFrame::Compile {
                    pred,
                    outer_bindings: inner_outer,
                }),
        );
        self.work.extend(
            self.sub_inner_local
                .drain(active.inner_base.0..)
                .rev()
                .map(|pred| CompilePredFrame::Compile {
                    pred,
                    outer_bindings: inner_outer,
                }),
        );
        Ok(())
    }

    /// Schedule flattening and compilation for one nested subquery.
    fn push_subquery_start(
        &mut self,
        kind: ActiveSubqueryKind,
        relation: RelationLookup<'_>,
        predicate: &'a ComparePredicate,
        outer: CompareBindingCount,
    ) {
        let rel_id = expr::intern_relation(self.hoist.relations, relation);
        self.active_subqueries.push(ActiveSubquery {
            kind,
            relation: rel_id,
            outer_bindings: outer,
            inner_base: StackOffset(self.sub_inner_local.len()),
            keys_base: StackOffset(self.sub_key_pairs.len()),
            residual_base: StackOffset(self.sub_residual.len()),
            correlated: Flag::Lowered,
        });
        self.work.push(CompilePredFrame::BeginSubqueryCompile);
        self.work
            .push(CompilePredFrame::FlattenSubqueryConjunct(predicate));
    }

    /// Pop inner-local and residual compiled predicates from `self.built`.
    fn pop_subquery_filters(
        &mut self,
        inner_len: ArityCount,
        residual_len: ArityCount,
    ) -> Result<PoppedSubqueryFilters, PlanCompileError> {
        let total = inner_len.0 + residual_len.0;
        if self.built.len() < total {
            return Err(PlanCompileError::UnboundedJoin);
        }
        let residual_start = self.built.len() - residual_len.0;
        let residual = self.built.split_off(residual_start);
        let inner_start = self.built.len() - inner_len.0;
        let inner_local = self.built.split_off(inner_start);
        Ok(PoppedSubqueryFilters {
            inner_local,
            residual,
        })
    }

    /// Reduce one post-order combiner or subquery-finalization frame onto `self.built`.
    fn finish_pred_frame(&mut self, frame: CompilePredFrame<'a>) -> Result<(), PlanCompileError> {
        match frame {
            CompilePredFrame::CombineAnd => {
                let (Some(rhs), Some(lhs)) = (self.built.pop(), self.built.pop()) else {
                    return Err(PlanCompileError::UnboundedJoin);
                };
                self.built
                    .push(CompiledComparePred::And(Box::new(lhs), Box::new(rhs)));
            }
            CompilePredFrame::CombineOr => {
                let (Some(rhs), Some(lhs)) = (self.built.pop(), self.built.pop()) else {
                    return Err(PlanCompileError::UnboundedJoin);
                };
                self.built
                    .push(CompiledComparePred::Or(Box::new(lhs), Box::new(rhs)));
            }
            CompilePredFrame::FinishAntijoin {
                polarity,
                relation,
                inner_binding,
                key_pairs,
                correlated,
                inner_len,
                residual_len,
            } => {
                let filters = self.pop_subquery_filters(inner_len, residual_len)?;
                let spec = CompiledAntijoin {
                    polarity,
                    relation,
                    inner_binding,
                    inner_local_filters: filters.inner_local,
                    key_pairs,
                    residual: filters.residual,
                    correlated,
                };
                let sub_id = expr::register_subquery(self.hoist, CompiledSubquery::Antijoin(spec));
                self.built.push(CompiledComparePred::Subquery(sub_id));
            }
            CompilePredFrame::FinishGroupCount {
                relation,
                inner_binding,
                distinct,
                key_pairs,
                correlated,
                comparison,
                rhs,
                inner_len,
                residual_len,
            } => {
                let filters = self.pop_subquery_filters(inner_len, residual_len)?;
                let spec = CompiledGroupCount {
                    relation,
                    inner_binding,
                    distinct,
                    inner_local_filters: filters.inner_local,
                    key_pairs,
                    residual: filters.residual,
                    correlated,
                    comparison,
                    rhs,
                };
                let sub_id =
                    expr::register_subquery(self.hoist, CompiledSubquery::GroupCount(spec));
                self.built.push(CompiledComparePred::Subquery(sub_id));
            }
            CompilePredFrame::Compile { .. }
            | CompilePredFrame::FlattenSubqueryConjunct(_)
            | CompilePredFrame::BeginSubqueryCompile => {
                return Err(PlanCompileError::UnboundedJoin);
            }
        }
        Ok(())
    }
}
