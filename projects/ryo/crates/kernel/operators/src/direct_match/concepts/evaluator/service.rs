//! Compact post-structural condition evaluator, extents, scoped attribute directives, and comments.

use self::lexical::LexicalEvalStream;
use self::row_eval::{BoundLookup, RowStep, RowWorkBufs};
use self::stream::EvalStream;
use self::stream_aux::{ExcludeStream, ExtractStream};
use super::constants::POINT_EXCLUSIONS;
use super::interface::{
    EvalStreamServicePort as _, EvaluatorServicePort, EvaluatorSessionServicePort,
    ExcludeStreamServicePort as _, ExtractStreamServicePort as _,
};
use super::types::{
    EvalCtx, EvalReject, FactRow, FactView, OutState, RecordAction, ScopedDirectivesCache,
};
use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::SlotAncCount;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup, DirectHit,
    DirectProgram, FileContext, SourceBytes,
};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, ScopedDirective,
};
use ryo_language::{ByteSpan, Flag};
use ryo_plan::pattern_plan::types::PolicyScope;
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
mod lexical;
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
    /// Per-file evaluator stream construction and initial scratch allocations.
    Begin,
    /// Post-structural condition, window, extent, and policy evaluation.
    Evaluate,
    /// Post-structural Phase-2 exclusion evaluation on surviving emit hits.
    EvaluateExclusions,
}

impl From<EvaluatorPoint> for PointName {
    fn from(point: EvaluatorPoint) -> Self {
        match point {
            EvaluatorPoint::Begin => super::constants::POINT_BEGIN.into(),
            EvaluatorPoint::Evaluate => module_path!().into(),
            EvaluatorPoint::EvaluateExclusions => POINT_EXCLUSIONS.into(),
        }
    }
}

/// Outcome of evaluating scoped attribute directives against a candidate finding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttributeDecision {
    /// Publish the finding.
    Publish,
    /// Suppress the finding.
    Suppress,
}

/// Innermost enclosing scoped directive matching one target category.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NearestDirective {
    /// No enclosing directive matched.
    Absent,
    /// Innermost enclosing matching directive with span width and effect.
    Found {
        /// Span width (`scope.end - scope.start`) of the enclosing directive.
        width: u32,
        /// Declared effect (`Suppress`, `Warn`, or `Deny`).
        effect: DirectiveEffect,
    },
}

/// Evaluate innermost-span scoped attribute directive precedence for `targets` covering `span`.
///
/// Ties on equal span width resolve to the last directive in source order, matching
/// `directives.iter().rev().min_by_key(|d| d.scope.end - d.scope.start)` semantics exactly.
fn decide_scoped_directives(
    directives: &[ScopedDirective],
    targets: &[Box<str>],
    span: ByteSpan,
) -> AttributeDecision {
    let mut nearest_specific = NearestDirective::Absent;
    let mut nearest_all_warnings = NearestDirective::Absent;
    for dir in directives.iter().rev() {
        if dir.scope.start > span.start || dir.scope.end < span.end {
            continue;
        }
        let width = dir.scope.end.0.saturating_sub(dir.scope.start.0);
        match &dir.target {
            DirectiveTarget::Named(name) => {
                if targets
                    .iter()
                    .any(|target| target.as_ref() == name.as_str())
                {
                    let is_inner = match nearest_specific {
                        NearestDirective::Absent => true,
                        NearestDirective::Found { width: prev, .. } => width < prev,
                    };
                    if is_inner {
                        nearest_specific = NearestDirective::Found {
                            width,
                            effect: dir.effect,
                        };
                    }
                }
            }
            DirectiveTarget::AllWarnings => {
                let is_inner = match nearest_all_warnings {
                    NearestDirective::Absent => true,
                    NearestDirective::Found { width: prev, .. } => width < prev,
                };
                if is_inner {
                    nearest_all_warnings = NearestDirective::Found {
                        width,
                        effect: dir.effect,
                    };
                }
            }
        }
    }
    match nearest_specific {
        NearestDirective::Found {
            effect: DirectiveEffect::Suppress,
            ..
        } => AttributeDecision::Suppress,
        NearestDirective::Found {
            effect: DirectiveEffect::Deny,
            ..
        } => AttributeDecision::Publish,
        NearestDirective::Absent
        | NearestDirective::Found {
            effect: DirectiveEffect::Warn,
            ..
        } => match nearest_all_warnings {
            NearestDirective::Found {
                effect: DirectiveEffect::Suppress,
                ..
            } => AttributeDecision::Suppress,
            NearestDirective::Absent
            | NearestDirective::Found {
                effect: DirectiveEffect::Warn | DirectiveEffect::Deny,
                ..
            } => AttributeDecision::Publish,
        },
    }
}

/// Resolve the scope byte span for a scoped attribute suppression check.
fn resolve_attribute_span<N>(
    owner: PolicyScope,
    bindings: &[BoundSlot<N>],
    cand: DirectHit,
) -> Result<ByteSpan, WalkError>
where
    N: Copy,
{
    match owner {
        PolicyScope::Binding(idx) => {
            let BoundLookup::Found(owner_slot) = row_eval::find_bound(bindings, idx) else {
                return Err(WalkError::Library);
            };
            Ok(ByteSpan {
                start: owner_slot.start,
                end: owner_slot.end,
            })
        }
        PolicyScope::Finding => Ok(ByteSpan {
            start: cand.start,
            end: cand.end,
        }),
    }
}

