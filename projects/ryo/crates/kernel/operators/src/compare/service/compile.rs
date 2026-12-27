//! Zero-fallback Stage-2 join planner lowering `ComparePlan`s into hash-indexed `CompareProgram`s.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompareProgram, CompiledAntijoin, CompiledCompareClause, CompiledCompareExpr,
    CompiledComparePred, CompiledCycleSpec, CompiledEmitField, CompiledGroupCount,
    CompiledJoinKeyPair, CompiledSubquery, CycleId, ExistencePolarity, RelationId, SubqueryId,
};
use super::compile_expr::{compile_comparison, compile_expr};
use super::compile_join::build_join_plan;
use super::compile_liveness::{DownstreamRefs, assign_semi_join_modes, pred_bindings};
use crate::direct_match::schema::RuleOrdinal;
use ryo_language::Flag;
use ryo_plan::compare_plan::service::join_check::{ScalarEquiDir, match_scalar_equi_pair};
use ryo_plan::compare_plan::types::{
    CompareClause, CompareDistinct, CompareExpr, ComparePlan, ComparePredicate,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Program-wide relation interner assigning dense validated `RelationId`s.
pub(super) struct RelationInterner {
    /// Ordered unique relation names indexed by `RelationId`.
    names: Vec<Box<str>>,
    /// Lookup from relation name to `RelationId`.
    by_name: BTreeMap<Box<str>, RelationId>,
}

impl RelationInterner {
    /// Construct an empty relation interner.
    fn new() -> Self {
        Self {
            names: Vec::new(),
            by_name: BTreeMap::new(),
        }
    }

    /// Intern `name` and return its dense `RelationId`.
    fn intern(&mut self, name: &str) -> RelationId {
        if let Some(&id) = self.by_name.get(name) {
            return id;
        }
        let id = RelationId(self.names.len());
        let boxed: Box<str> = Box::from(name);
        self.names.push(boxed.clone());
        self.by_name.extend([(boxed, id)]);
        id
    }
}

/// Clause-scoped table hoisting every nested subquery and cycle check upfront in topological post-order.
pub(super) struct ClauseHoist<'a> {
    /// Program-wide relation interner.
    relations: &'a mut RelationInterner,
    /// Hoisted antijoins, semijoins, and group-counts in topological post-order.
    subqueries: Vec<CompiledSubquery>,
    /// Hoisted Tarjan SCC cycle specs from every reachable predicate in the clause.
    cycles: Vec<CompiledCycleSpec>,
}

impl ClauseHoist<'_> {
    /// Intern one relation name into the program-wide table.
    pub(super) fn intern_relation(&mut self, name: &str) -> RelationId {
        self.relations.intern(name)
    }

    /// Register one compiled subquery and return its `SubqueryId`.
    fn push_subquery(&mut self, spec: CompiledSubquery) -> SubqueryId {
        let id = SubqueryId(self.subqueries.len());
        self.subqueries.push(spec);
        id
    }

    /// Register one compiled cycle spec and return its `CycleId`.
    fn push_cycle(&mut self, spec: CompiledCycleSpec) -> CycleId {
        let id = CycleId(self.cycles.len());
        self.cycles.push(spec);
        id
    }
}

/// Compile all clauses belonging to one rule's `ComparePlan`.
fn compile_plan_clauses(
    rule: RuleOrdinal,
    plan: &ComparePlan,
    relations: &mut RelationInterner,
    clauses: &mut Vec<CompiledCompareClause>,
) -> Result<(), CompareCompileError> {
    for clause in &plan.clauses {
        clauses.push(compile_clause(rule, clause, relations)?);
    }
    Ok(())
}

/// Compile a slice of per-rule `ComparePlan`s into one `CompareProgram`, rejecting unbounded joins.
pub(super) fn compile_compare_plans(
    plans: &[ComparePlan],
) -> Result<CompareProgram, CompareCompileError> {
    let mut relations = RelationInterner::new();
    let mut clauses = Vec::new();
    for (rule_idx, plan) in plans.iter().enumerate() {
        compile_plan_clauses(RuleOrdinal(rule_idx), plan, &mut relations, &mut clauses)?;
    }
    Ok(CompareProgram {
        relations: relations.names.into_boxed_slice(),
        clauses: clauses.into_boxed_slice(),
    })
}

/// Flatten top-level `ComparePredicate::And` nodes into a linear list of conjuncts (iterative).
fn flatten_conjuncts<'a>(pred: &'a ComparePredicate, out: &mut Vec<&'a ComparePredicate>) {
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
}

