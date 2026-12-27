//! Compact post-structural condition evaluator, extents, policies, and comment directives.

use self::deferred::DeferredQueue;
use self::row_eval::{BoundLookup, RowStep, RowWorkBufs};
use super::constants::POINT_EXCLUSIONS;
use super::interface::{EvaluatorServicePort, EvaluatorSessionServicePort};
use super::types::{
    EvalCtx, EvalReject, EvalSpanKey, ExcludedKey, FactRow, HitKey, OutState, PolicyCache,
    RecordAction,
};
use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup, DirectHit,
    DirectProgram, FileContext, SourceBytes, StructuralHit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::{PolicyRequest, PolicyScope};
use ryo_table::table::types::Count;
use std::mem;
use std::rc::Rc;

mod condition;
mod condition_eval;
mod deferred;
mod directives;
mod directives_index;
mod directives_parse;
mod directives_scan;
pub mod extent;
mod extract;
mod prop_eval;
mod row_eval;
mod scalars;
mod window;
mod window_eval;
mod window_stream;

/// Granular evaluator measurement points.
enum EvaluatorPoint {
    /// Post-structural condition, window, extent, and policy evaluation.
    Evaluate,
    /// Post-structural Phase-2 exclusion evaluation on surviving emit hits.
    EvaluateExclusions,
}

impl From<EvaluatorPoint> for PointName {
    fn from(point: EvaluatorPoint) -> Self {
        match point {
            EvaluatorPoint::Evaluate => module_path!().into(),
            EvaluatorPoint::EvaluateExclusions => POINT_EXCLUSIONS.into(),
        }
    }
}

/// Service implementing `EvaluatorServicePort` with borrowed policy and flow reachability ports.
pub(super) struct EvaluatorService<'a, Pol, G, I> {
    /// Suppression policy service used for policy-gated clauses.
    policy: &'a Pol,
    /// Flow-graph reachability service used for `MatchValue::Path` conditions.
    reachability: G,
    /// Instrumentation handle for phase timing.
    instruments: I,
}

impl<'a, Pol, G, I> EvaluatorService<'a, Pol, G, I>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    /// Construct a new evaluator service borrowing `policy`.
    pub(super) const fn new(policy: &'a Pol, reachability: G, instruments: I) -> Self {
        Self {
            policy,
            reachability,
            instruments,
        }
    }

    /// Lazily prepare cached policy facts from `anns` when `cache` is still empty.
    fn prepare_policy_cache(
        &self,
        src: SourceBytes<'_>,
        anns: &[ScopedAnnotation],
        cache: &mut PolicyCache<Pol::Facts>,
    ) {
        let mut prep = Pol::Facts::default();
        self.policy.prepare(ByteSlice::from(src.0), anns, &mut prep);
        *cache = PolicyCache::Ready(prep);
    }

    /// Evaluate the suppression policy for one candidate finding against prepared `facts`.
    fn decide_policy<N>(
        &self,
        req: &PolicyRequest,
        bindings: &[BoundSlot<N>],
        cand: DirectHit,
        facts: &Pol::Facts,
    ) -> Result<Disposition, WalkError>
    where
        N: Copy,
    {
        let span = match req.owner {
            PolicyScope::Binding(idx) => {
                let BoundLookup::Found(owner_slot) = row_eval::find_bound(bindings, idx) else {
                    return Err(WalkError::Library);
                };
                ryo_language::ByteSpan {
                    start: owner_slot.start,
                    end: owner_slot.end,
                }
            }
            PolicyScope::Finding => ryo_language::ByteSpan {
                start: cand.start,
                end: cand.end,
            },
        };
        Ok(self.policy.decide(
            facts,
            SuppressionRequest {
                kind: req.kind,
                argument: req.argument.as_ref().into(),
                span,
            },
        ))
    }
}

/// Returns [`Flag::Raised`] if every file-level guard in `branch` succeeds under `ctx`.
fn file_branch_holds(branch: &[CompiledCondition], ctx: &EvalCtx<'_, ()>) -> Flag {
    for guard in branch {
        if condition::eval_file_cond(guard, ctx).is_err() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if at least one branch in `group` holds under `ctx`.
fn file_or_group_holds(group: &CompiledOrGroup, ctx: &EvalCtx<'_, ()>) -> Flag {
    for branch in &group.0 {
        if file_branch_holds(branch, ctx) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl<Pol, G, I> EvaluatorServicePort for EvaluatorService<'_, Pol, G, I>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = EvaluatorReader<'a, Self, T>
    where
        Self: 'a;

    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                let ctx = EvalCtx::<()> {
                    bindings: &[],
                    source: SourceBytes(&[]),
                    file,
                    line_starts: &[],
                    facts: &[],
                    ops: &[],
                    anc_counts: &[],
                    anc_count_queries: &[],
                    child_counts: &[],
                    window: Err(EvalReject::Undefined),
                };
                if file_branch_holds(guards, &ctx) == Flag::Lowered {
                    return Flag::Lowered;
                }
                for group in or_groups {
                    if file_or_group_holds(group, &ctx) == Flag::Lowered {
                        return Flag::Lowered;
                    }
                }
                Flag::Raised
            })
    }
}