/// Service implementing `EvaluatorServicePort` with flow reachability and instrumentation ports.
pub(super) struct EvaluatorService<G, I> {
    /// Flow-graph reachability service used for `MatchValue::Path` conditions.
    reachability: G,
    /// Instrumentation handle for phase timing.
    instruments: I,
}

impl<G, I> EvaluatorService<G, I>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    /// Construct a new evaluator service bound to `reachability` and `instruments`.
    pub(super) const fn new(reachability: G, instruments: I) -> Self {
        Self {
            reachability,
            instruments,
        }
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

impl<G, I> EvaluatorServicePort for EvaluatorService<G, I>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = EvaluatorReader<'a, Self, T>
    where
        Self: 'a;

    type LexicalStream<'s, L: LexicalFileServicePort + 's>
        = LexicalEvalStream<'s, I, L>
    where
        Self: 's;

    fn begin_lexical_evaluate<'s, L>(
        &'s self,
        lexical: &'s L,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::LexicalStream<'s, L>
    where
        L: LexicalFileServicePort + 's,
    {
        LexicalEvalStream::new(&self.instruments, lexical, program, file, source)
    }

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
    /// Owning evaluator service holding reachability and instrumentation ports.
    owner: &'a Owner,
    /// Borrowed live syntax tree for the current file.
    tree: &'a T,
}

impl<'a, Owner, T> From<(&'a Owner, &'a T)> for EvaluatorReader<'a, Owner, T> {
    fn from((owner, tree): (&'a Owner, &'a T)) -> Self {
        Self { owner, tree }
    }
}

impl<G, I, T> EvaluatorReader<'_, EvaluatorService<G, I>, T>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    /// Lazily load scoped directives once per file into `cache` and return the cached slice.
    fn load_scoped_directives<'c>(
        &self,
        cache: &'c mut ScopedDirectivesCache,
    ) -> &'c [ScopedDirective] {
        if matches!(cache, ScopedDirectivesCache::Unloaded) {
            let mut dirs = Vec::new();
            self.tree.scoped_directives(&mut dirs);
            *cache = ScopedDirectivesCache::Loaded(dirs);
        }
        match cache {
            ScopedDirectivesCache::Loaded(dirs) => dirs,
            ScopedDirectivesCache::Unloaded => &[],
        }
    }

    /// Project `bindings` and publish the candidate finding if scoped attribute suppression allows it.
    fn record_with_policy(
        &self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        bindings: &[BoundSlot<T::Node>],
        source: SourceBytes<'_>,
        line_starts: &[Count],
        out: &mut OutState<T::Node>,
    ) -> Result<(), WalkError> {
        if let RecordAction::CheckSuppress {
            targets,
            owner,
            cand,
        } = extent::record_projected(clause, clause_id, bindings, source, line_starts, out)
        {
            let span = resolve_attribute_span(owner, bindings, cand.hit)?;
            let dirs = self.load_scoped_directives(&mut out.scoped_directives);
            if decide_scoped_directives(dirs, targets, span) == AttributeDecision::Publish {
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

    /// Record one surviving extraction row with canonical attribute, exclusion, and directive tracking.
    fn record_extract_with_policy(
        &self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        row: FactRow<T::Node>,
        source: SourceBytes<'_>,
        line_starts: &[Count],
        state: &mut extract::ExtractOutState<T::Node>,
    ) -> Result<(), WalkError> {
        if let extract::ExtractRecordAction::CheckSuppress {
            targets,
            owner,
            cand,
        } = extract::record_extract_candidate(clause, clause_id, row, source, line_starts, state)
        {
            let span = resolve_attribute_span(owner, &cand.row.bindings, cand.published.hit)?;
            let dirs = self.load_scoped_directives(&mut state.scoped_directives);
            if decide_scoped_directives(dirs, targets, span) == AttributeDecision::Publish {
                state.accepted.push(cand);
            }
        }
        Ok(())
    }
}

impl<G, I, T> EvaluatorSessionServicePort<T::Node>
    for EvaluatorReader<'_, EvaluatorService<G, I>, T>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    type EvalStream<'s>
        = EvalStream<'s, 's, G, I, T>
    where
        Self: 's;

    type ExcludeStream<'s>
        = ExcludeStream<'s, 's, G, I, T>
    where
        Self: 's;

    type ExtractStream<'s>
        = ExtractStream<'s, 's, G, I, T>
    where
        Self: 's;

    fn begin_evaluate<'s>(
        &'s self,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::EvalStream<'s> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::Begin.into(), || {
                EvalStream::new(self, program, file, source)
            })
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
        let mut streamed = Vec::new();
        let tail = self
            .begin_evaluate(program, file, source)
            .finish(hits, &mut streamed)?;
        if streamed.is_empty() {
            Ok(tail)
        } else {
            streamed.extend(tail);
            Ok(streamed)
        }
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