/// Compile one `ComparePredicate::Cyclic` into `hoist.cycles`, rejecting tuple vertex expressions.
fn compile_cycle_spec(
    edge_relation: &str,
    src_column: Count,
    dst_column: Count,
    from_expr: &CompareExpr,
    to_expr: &CompareExpr,
    hoist: &mut ClauseHoist<'_>,
) -> Result<CycleId, CompareCompileError> {
    if matches!(from_expr, CompareExpr::Tuple(_)) || matches!(to_expr, CompareExpr::Tuple(_)) {
        return Err(CompareCompileError::UnsupportedTupleConversion);
    }
    let rel_id = hoist.relations.intern(edge_relation);
    let spec = CompiledCycleSpec {
        edge_relation: rel_id,
        src_column,
        dst_column,
        from_expr: compile_expr(from_expr)?,
        to_expr: compile_expr(to_expr)?,
    };
    Ok(hoist.push_cycle(spec))
}

/// Post-order stack frame for iterative `compile_pred` (zero call-stack recursion).
enum CompilePredFrame<'a> {
    /// Compile `pred` under `outer_bindings` and push onto the result stack.
    Compile {
        /// Predicate subtree to compile.
        pred: &'a ComparePredicate,
        /// Count of outer bindings visible to `pred`.
        outer_bindings: usize,
    },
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
        key_pairs: Box<[CompiledJoinKeyPair]>,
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
        key_pairs: Box<[CompiledJoinKeyPair]>,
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

/// Push inner-local and residual subquery conjuncts onto `work` in reverse so `built` preserves order.
fn push_subquery_slices<'a>(
    inner_local: &[&'a ComparePredicate],
    residual: &[&'a ComparePredicate],
    inner_outer_bindings: usize,
    work: &mut Vec<CompilePredFrame<'a>>,
) {
    for &pred in residual.iter().rev() {
        work.push(CompilePredFrame::Compile {
            pred,
            outer_bindings: inner_outer_bindings,
        });
    }
    for &pred in inner_local.iter().rev() {
        work.push(CompilePredFrame::Compile {
            pred,
            outer_bindings: inner_outer_bindings,
        });
    }
}

/// Drained inner-local and residual predicate slices for one hoisted subquery.
struct DrainedSubqueryFilters {
    /// Inner-only local predicate filters.
    inner_local: Box<[CompiledComparePred]>,
    /// Correlated residual predicate filters.
    residual: Box<[CompiledComparePred]>,
}

/// Drain `(inner_local, residual)` compiled predicates from the top of `built`.
fn drain_subquery_filters(
    built: &mut Vec<CompiledComparePred>,
    inner_len: usize,
    residual_len: usize,
) -> Result<DrainedSubqueryFilters, CompareCompileError> {
    let total = inner_len + residual_len;
    if built.len() < total {
        return Err(CompareCompileError::UnboundedJoin);
    }
    let start = built.len() - total;
    let mut drained = built.drain(start..);
    let inner_local: Box<[CompiledComparePred]> = drained.by_ref().take(inner_len).collect();
    let residual: Box<[CompiledComparePred]> = drained.collect();
    Ok(DrainedSubqueryFilters {
        inner_local,
        residual,
    })
}

/// Push work frames to compile one `NotExists` or `Exists` subquery predicate.
fn enqueue_antijoin_frame<'a>(
    polarity: ExistencePolarity,
    relation: &str,
    predicate: &'a ComparePredicate,
    outer: usize,
    hoist: &mut ClauseHoist<'_>,
    work: &mut Vec<CompilePredFrame<'a>>,
) -> Result<(), CompareCompileError> {
    let part = partition_subquery_raw(predicate, outer)?;
    let rel_id = hoist.relations.intern(relation);
    let inner_len = part.inner_local.len();
    let residual_len = part.residual.len();
    let RawSubqueryPartition {
        inner_local,
        key_pairs,
        residual,
        correlated,
    } = part;
    work.push(CompilePredFrame::FinishAntijoin {
        polarity,
        relation: rel_id,
        inner_binding: Count(outer),
        key_pairs,
        correlated,
        inner_len,
        residual_len,
    });
    push_subquery_slices(&inner_local, &residual, outer + 1_usize, work);
    Ok(())
}

