//! Compact post-structural condition evaluator, extents, policies, and comment directives.

use self::row_eval::{BoundLookup, RowStep, RowWorkBufs};
use self::stream::EvalStream;
use self::stream_aux::{ExcludeStream, ExtractStream};
use super::constants::POINT_EXCLUSIONS;
use super::interface::{
    EvalStreamServicePort as _, EvaluatorServicePort, EvaluatorSessionServicePort,
    ExcludeStreamServicePort as _, ExtractStreamServicePort as _,
};
use super::types::{EvalCtx, EvalReject, FactRow, FactView, OutState, PolicyCache, RecordAction};
use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::SlotAncCount;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup, DirectHit,
    DirectProgram, FileContext, SourceBytes,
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
mod stream;
mod stream_aux;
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
                    facts: FactView::Direct(&[]),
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
                let anns = prop_eval::collect_annotations(self.tree);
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

    /// Run all conditions and `or` groups of `clause` on one hit's slices, populating `bufs.rows` with survivors.
    fn expand_clause_rows<'a>(
        &self,
        clause: &'a CompiledClause,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
        bufs: &mut RowWorkBufs<'a, T::Node>,
    ) -> Result<(), WalkError> {
        bufs.seed_hit(bindings, anc_counts);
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
                let anns = prop_eval::collect_annotations(self.tree);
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
    type EvalStream<'s>
        = EvalStream<'s, 's, Pol, G, I, T>
    where
        Self: 's;

    type ExcludeStream<'s>
        = ExcludeStream<'s, 's, Pol, G, I, T>
    where
        Self: 's;

    type ExtractStream<'s>
        = ExtractStream<'s, 's, Pol, G, I, T>
    where
        Self: 's;

    fn begin_evaluate<'s>(
        &'s self,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::EvalStream<'s> {
        EvalStream::new(self, program, file, source)
    }

    fn begin_exclusions<'s>(
        &'s self,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::ExcludeStream<'s> {
        ExcludeStream::new(self, program, file, source)
    }

    fn begin_extract<'s>(
        &'s self,
        program: &'s DirectProgram,
        specs: &'s [CompiledExtractSpec],
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::ExtractStream<'s> {
        ExtractStream::new(self, program, specs, file, source)
    }

    fn evaluate(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &mut HitSlab<T::Node>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.begin_evaluate(program, file, source).finish(hits)
    }

    fn apply_exclusions(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &HitSlab<T::Node>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError> {
        self.begin_exclusions(program, file, source)
            .finish(hits, published)
    }

    fn extract(
        &self,
        program: &DirectProgram,
        specs: &[CompiledExtractSpec],
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &mut HitSlab<T::Node>,
    ) -> Result<Vec<ExtractedRow>, WalkError> {
        self.begin_extract(program, specs, file, source)
            .finish(hits)
    }
}
