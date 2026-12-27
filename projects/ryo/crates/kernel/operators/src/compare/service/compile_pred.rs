//! Single-worklist Stage-2 predicate compiler and equi-join key extractor.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledAntijoin, CompiledCompareExpr, CompiledComparePred, CompiledGroupCount,
    CompiledJoinKeyPair, CompiledSubquery, ExistencePolarity, RelationId,
};
use super::compile::ClauseHoist;
use super::compile_expr::{compile_comparison, compile_expr};
use super::compile_liveness::pred_bindings;
use ryo_language::Flag;
use ryo_plan::compare_plan::service::join_check::{ScalarEquiDir, match_scalar_equi_pair};
use ryo_plan::compare_plan::types::{CompareDistinct, CompareExpr, ComparePredicate};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_table::table::types::Count;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Outcome of extracting non-constant equi-join key pairs from one top-level conjunct.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EquiMatch {
    /// Conjunct does not supply any non-constant equi-join key.
    None,
    /// Conjunct was completely consumed by appended pairs.
    Full,
    /// Tuple equality supplied some connecting pairs and must also remain as a residual filter.
    Partial,
}

/// Extract non-constant scalar equi-join key pairs connecting `joined` to `next_binding` into `out`.
pub(super) fn extract_equi_keys_into(
    pred: &ComparePredicate,
    joined: &BTreeSet<usize>,
    next_binding: usize,
    out: &mut Vec<CompiledJoinKeyPair>,
) -> Result<EquiMatch, CompareCompileError> {
    let ComparePredicate::Compare(comp) = pred else {
        return Ok(EquiMatch::None);
    };
    if comp.comparison != Comparison::Equal {
        return Ok(EquiMatch::None);
    }
    if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
        (&comp.left, &comp.right)
    {
        if left_items.len() != right_items.len() {
            return Ok(EquiMatch::None);
        }
        let before = out.len();
        let mut all_matched = Flag::Raised;
        for (l_item, r_item) in left_items.iter().zip(right_items) {
            match match_scalar_equi_pair(l_item, r_item, joined, next_binding) {
                ScalarEquiDir::LeftProbeRightBuild => out.push(CompiledJoinKeyPair {
                    probe_expr: compile_expr(l_item)?,
                    build_expr: compile_expr(r_item)?,
                }),
                ScalarEquiDir::RightProbeLeftBuild => out.push(CompiledJoinKeyPair {
                    probe_expr: compile_expr(r_item)?,
                    build_expr: compile_expr(l_item)?,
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
    match match_scalar_equi_pair(&comp.left, &comp.right, joined, next_binding) {
        ScalarEquiDir::LeftProbeRightBuild => {
            out.push(CompiledJoinKeyPair {
                probe_expr: compile_expr(&comp.left)?,
                build_expr: compile_expr(&comp.right)?,
            });
            Ok(EquiMatch::Full)
        }
        ScalarEquiDir::RightProbeLeftBuild => {
            out.push(CompiledJoinKeyPair {
                probe_expr: compile_expr(&comp.right)?,
                build_expr: compile_expr(&comp.left)?,
            });
            Ok(EquiMatch::Full)
        }
        ScalarEquiDir::None => Ok(EquiMatch::None),
    }
}

/// Specific subquery shape being partitioned on the unified compiler worklist.
enum ActiveSubqueryKind {
    /// Existential `not exists` / `exists` subquery.
    Antijoin(ExistencePolarity),
    /// Aggregate `count(...)` subquery.
    GroupCount {
        /// Optional distinct column projection.
        distinct: CompareDistinct,
        /// Count comparison operator.
        comparison: Comparison,
        /// Compiled right-hand threshold expression.
        rhs: CompiledCompareExpr,
    },
}

/// Offset-indexed marker for an in-progress subquery partition backed by flat compiler stacks.
struct ActiveSubquery {
    /// Target subquery kind.
    kind: ActiveSubqueryKind,
    /// Interned inner relation identifier.
    relation: RelationId,
    /// Outer binding count (also the inner row's binding slot index).
    outer_bindings: usize,
    /// Base index into `PredCompiler::sub_inner_local`.
    inner_base: usize,
    /// Base index into `PredCompiler::sub_key_pairs`.
    keys_base: usize,
    /// Base index into `PredCompiler::sub_residual`.
    residual_base: usize,
    /// Whether any conjunct referenced an outer binding `< outer_bindings`.
    correlated: Flag,
}

/// Unified post-order stack frame for single-worklist `compile_pred`.
enum CompilePredFrame<'a> {
    /// Compile `pred` under `outer_bindings` and push onto `built`.
    Compile {
        /// Predicate subtree to compile.
        pred: &'a ComparePredicate,
        /// Count of outer bindings visible to `pred`.
        outer_bindings: usize,
    },
    /// Flatten and partition one conjunct of the top `active_subqueries` entry.
    FlattenSubqueryConjunct(&'a ComparePredicate),
    /// Validate the top `active_subqueries` entry and schedule compilation of its conjuncts.
    BeginSubqueryCompile,
    /// Combine the top two compiled predicates into `CompiledComparePred::And`.
    CombineAnd,
    /// Combine the top two compiled predicates into `CompiledComparePred::Or`.
    CombineOr,
    /// Assemble a hoisted `CompiledAntijoin` from its compiled inner-local and residual predicates.
    FinishAntijoin {
        /// Existential polarity (`Present` vs `Absent`).
        polarity: ExistencePolarity,
        /// Interned inner relation identifier.
        relation: RelationId,
        /// Binding slot assigned to the inner relation row.
        inner_binding: Count,
        /// Correlated equi-join key pairs.
        key_pairs: Vec<CompiledJoinKeyPair>,
        /// Whether the subquery references any outer binding.
        correlated: Flag,
        /// Number of compiled inner-local filters on `built`.
        inner_len: usize,
        /// Number of compiled residual filters on `built`.
        residual_len: usize,
    },
    /// Assemble a hoisted `CompiledGroupCount` from its compiled inner-local and residual predicates.
    FinishGroupCount {
        /// Interned inner relation identifier.
        relation: RelationId,
        /// Binding slot assigned to the inner relation row.
        inner_binding: Count,
        /// Distinctness projection for counting.
        distinct: CompareDistinct,
        /// Correlated equi-join key pairs.
        key_pairs: Vec<CompiledJoinKeyPair>,
        /// Whether the subquery references any outer binding.
        correlated: Flag,
        /// Count comparison operator.
        comparison: Comparison,
        /// Compiled count right-hand side expression.
        rhs: CompiledCompareExpr,
        /// Number of compiled inner-local filters on `built`.
        inner_len: usize,
        /// Number of compiled residual filters on `built`.
        residual_len: usize,
    },
}

/// Unified single-worklist predicate compiler hoisting every subquery and cycle upfront.
struct PredCompiler<'a, 'b, 'c> {
    /// Clause hoist table receiving compiled subqueries and cycles.
    hoist: &'b mut ClauseHoist<'c>,
    /// Unified post-order work stack.
    work: Vec<CompilePredFrame<'a>>,
    /// Compiled predicate value stack.
    built: Vec<CompiledComparePred>,
    /// Stack of active subquery partition markers (zero per-subquery `Vec` allocations).
    active_subqueries: Vec<ActiveSubquery>,
    /// Flat stack of inner-only subquery conjuncts across active partitions.
    sub_inner_local: Vec<&'a ComparePredicate>,
    /// Flat stack of correlated equi-join keys across active partitions.
    sub_key_pairs: Vec<CompiledJoinKeyPair>,
    /// Flat stack of correlated residual subquery conjuncts across active partitions.
    sub_residual: Vec<&'a ComparePredicate>,
    /// Reusable set of outer bindings `0..outer_set_len` for equi-key extraction.
    outer_set: BTreeSet<usize>,
    /// Current cardinality of `outer_set`.
    outer_set_len: usize,
}

impl<'a> PredCompiler<'a, '_, '_> {
    /// Synchronize `self.outer_set` to contain exactly `0..target_len` with zero loops.
    fn sync_outer_set(&mut self, target_len: usize) {
        match self.outer_set_len.cmp(&target_len) {
            Ordering::Less => {
                self.outer_set.extend(self.outer_set_len..target_len);
                self.outer_set_len = target_len;
            }
            Ordering::Greater => {
                drop(self.outer_set.split_off(&target_len));
                self.outer_set_len = target_len;
            }
            Ordering::Equal => {}
        }
    }

    /// Schedule flattening and compilation for one subquery predicate with zero heap allocation.
    fn push_subquery_start(
        &mut self,
        kind: ActiveSubqueryKind,
        relation: &str,
        predicate: &'a ComparePredicate,
        outer_bindings: usize,
    ) {
        let rel_id = self.hoist.intern_relation(relation);
        self.active_subqueries.push(ActiveSubquery {
            kind,
            relation: rel_id,
            outer_bindings,
            inner_base: self.sub_inner_local.len(),
            keys_base: self.sub_key_pairs.len(),
            residual_base: self.sub_residual.len(),
            correlated: Flag::Lowered,
        });
        self.work.push(CompilePredFrame::BeginSubqueryCompile);
        self.work
            .push(CompilePredFrame::FlattenSubqueryConjunct(predicate));
    }

    /// Pop `inner_len + residual_len` compiled predicates from `self.built`.
    fn split_subquery_filters(
        &mut self,
        inner_len: usize,
        residual_len: usize,
    ) -> Result<(Vec<CompiledComparePred>, Vec<CompiledComparePred>), CompareCompileError> {
        let total = inner_len + residual_len;
        if self.built.len() < total {
            return Err(CompareCompileError::UnboundedJoin);
        }
        let residual_start = self.built.len() - residual_len;
        let residual = self.built.split_off(residual_start);
        let inner_start = self.built.len() - inner_len;
        let inner_local = self.built.split_off(inner_start);
        Ok((inner_local, residual))
    }

    /// Flatten and partition one subquery conjunct into the active subquery's flat stacks.
    fn step_flatten_conjunct(
        &mut self,
        cur: &'a ComparePredicate,
        outer_refs: &mut BTreeSet<usize>,
    ) -> Result<(), CompareCompileError> {
        match cur {
            ComparePredicate::True => Ok(()),
            ComparePredicate::And(lhs, rhs) => {
                self.work
                    .push(CompilePredFrame::FlattenSubqueryConjunct(rhs));
                self.work
                    .push(CompilePredFrame::FlattenSubqueryConjunct(lhs));
                Ok(())
            }
            ComparePredicate::Or(..)
            | ComparePredicate::Compare(_)
            | ComparePredicate::NotExists { .. }
            | ComparePredicate::Exists { .. }
            | ComparePredicate::Count { .. }
            | ComparePredicate::Cyclic { .. } => {
                let Some(outer_bindings) =
                    self.active_subqueries.last().map(|act| act.outer_bindings)
                else {
                    return Err(CompareCompileError::UnboundedJoin);
                };
                outer_refs.clear();
                pred_bindings(cur, outer_bindings, outer_refs);
                if outer_refs.is_empty() {
                    self.sub_inner_local.push(cur);
                    return Ok(());
                }
                self.sync_outer_set(outer_bindings);
                let Some(active) = self.active_subqueries.last_mut() else {
                    return Err(CompareCompileError::UnboundedJoin);
                };
                active.correlated = Flag::Raised;
                match extract_equi_keys_into(
                    cur,
                    &self.outer_set,
                    outer_bindings,
                    &mut self.sub_key_pairs,
                )? {
                    EquiMatch::Full => {}
                    EquiMatch::Partial | EquiMatch::None => self.sub_residual.push(cur),
                }
                Ok(())
            }
        }
    }

    /// Validate the top completed subquery partition and schedule its inner/residual filters.
    fn step_begin_subquery(&mut self) -> Result<(), CompareCompileError> {
        let Some(active) = self.active_subqueries.pop() else {
            return Err(CompareCompileError::UnboundedJoin);
        };
        let key_pairs = self.sub_key_pairs.split_off(active.keys_base);
        if active.correlated == Flag::Raised && key_pairs.is_empty() {
            return Err(CompareCompileError::UnboundedJoin);
        }
        let inner_len = self.sub_inner_local.len().saturating_sub(active.inner_base);
        let residual_len = self.sub_residual.len().saturating_sub(active.residual_base);
        let inner_outer = active.outer_bindings + 1_usize;
        let finish = match active.kind {
            ActiveSubqueryKind::Antijoin(polarity) => CompilePredFrame::FinishAntijoin {
                polarity,
                relation: active.relation,
                inner_binding: Count(active.outer_bindings),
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
                inner_binding: Count(active.outer_bindings),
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
                .drain(active.residual_base..)
                .rev()
                .map(|pred| CompilePredFrame::Compile {
                    pred,
                    outer_bindings: inner_outer,
                }),
        );
        self.work.extend(
            self.sub_inner_local
                .drain(active.inner_base..)
                .rev()
                .map(|pred| CompilePredFrame::Compile {
                    pred,
                    outer_bindings: inner_outer,
                }),
        );
        Ok(())
    }

    /// Expand one `ComparePredicate` node onto the compiler work and output stacks.
    fn step_compile_node(
        &mut self,
        cur: &'a ComparePredicate,
        outer: usize,
    ) -> Result<(), CompareCompileError> {
        match cur {
            ComparePredicate::And(lhs, rhs) => {
                self.work.push(CompilePredFrame::CombineAnd);
                self.work.push(CompilePredFrame::Compile {
                    pred: rhs,
                    outer_bindings: outer,
                });
                self.work.push(CompilePredFrame::Compile {
                    pred: lhs,
                    outer_bindings: outer,
                });
            }
            ComparePredicate::Or(lhs, rhs) => {
                self.work.push(CompilePredFrame::CombineOr);
                self.work.push(CompilePredFrame::Compile {
                    pred: rhs,
                    outer_bindings: outer,
                });
                self.work.push(CompilePredFrame::Compile {
                    pred: lhs,
                    outer_bindings: outer,
                });
            }
            ComparePredicate::True => self.built.push(CompiledComparePred::True),
            ComparePredicate::Compare(comp) => {
                self.built
                    .push(CompiledComparePred::Compare(Arc::new(compile_comparison(
                        comp,
                    )?)));
            }
            ComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => {
                let id = self.hoist.compile_cycle(
                    edge_relation.as_ref(),
                    *src_column,
                    *dst_column,
                    from_expr,
                    to_expr,
                )?;
                self.built.push(CompiledComparePred::Cycle(id));
            }
            ComparePredicate::NotExists {
                relation,
                predicate,
            } => self.push_subquery_start(
                ActiveSubqueryKind::Antijoin(ExistencePolarity::Absent),
                relation.as_ref(),
                predicate,
                outer,
            ),
            ComparePredicate::Exists {
                relation,
                predicate,
            } => self.push_subquery_start(
                ActiveSubqueryKind::Antijoin(ExistencePolarity::Present),
                relation.as_ref(),
                predicate,
                outer,
            ),
            ComparePredicate::Count {
                relation,
                distinct,
                predicate,
                comparison,
                rhs,
            } => {
                let compiled_rhs = compile_expr(rhs)?;
                self.push_subquery_start(
                    ActiveSubqueryKind::GroupCount {
                        distinct: *distinct,
                        comparison: *comparison,
                        rhs: compiled_rhs,
                    },
                    relation.as_ref(),
                    predicate,
                    outer,
                );
            }
        }
        Ok(())
    }

    /// Reduce a post-order combiner or subquery-finalization frame onto `self.built`.
    fn step_finish_frame(
        &mut self,
        frame: CompilePredFrame<'a>,
    ) -> Result<(), CompareCompileError> {
        match frame {
            CompilePredFrame::CombineAnd => {
                let (Some(rhs), Some(lhs)) = (self.built.pop(), self.built.pop()) else {
                    return Err(CompareCompileError::UnboundedJoin);
                };
                self.built
                    .push(CompiledComparePred::And(Box::new(lhs), Box::new(rhs)));
            }
            CompilePredFrame::CombineOr => {
                let (Some(rhs), Some(lhs)) = (self.built.pop(), self.built.pop()) else {
                    return Err(CompareCompileError::UnboundedJoin);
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
                let (inner_local_filters, residual) =
                    self.split_subquery_filters(inner_len, residual_len)?;
                let spec = CompiledAntijoin {
                    polarity,
                    relation,
                    inner_binding,
                    inner_local_filters,
                    key_pairs,
                    residual,
                    correlated,
                };
                self.built.push(CompiledComparePred::Subquery(
                    self.hoist.push_subquery(CompiledSubquery::Antijoin(spec)),
                ));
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
                let (inner_local_filters, residual) =
                    self.split_subquery_filters(inner_len, residual_len)?;
                let spec = CompiledGroupCount {
                    relation,
                    inner_binding,
                    distinct,
                    inner_local_filters,
                    key_pairs,
                    residual,
                    correlated,
                    comparison,
                    rhs,
                };
                self.built.push(CompiledComparePred::Subquery(
                    self.hoist.push_subquery(CompiledSubquery::GroupCount(spec)),
                ));
            }
            CompilePredFrame::Compile { .. }
            | CompilePredFrame::FlattenSubqueryConjunct(_)
            | CompilePredFrame::BeginSubqueryCompile => {
                return Err(CompareCompileError::UnboundedJoin);
            }
        }
        Ok(())
    }
}

/// Compile a general `ComparePredicate` iteratively into `CompiledComparePred`, hoisting every subquery & cycle.
pub(super) fn compile_pred(
    pred: &ComparePredicate,
    outer_bindings: usize,
    hoist: &mut ClauseHoist<'_>,
) -> Result<CompiledComparePred, CompareCompileError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(CompilePredFrame::Compile {
        pred,
        outer_bindings,
    });
    let mut outer_refs = BTreeSet::new();
    let mut compiler = PredCompiler {
        hoist,
        work,
        built: Vec::with_capacity(4_usize),
        active_subqueries: Vec::with_capacity(2_usize),
        sub_inner_local: Vec::with_capacity(8_usize),
        sub_key_pairs: Vec::with_capacity(4_usize),
        sub_residual: Vec::with_capacity(4_usize),
        outer_set: BTreeSet::new(),
        outer_set_len: 0_usize,
    };
    while let Some(frame) = compiler.work.pop() {
        match frame {
            CompilePredFrame::FlattenSubqueryConjunct(cur) => {
                compiler.step_flatten_conjunct(cur, &mut outer_refs)?;
            }
            CompilePredFrame::BeginSubqueryCompile => compiler.step_begin_subquery()?,
            CompilePredFrame::Compile {
                pred: cur,
                outer_bindings: outer,
            } => compiler.step_compile_node(cur, outer)?,
            CompilePredFrame::CombineAnd
            | CompilePredFrame::CombineOr
            | CompilePredFrame::FinishAntijoin { .. }
            | CompilePredFrame::FinishGroupCount { .. } => compiler.step_finish_frame(frame)?,
        }
    }
    compiler
        .built
        .pop()
        .ok_or(CompareCompileError::UnboundedJoin)
}