/// Push work frames to compile one `ComparePredicate::Count` subquery predicate.
fn enqueue_group_count_frame<'a>(
    cur: &'a ComparePredicate,
    outer: usize,
    hoist: &mut ClauseHoist<'_>,
    work: &mut Vec<CompilePredFrame<'a>>,
) -> Result<(), CompareCompileError> {
    let ComparePredicate::Count {
        relation,
        distinct,
        predicate,
        comparison,
        rhs,
    } = cur
    else {
        return Err(CompareCompileError::UnboundedJoin);
    };
    let part = partition_subquery_raw(predicate, outer)?;
    let rel_id = hoist.relations.intern(relation.as_ref());
    let inner_len = part.inner_local.len();
    let residual_len = part.residual.len();
    let RawSubqueryPartition {
        inner_local,
        key_pairs,
        residual,
        correlated,
    } = part;
    work.push(CompilePredFrame::FinishGroupCount {
        relation: rel_id,
        inner_binding: Count(outer),
        distinct: *distinct,
        key_pairs,
        correlated,
        comparison: *comparison,
        rhs: compile_expr(rhs)?,
        inner_len,
        residual_len,
    });
    push_subquery_slices(&inner_local, &residual, outer + 1_usize, work);
    Ok(())
}

/// Compile one `ComparePredicate` node on the iterative work stack.
fn step_compile_pred<'a>(
    cur: &'a ComparePredicate,
    outer: usize,
    hoist: &mut ClauseHoist<'_>,
    work: &mut Vec<CompilePredFrame<'a>>,
    built: &mut Vec<CompiledComparePred>,
) -> Result<(), CompareCompileError> {
    match cur {
        ComparePredicate::And(lhs, rhs) => {
            work.push(CompilePredFrame::CombineAnd);
            work.push(CompilePredFrame::Compile {
                pred: rhs,
                outer_bindings: outer,
            });
            work.push(CompilePredFrame::Compile {
                pred: lhs,
                outer_bindings: outer,
            });
        }
        ComparePredicate::Or(lhs, rhs) => {
            work.push(CompilePredFrame::CombineOr);
            work.push(CompilePredFrame::Compile {
                pred: rhs,
                outer_bindings: outer,
            });
            work.push(CompilePredFrame::Compile {
                pred: lhs,
                outer_bindings: outer,
            });
        }
        ComparePredicate::True => built.push(CompiledComparePred::True),
        ComparePredicate::Compare(comp) => {
            built.push(CompiledComparePred::Compare(compile_comparison(comp)?));
        }
        ComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => {
            let id = compile_cycle_spec(
                edge_relation.as_ref(),
                *src_column,
                *dst_column,
                from_expr,
                to_expr,
                hoist,
            )?;
            built.push(CompiledComparePred::Cycle(id));
        }
        ComparePredicate::NotExists {
            relation,
            predicate,
        } => enqueue_antijoin_frame(
            ExistencePolarity::Absent,
            relation.as_ref(),
            predicate,
            outer,
            hoist,
            work,
        )?,
        ComparePredicate::Exists {
            relation,
            predicate,
        } => enqueue_antijoin_frame(
            ExistencePolarity::Present,
            relation.as_ref(),
            predicate,
            outer,
            hoist,
            work,
        )?,
        ComparePredicate::Count { .. } => enqueue_group_count_frame(cur, outer, hoist, work)?,
    }
    Ok(())
}