/// Per-file bound evaluator reader borrowing the owning evaluator service and one live syntax tree.
pub(super) struct EvaluatorReader<'a, Owner, T> {
    /// Owning evaluator service holding policy, reachability, and instrumentation ports.
    owner: &'a Owner,
    /// Borrowed live syntax tree for the current file.
    tree: &'a T,
}

impl<'a, Owner, T> From<(&'a Owner, &'a T)> for EvaluatorReader<'a, Owner, T> {
    fn from((owner, tree): (&'a Owner, &'a T)) -> Self {
        Self { owner, tree }
    }
}

impl<Pol, G, I, T> EvaluatorReader<'_, EvaluatorService<'_, Pol, G, I>, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    /// Project `bindings` and publish the candidate finding if policy suppression allows it.
    fn record_with_policy(
        &self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        bindings: &[BoundSlot<T::Node>],
        source: SourceBytes<'_>,
        line_starts: &[Count],
        out: &mut OutState<T::Node, Pol::Facts>,
    ) -> Result<(), WalkError> {
        if let RecordAction::CheckSuppress { req, cand } =
            extent::record_projected(clause, clause_id, bindings, source, line_starts, out)
        {
            if matches!(out.policy_facts, PolicyCache::Empty) {
                let anns = row_eval::collect_annotations(self.tree);
                self.owner
                    .prepare_policy_cache(source, &anns, &mut out.policy_facts);
            }
            let PolicyCache::Ready(facts) = &out.policy_facts else {
                return Err(WalkError::Library);
            };
            if self.owner.decide_policy(req, bindings, cand.hit, facts)? == Disposition::Publish {
                out.published.push(cand);
            }
        }
        Ok(())
    }

    /// Advance all rows in `bufs.rows` across one condition `cond`, collecting survivors in `bufs.rows`.
    fn step_condition_rows<'a>(
        &self,
        clause: &'a CompiledClause,
        cond: &'a CompiledCondition,
        bufs: &mut RowWorkBufs<'a, T::Node>,
    ) -> Result<(), WalkError> {
        bufs.begin_condition_step();
        while let Some(row) = bufs.work.pop() {
            match bufs.step_row(self.tree, cond, &clause.anc_count_queries, row)? {
                RowStep::Done => {}
                RowStep::Keep(ready) => bufs.next.push(ready),
                RowStep::PathQuery {
                    row,
                    slot,
                    property,
                    entry_node,
                    val,
                    span,
                    query,
                } => {
                    let region = self.tree.flow_region(entry_node)?;
                    let spans =
                        self.owner
                            .reachability
                            .paths(&region.graph, region.entry, query, span)?;
                    scalars::push_path_rows(&row, slot, property, &val, spans, &mut bufs.next);
                }
            }
        }
        mem::swap(&mut bufs.rows, &mut bufs.next);
        Ok(())
    }

    /// Run all conditions and `or` groups of `clause` on `hit`, populating `bufs.rows` with survivors.
    fn expand_clause_rows<'a>(
        &self,
        clause: &'a CompiledClause,
        hit: StructuralHit<T::Node>,
        bufs: &mut RowWorkBufs<'a, T::Node>,
    ) -> Result<(), WalkError> {
        bufs.seed_hit(hit);
        for cond in &clause.conditions {
            if bufs.rows.is_empty() {
                break;
            }
            self.step_condition_rows(clause, cond, bufs)?;
        }
        for or_group in &clause.or_groups {
            if bufs.rows.is_empty() {
                break;
            }
            bufs.apply_or_group(self.tree, or_group, &clause.anc_count_queries)?;
        }
        Ok(())
    }

    /// Record one surviving extraction row with canonical policy, exclusion, and directive tracking.
    fn record_extract_with_policy(
        &self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        row: FactRow<T::Node>,
        source: SourceBytes<'_>,
        line_starts: &[Count],
        state: &mut extract::ExtractOutState<T::Node, Pol::Facts>,
    ) -> Result<(), WalkError> {
        if let extract::ExtractRecordAction::CheckSuppress { req, cand } =
            extract::record_extract_candidate(clause, clause_id, row, source, line_starts, state)
        {
            if matches!(state.policy_facts, PolicyCache::Empty) {
                let anns = row_eval::collect_annotations(self.tree);
                self.owner
                    .prepare_policy_cache(source, &anns, &mut state.policy_facts);
            }
            let PolicyCache::Ready(facts) = &state.policy_facts else {
                return Err(WalkError::Library);
            };
            if self
                .owner
                .decide_policy(req, &cand.row.bindings, cand.published.hit, facts)?
                == Disposition::Publish
            {
                state.accepted.push(cand);
            }
        }
        Ok(())
    }
}

