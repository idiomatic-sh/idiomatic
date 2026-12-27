//! Compact post-structural condition evaluator, extents, policies, and comment directives.

use self::deferred::DrainSource;
use self::row_eval::{RowFileEnv, RowStep};
use super::constants::POINT_EXCLUSIONS;
use super::interface::{EvaluatorServicePort, EvaluatorSessionServicePort};
use super::types::{
    EvalCtx, EvalReject, EvalSpanKey, ExcludedKey, FactRow, HitKey, OutState, PolicyCache,
    RecordAction, WinKey,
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
use std::collections::BTreeMap;
use std::mem;

mod condition;
mod condition_eval;
mod deferred;
mod directives;
mod directives_index;
mod directives_parse;
mod directives_scan;
pub mod extent;
mod extract;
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

/// Reusable scratch buffers shared across hits within one file evaluation pass.
struct RowWorkBufs<N> {
    /// Active rows surviving the current condition step.
    rows: Vec<FactRow<N>>,
    /// Next-step staging buffer swapped with `rows`.
    next: Vec<FactRow<N>>,
    /// Stack of rows expanded by collection properties during one condition step.
    work: Vec<FactRow<N>>,
}

impl<N> RowWorkBufs<N> {
    /// Allocate empty reusable scratch buffers for one file evaluation pass.
    const fn empty() -> Self {
        Self {
            rows: Vec::new(),
            next: Vec::new(),
            work: Vec::new(),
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

    /// Evaluate the suppression policy for one candidate finding, preparing cached policy facts lazily.
    fn policy_disposition<N>(
        &self,
        req: &PolicyRequest,
        bindings: &[BoundSlot<N>],
        cand: DirectHit,
        src: SourceBytes<'_>,
        anns: &[ScopedAnnotation],
        cache: &mut PolicyCache<Pol::Facts>,
    ) -> Result<Disposition, WalkError> {
        let shared = match cache {
            PolicyCache::Ready(facts) => facts,
            PolicyCache::Empty => {
                let mut prep = Pol::Facts::default();
                self.policy.prepare(ByteSlice::from(src.0), anns, &mut prep);
                *cache = PolicyCache::Ready(prep);
                match cache {
                    PolicyCache::Ready(facts) => facts,
                    PolicyCache::Empty => return Err(WalkError::Library),
                }
            }
        };
        let span = match req.owner {
            PolicyScope::Binding(idx) => {
                let owner_slot = bindings
                    .iter()
                    .find(|bound| bound.slot == idx)
                    .ok_or(WalkError::Library)?;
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
            shared,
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
        out: &mut OutState<T::Node, Pol::Facts>,
    ) -> Result<(), WalkError> {
        if let RecordAction::CheckSuppress { req, cand } =
            extent::record_projected(clause, clause_id, bindings, source, out)
        {
            let anns = if matches!(out.policy_facts, PolicyCache::Empty) {
                row_eval::collect_annotations(self.tree)
            } else {
                Vec::new()
            };
            if self.owner.policy_disposition(
                req,
                bindings,
                cand.hit,
                source,
                &anns,
                &mut out.policy_facts,
            )? == Disposition::Publish
            {
                out.published.push(cand);
            }
        }
        Ok(())
    }

    /// Advance all rows in `bufs.rows` across one condition `cond`, collecting survivors in `bufs.rows`.
    fn step_condition_rows(
        &self,
        clause: &CompiledClause,
        cond: &CompiledCondition,
        env: &mut RowFileEnv<'_>,
        bufs: &mut RowWorkBufs<T::Node>,
    ) -> Result<(), WalkError> {
        bufs.next.clear();
        bufs.work.clear();
        bufs.work.extend(bufs.rows.drain(..).rev());
        while let Some(row) = bufs.work.pop() {
            match row_eval::step_row(
                self.tree,
                cond,
                &clause.anc_count_queries,
                row,
                env,
                &mut bufs.work,
            )? {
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
    fn expand_clause_rows(
        &self,
        clause: &CompiledClause,
        hit: StructuralHit<T::Node>,
        env: &mut RowFileEnv<'_>,
        bufs: &mut RowWorkBufs<T::Node>,
    ) -> Result<(), WalkError> {
        bufs.rows.clear();
        bufs.rows.push(FactRow {
            bindings: hit.bindings,
            facts: Vec::new(),
            anc_counts: hit.anc_counts,
        });
        for cond in &clause.conditions {
            if bufs.rows.is_empty() {
                break;
            }
            self.step_condition_rows(clause, cond, env, bufs)?;
        }
        row_eval::filter_or_groups(self.tree, clause, &mut bufs.rows, &mut bufs.next, env)
    }

    /// Record one surviving extraction row with canonical policy, exclusion, and directive tracking.
    fn record_extract_with_policy(
        &self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        row: FactRow<T::Node>,
        source: SourceBytes<'_>,
        state: &mut extract::ExtractOutState<T::Node, Pol::Facts>,
    ) -> Result<(), WalkError> {
        if let extract::ExtractRecordAction::CheckSuppress { req, cand } =
            extract::record_extract_candidate(clause, clause_id, row, source, state)
        {
            let anns = if matches!(state.policy_facts, PolicyCache::Empty) {
                row_eval::collect_annotations(self.tree)
            } else {
                Vec::new()
            };
            if self.owner.policy_disposition(
                req,
                &cand.row.bindings,
                cand.published.hit,
                source,
                &anns,
                &mut state.policy_facts,
            )? == Disposition::Publish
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
                let mut stream_clauses: BTreeMap<ClauseId, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let mut groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let mut scratch_facts = Vec::with_capacity(8);
                let mut bufs = RowWorkBufs::empty();
                for hit in hits {
                    let clause_id = hit.clause;
                    let clause = program
                        .body
                        .clauses
                        .get(clause_id.0)
                        .ok_or(WalkError::Library)?;
                    let mut env = RowFileEnv {
                        file,
                        source,
                        line_starts: &mut out.line_starts,
                    };
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if row_eval::eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                            &mut scratch_facts,
                            &mut env,
                        )? == Flag::Raised
                        {
                            self.record_with_policy(
                                clause,
                                clause_id,
                                &hit.bindings,
                                source,
                                &mut out,
                            )?;
                        }
                        continue;
                    }
                    self.expand_clause_rows(clause, hit, &mut env, &mut bufs)?;
                    deferred::route_expanded_rows(
                        clause,
                        clause_id,
                        &mut bufs.rows,
                        &mut stream_clauses,
                        &mut groups,
                        |row| {
                            self.record_with_policy(
                                clause,
                                clause_id,
                                &row.bindings,
                                source,
                                &mut out,
                            )
                        },
                    )?;
                }
                let mut line_starts = mem::take(&mut out.line_starts);
                deferred::drain_deferred_with(
                    self.tree,
                    program,
                    stream_clauses,
                    groups,
                    DrainSource { file, source },
                    &mut line_starts,
                    |clause, cid, row, starts| {
                        out.line_starts = mem::take(starts);
                        let res =
                            self.record_with_policy(clause, cid, &row.bindings, source, &mut out);
                        *starts = mem::take(&mut out.line_starts);
                        res
                    },
                )?;
                out.line_starts = line_starts;
                let comments = if out.governed.is_empty() && out.audits.is_empty() {
                    &[][..]
                } else {
                    self.tree.comments()
                };
                directives::finalize_hits(self.tree, program, source, comments, out)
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
                let mut scratch_facts = Vec::with_capacity(8);
                let mut bufs = RowWorkBufs::empty();
                for hit in hits {
                    let clause = program
                        .body
                        .clauses
                        .get(hit.clause.0)
                        .ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        let mut env = RowFileEnv {
                            file,
                            source,
                            line_starts: &mut out.line_starts,
                        };
                        if row_eval::eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                            &mut scratch_facts,
                            &mut env,
                        )? == Flag::Raised
                        {
                            extent::record_excluded(clause, &hit.bindings, source, &mut out);
                        }
                        continue;
                    }
                    let mut env = RowFileEnv {
                        file,
                        source,
                        line_starts: &mut out.line_starts,
                    };
                    self.expand_clause_rows(clause, hit, &mut env, &mut bufs)?;
                    row_eval::record_excluded_rows(clause, &mut bufs.rows, source, &mut out);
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
                let mut stream_clauses: BTreeMap<ClauseId, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let mut groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let mut scratch_facts = Vec::with_capacity(8);
                let mut bufs = RowWorkBufs::empty();
                for hit in hits {
                    let clause_id = hit.clause;
                    let clause = program
                        .body
                        .clauses
                        .get(clause_id.0)
                        .ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        let mut env = RowFileEnv {
                            file,
                            source,
                            line_starts: &mut state.line_starts,
                        };
                        if row_eval::eval_simple_clause(
                            self.tree,
                            clause,
                            &hit.bindings,
                            &hit.anc_counts,
                            &mut scratch_facts,
                            &mut env,
                        )? == Flag::Lowered
                        {
                            continue;
                        }
                        let row = FactRow {
                            bindings: hit.bindings,
                            facts: mem::take(&mut scratch_facts),
                            anc_counts: hit.anc_counts,
                        };
                        self.record_extract_with_policy(
                            clause, clause_id, row, source, &mut state,
                        )?;
                        continue;
                    }
                    let mut env = RowFileEnv {
                        file,
                        source,
                        line_starts: &mut state.line_starts,
                    };
                    self.expand_clause_rows(clause, hit, &mut env, &mut bufs)?;
                    deferred::route_expanded_rows(
                        clause,
                        clause_id,
                        &mut bufs.rows,
                        &mut stream_clauses,
                        &mut groups,
                        |row| {
                            self.record_extract_with_policy(
                                clause, clause_id, row, source, &mut state,
                            )
                        },
                    )?;
                }
                let mut line_starts = mem::take(&mut state.line_starts);
                deferred::drain_deferred_with(
                    self.tree,
                    program,
                    stream_clauses,
                    groups,
                    DrainSource { file, source },
                    &mut line_starts,
                    |clause, cid, row, starts| {
                        state.line_starts = mem::take(starts);
                        let res =
                            self.record_extract_with_policy(clause, cid, row, source, &mut state);
                        *starts = mem::take(&mut state.line_starts);
                        res
                    },
                )?;
                state.line_starts = line_starts;
                extract::finalize_and_project_extract(
                    self.tree, program, specs, file, source, state, out,
                )
            })
    }
}