/// Compile a general `ComparePredicate` iteratively into `CompiledComparePred`, hoisting every subquery & cycle.
pub(super) fn compile_pred(
    pred: &ComparePredicate,
    outer_bindings: usize,
    hoist: &mut ClauseHoist<'_>,
) -> Result<CompiledComparePred, CompareCompileError> {
    let mut work = vec![CompilePredFrame::Compile {
        pred,
        outer_bindings,
    }];
    let mut built: Vec<CompiledComparePred> = Vec::with_capacity(4);
    while let Some(frame) = work.pop() {
        match frame {
            CompilePredFrame::CombineAnd => {
                let (Some(rhs), Some(lhs)) = (built.pop(), built.pop()) else {
                    return Err(CompareCompileError::UnboundedJoin);
                };
                built.push(CompiledComparePred::And(Box::new(lhs), Box::new(rhs)));
            }
            CompilePredFrame::CombineOr => {
                let (Some(rhs), Some(lhs)) = (built.pop(), built.pop()) else {
                    return Err(CompareCompileError::UnboundedJoin);
                };
                built.push(CompiledComparePred::Or(Box::new(lhs), Box::new(rhs)));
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
                let filters = drain_subquery_filters(&mut built, inner_len, residual_len)?;
                let spec = CompiledAntijoin {
                    polarity,
                    relation,
                    inner_binding,
                    inner_local_filters: filters.inner_local,
                    key_pairs,
                    residual: filters.residual,
                    correlated,
                };
                built.push(CompiledComparePred::Subquery(
                    hoist.push_subquery(CompiledSubquery::Antijoin(spec)),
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
                let filters = drain_subquery_filters(&mut built, inner_len, residual_len)?;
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
                built.push(CompiledComparePred::Subquery(
                    hoist.push_subquery(CompiledSubquery::GroupCount(spec)),
                ));
            }
            CompilePredFrame::Compile {
                pred: cur,
                outer_bindings: outer,
            } => step_compile_pred(cur, outer, hoist, &mut work, &mut built)?,
        }
    }
    built.pop().ok_or(CompareCompileError::UnboundedJoin)
}

/// Outcome of extracting non-constant equi-join key pairs from one top-level conjunct.
pub(super) enum EquiExtract {
    /// Conjunct does not supply any non-constant equi-join key.
    None,
    /// Conjunct was completely consumed by `pairs`.
    Full(Vec<CompiledJoinKeyPair>),
    /// Tuple equality supplied some connecting `pairs` and must also remain as a residual filter.
    Partial(Vec<CompiledJoinKeyPair>),
}

/// Extract non-constant scalar equi-join key pairs connecting `joined` to `next_binding`.
pub(super) fn extract_equi_keys(
    pred: &ComparePredicate,
    joined: &BTreeSet<usize>,
    next_binding: usize,
) -> Result<EquiExtract, CompareCompileError> {
    let ComparePredicate::Compare(comp) = pred else {
        return Ok(EquiExtract::None);
    };
    if comp.comparison != Comparison::Equal {
        return Ok(EquiExtract::None);
    }
    if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
        (&comp.left, &comp.right)
    {
        if left_items.len() != right_items.len() {
            return Ok(EquiExtract::None);
        }
        let mut pairs = Vec::new();
        let mut all_matched = Flag::Raised;
        for (l_item, r_item) in left_items.iter().zip(right_items) {
            match match_scalar_equi_pair(l_item, r_item, joined, next_binding) {
                ScalarEquiDir::LeftProbeRightBuild => pairs.push(CompiledJoinKeyPair {
                    probe_expr: compile_expr(l_item)?,
                    build_expr: compile_expr(r_item)?,
                }),
                ScalarEquiDir::RightProbeLeftBuild => pairs.push(CompiledJoinKeyPair {
                    probe_expr: compile_expr(r_item)?,
                    build_expr: compile_expr(l_item)?,
                }),
                ScalarEquiDir::None => {
                    all_matched = Flag::Lowered;
                }
            }
        }
        if pairs.is_empty() {
            return Ok(EquiExtract::None);
        }
        return Ok(if all_matched == Flag::Raised {
            EquiExtract::Full(pairs)
        } else {
            EquiExtract::Partial(pairs)
        });
    }
    match match_scalar_equi_pair(&comp.left, &comp.right, joined, next_binding) {
        ScalarEquiDir::LeftProbeRightBuild => Ok(EquiExtract::Full(vec![CompiledJoinKeyPair {
            probe_expr: compile_expr(&comp.left)?,
            build_expr: compile_expr(&comp.right)?,
        }])),
        ScalarEquiDir::RightProbeLeftBuild => Ok(EquiExtract::Full(vec![CompiledJoinKeyPair {
            probe_expr: compile_expr(&comp.right)?,
            build_expr: compile_expr(&comp.left)?,
        }])),
        ScalarEquiDir::None => Ok(EquiExtract::None),
    }
}

/// Partitioned uncompiled subquery conjuncts ready for iterative compilation.
struct RawSubqueryPartition<'a> {
    /// Inner-only local predicate conjuncts.
    inner_local: Vec<&'a ComparePredicate>,
    /// Correlated equi-join key pairs.
    key_pairs: Box<[CompiledJoinKeyPair]>,
    /// Residual correlated predicate conjuncts checked within matching hash buckets.
    residual: Vec<&'a ComparePredicate>,
    /// Whether the subquery references any outer binding.
    correlated: Flag,
}

/// Partition a subquery's predicate against `inner_binding = outer_bindings` without recursion.
fn partition_subquery_raw(
    predicate: &ComparePredicate,
    outer_bindings: usize,
) -> Result<RawSubqueryPartition<'_>, CompareCompileError> {
    let mut conjuncts = Vec::new();
    flatten_conjuncts(predicate, &mut conjuncts);
    let inner_binding = outer_bindings;
    let outer_set: BTreeSet<usize> = (0_usize..outer_bindings).collect();
    let mut inner_local = Vec::new();
    let mut key_pairs = Vec::new();
    let mut residual = Vec::new();
    let mut references_outer = Flag::Lowered;

    let mut outer_refs = BTreeSet::new();
    for conj in conjuncts {
        outer_refs.clear();
        pred_bindings(conj, outer_bindings, &mut outer_refs);
        if outer_refs.is_empty() {
            inner_local.push(conj);
            continue;
        }
        references_outer = Flag::Raised;
        match extract_equi_keys(conj, &outer_set, inner_binding)? {
            EquiExtract::Full(pairs) => {
                key_pairs.extend(pairs);
            }
            EquiExtract::Partial(pairs) => {
                key_pairs.extend(pairs);
                residual.push(conj);
            }
            EquiExtract::None => {
                residual.push(conj);
            }
        }
    }

    if references_outer == Flag::Raised && key_pairs.is_empty() {
        return Err(CompareCompileError::UnboundedJoin);
    }

    Ok(RawSubqueryPartition {
        inner_local,
        key_pairs: key_pairs.into_boxed_slice(),
        residual,
        correlated: references_outer,
    })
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

/// Partition flattened top-level conjuncts into local filters, hoisted subqueries/cycles, and joins.
fn partition_clause_conjuncts<'a>(
    conjuncts: &[&'a ComparePredicate],
    binding_count: usize,
    hoist: &mut ClauseHoist<'_>,
) -> Result<ClauseParts<'a>, CompareCompileError> {
    let mut local_filters: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); binding_count];
    let mut top_subqueries = Vec::new();
    let mut top_cycles = Vec::new();
    let mut general = Vec::new();
    let mut refs = BTreeSet::new();
    for &conj in conjuncts {
        match conj {
            ComparePredicate::NotExists { .. }
            | ComparePredicate::Exists { .. }
            | ComparePredicate::Count { .. } => {
                let CompiledComparePred::Subquery(id) = compile_pred(conj, binding_count, hoist)?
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
                let id = compile_cycle_spec(
                    edge_relation.as_ref(),
                    *src_column,
                    *dst_column,
                    from_expr,
                    to_expr,
                    hoist,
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
    Ok(ClauseParts {
        local_filters,
        top_subqueries,
        top_cycles,
        general,
    })
}

/// Compile one `CompareClause` into a hash-indexed `CompiledCompareClause`.
fn compile_clause(
    rule: RuleOrdinal,
    clause: &CompareClause,
    relations: &mut RelationInterner,
) -> Result<CompiledCompareClause, CompareCompileError> {
    let binding_count = clause.bindings.len();
    if binding_count == 0_usize {
        return Err(CompareCompileError::EmptyBindings);
    }
    let anchor_binding = match clause.anchor {
        ryo_plan::compare_plan::types::CompareEmitAnchor::SpanColumn(col)
        | ryo_plan::compare_plan::types::CompareEmitAnchor::FileColumn(col) => {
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
    let mut hoist = ClauseHoist {
        relations,
        subqueries: Vec::new(),
        cycles: Vec::new(),
    };
    let mut conjuncts = Vec::new();
    flatten_conjuncts(&clause.predicate, &mut conjuncts);
    let mut parts = partition_clause_conjuncts(&conjuncts, binding_count, &mut hoist)?;
    let (mut join_steps, residual_predicates) = build_join_plan(
        clause,
        seed_idx,
        &parts.general,
        &mut parts.local_filters,
        &mut hoist,
    )?;
    let seed_local = parts
        .local_filters
        .get_mut(seed_idx)
        .map(std::mem::take)
        .unwrap_or_default();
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
            residuals: &residual_predicates,
            top_subqueries: &parts.top_subqueries,
            top_cycles: &parts.top_cycles,
            subqueries: &hoist.subqueries,
            cycles: &hoist.cycles,
        },
        &mut join_steps,
    );
    Ok(CompiledCompareClause {
        rule,
        binding_count: Count(binding_count),
        seed_binding: Count(seed_idx),
        seed_relation,
        seed_local_filters: seed_local.into_boxed_slice(),
        join_steps: join_steps.into_boxed_slice(),
        subqueries: hoist.subqueries.into_boxed_slice(),
        cycles: hoist.cycles.into_boxed_slice(),
        top_subqueries: parts.top_subqueries.into_boxed_slice(),
        top_cycles: parts.top_cycles.into_boxed_slice(),
        residual_predicates: residual_predicates.into_boxed_slice(),
        anchor: clause.anchor,
        fields: fields.into_boxed_slice(),
    })
}