impl<Pol, G, I, T> EvaluatorSessionServicePort<T::Node>
    for EvaluatorReader<'_, EvaluatorService<'_, Pol, G, I>, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        mut hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                window::sort_cfg_hits_first(&program.body.clauses, &mut hits);
                let mut out: OutState<T::Node, Pol::Facts> = extent::empty_out();
                let mut deferred = DeferredQueue::new();
                let mut bufs = RowWorkBufs::new(file, source);
                for hit in hits {
                    let clause_id = hit.clause;
                    let clause = program
                        .body
                        .clauses
                        .get(clause_id.0)
                        .ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if bufs.eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                        )? == Flag::Raised
                        {
                            let starts = bufs.ensure_lines_for_extent(clause.extent);
                            self.record_with_policy(
                                clause,
                                clause_id,
                                &hit.bindings,
                                source,
                                starts,
                                &mut out,
                            )?;
                        }
                        continue;
                    }
                    self.expand_clause_rows(clause, hit, &mut bufs)?;
                    if window::clause_has_file_stream(clause) == Flag::Lowered
                        && clause.has_window == Flag::Lowered
                    {
                        bufs.populate_lines_for_extent(clause.extent);
                    }
                    let line_starts = &bufs.line_starts;
                    deferred.route_rows(clause, clause_id, &mut bufs.rows, |row| {
                        self.record_with_policy(
                            clause,
                            clause_id,
                            &row.bindings,
                            source,
                            line_starts,
                            &mut out,
                        )
                    })?;
                }
                deferred.drain_with(
                    self.tree,
                    program,
                    &mut bufs,
                    |clause, cid, row, starts| {
                        self.record_with_policy(
                            clause,
                            cid,
                            &row.bindings,
                            source,
                            starts,
                            &mut out,
                        )
                    },
                )?;
                let comments = if out.governed.is_empty() && out.audits.is_empty() {
                    &[][..]
                } else {
                    self.tree.comments()
                };
                directives::finalize_hits(
                    self.tree,
                    program,
                    source,
                    comments,
                    &mut bufs.line_starts,
                    out,
                )
            })
    }

    fn apply_exclusions(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: Vec<StructuralHit<T::Node>>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                let mut out: OutState<T::Node, Pol::Facts> = extent::empty_out();
                let mut bufs = RowWorkBufs::new(file, source);
                for hit in hits {
                    let clause = program
                        .body
                        .clauses
                        .get(hit.clause.0)
                        .ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if bufs.eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                        )? == Flag::Raised
                        {
                            let starts = bufs.ensure_lines_for_extent(clause.extent);
                            extent::record_excluded(
                                clause,
                                &hit.bindings,
                                source,
                                starts,
                                &mut out,
                            );
                        }
                        continue;
                    }
                    self.expand_clause_rows(clause, hit, &mut bufs)?;
                    bufs.record_excluded_rows(clause, &mut out);
                }
                if !out.excluded.is_empty() {
                    published.retain(|hit| {
                        !out.excluded.contains(&ExcludedKey {
                            hit: HitKey {
                                rule: hit.rule,
                                id: hit.id,
                            },
                            span: EvalSpanKey {
                                start: hit.start,
                                end: hit.end,
                            },
                        })
                    });
                }
                Ok(())
            })
    }

    fn extract(
        &self,
        program: &DirectProgram,
        specs: &[CompiledExtractSpec],
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        mut hits: Vec<StructuralHit<T::Node>>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                window::sort_cfg_hits_first(&program.body.clauses, &mut hits);
                let mut state: extract::ExtractOutState<T::Node, Pol::Facts> =
                    extract::ExtractOutState::new();
                let mut deferred = DeferredQueue::new();
                let mut bufs = RowWorkBufs::new(file, source);
                for hit in hits {
                    let clause_id = hit.clause;
                    let clause = program
                        .body
                        .clauses
                        .get(clause_id.0)
                        .ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if bufs.eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                        )? == Flag::Lowered
                        {
                            continue;
                        }
                        let row = FactRow {
                            bindings: hit.bindings,
                            facts: mem::take(&mut bufs.facts),
                            anc_counts: Rc::from(hit.anc_counts),
                        };
                        let starts = bufs.ensure_lines_for_extent(clause.extent);
                        self.record_extract_with_policy(
                            clause, clause_id, row, source, starts, &mut state,
                        )?;
                        continue;
                    }
                    self.expand_clause_rows(clause, hit, &mut bufs)?;
                    if window::clause_has_file_stream(clause) == Flag::Lowered
                        && clause.has_window == Flag::Lowered
                    {
                        bufs.populate_lines_for_extent(clause.extent);
                    }
                    let line_starts = &bufs.line_starts;
                    deferred.route_rows(clause, clause_id, &mut bufs.rows, |row| {
                        self.record_extract_with_policy(
                            clause,
                            clause_id,
                            row,
                            source,
                            line_starts,
                            &mut state,
                        )
                    })?;
                }
                deferred.drain_with(
                    self.tree,
                    program,
                    &mut bufs,
                    |clause, cid, row, starts| {
                        self.record_extract_with_policy(
                            clause, cid, row, source, starts, &mut state,
                        )
                    },
                )?;
                state.finalize_and_project(
                    self.tree,
                    program,
                    extract::ExtractFinalizeInput {
                        specs,
                        file,
                        source,
                    },
                    bufs.line_starts,
                    out,
                )
            })
    }
}
