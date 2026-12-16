//! O(1) kind-presence prescreening and lazy rarest-kind anchor evaluation of [`TreePattern`] matchers.
use super::interface::{PatternFileServicePort, PrefixPatternEvalServicePort};
use super::types::{AnchorBudget, PatternState};
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixHitOffset, SpanEpochs};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, HopOp, MatcherPlan, PatternAxisSpec, PatternKindDispatch, PrefixMatcherId,
    PrefixReg, SyntaxPrefixProgram, TreePattern,
};
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_match::types::SeedLookup;
use crate::run::concepts::prefix_match::types::{
    AnchorChoice, AnchorSource, EvalOutcome, SeedStatus,
};
use crate::run::concepts::prefix_pattern_walk::interface::PrefixPatternWalkServicePort;
use crate::run::concepts::prefix_pattern_walk::types::{PatternEvalCtx, WalkOutcome};
use crate::run::types::PrefixPassInput;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{Element, FileColumns, FileSummary, KindBits, Presence};
use std::ops::ControlFlow;

/// Step index inside [`AnchorPlan::hops`].
#[derive(Clone, Copy)]
struct HopStep(usize);

/// Mutable state threaded through recursive `eval_hops` traversal.
struct HopExecState<'a> {
    /// Whether `rhs_text_kinds` / `rhs_text_fields` have already been validated for this matcher.
    rhs_validated: Presence,
    /// Pre-resolved `KindBits` for `rhs_text_kinds`.
    rhs_kind_codes: &'a [KindBits],
    /// Hit tuples shared with the active pattern.
    hit_positions: &'a mut Vec<Position>,
    /// Stack for nested descendants.
    desc_stack: &'a mut Vec<Position>,
    /// Span validation for each kind and extent.
    span_epochs: &'a mut SpanEpochs,
}

/// Record final matcher status (`Hits*`, `Empty*`, or `Fallback`) after running `scan_chosen_anchor`.
fn commit_pattern_outcome(
    states: &mut [MatcherFileState],
    hits: &mut Vec<Position>,
    mid: PrefixMatcherId,
    hit_start: Count,
    is_own: Presence,
    outcome: WalkOutcome,
) {
    let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    let start_pos = usize::from(hit_start);
    let empty_status = if is_own == Presence::Present {
        MatcherEvalStatus::EmptyOwn
    } else {
        MatcherEvalStatus::EmptyWhole
    };
    if outcome == WalkOutcome::Fallback {
        hits.truncate(start_pos);
        if let Some(slot) = states.get_mut(idx) {
            slot.status = MatcherEvalStatus::Fallback;
        }
        return;
    }
    let hit_end = hits.len();
    if let Some(slot) = states.get_mut(idx) {
        if hit_end == start_pos {
            slot.status = empty_status;
        } else if let (Ok(start), Ok(end)) = (u32::try_from(start_pos), u32::try_from(hit_end)) {
            slot.hit_start = PrefixHitOffset(start);
            slot.hit_end = PrefixHitOffset(end);
            slot.status = if is_own == Presence::Present {
                MatcherEvalStatus::HitsOwn
            } else {
                MatcherEvalStatus::HitsWhole
            };
        } else {
            hits.truncate(start_pos);
            slot.status = MatcherEvalStatus::Fallback;
        }
    }
}

/// Evaluates deferred pattern matches.
#[derive(Clone)]
pub(super) struct PrefixPatternEvalService<I, M, W> {
    /// Worker recorder.
    instruments: I,
    /// Syntax operations for this worker.
    pass: M,
    /// Traversal over active pattern extents.
    walk: W,
}
impl<I, M, W> PrefixPatternEvalService<I, M, W>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, pass: M, walk: W) -> Self {
        Self {
            instruments,
            pass,
            walk,
        }
    }
}

impl<I: Instruments, M: PrefixMatchServicePort, W: PrefixPatternWalkServicePort>
    PrefixPatternEvalServicePort for PrefixPatternEvalService<I, M, W>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type File<'a, 'file>
        = PatternFileService<'a, 'file, I, Self>
    where
        Self: 'a,
        'file: 'a;
}

/// One exclusive loan of the file's matcher outcomes, posting cache and traversal stack.
pub(super) struct PatternFileService<'a, 'file, I, A> {
    /// Recorder borrowed from this worker at binding time.
    instruments: &'a I,
    /// The worker supplying pattern matching and traversal.
    owner: &'a A,
    /// Matcher results owned by the current file.
    file: &'a mut PatternState<'file>,
}

impl<'a, 'file, I: Instruments, A: PrefixPatternEvalServicePort<Kit = I>>
    PatternFileService<'a, 'file, I, A>
{
    /// Bind the selected worker and the file for one pass or probe.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a A,
        file: &'a mut PatternState<'file>,
    ) -> Self {
        Self {
            instruments,
            owner,
            file,
        }
    }
}

impl<'a, 'file, I: Instruments, A: PrefixPatternEvalServicePort<Kit = I>>
    From<(&'a A, &'a mut PatternState<'file>)> for PatternFileService<'a, 'file, I, A>
{
    fn from((owner, file): (&'a A, &'a mut PatternState<'file>)) -> Self {
        Self::new(owner.observer(), owner, file)
    }
}

impl<I: Instruments, M: PrefixMatchServicePort, W: PrefixPatternWalkServicePort>
    PatternFileServicePort for PatternFileService<'_, '_, I, PrefixPatternEvalService<I, M, W>>
{
    fn eval_pending_matcher(
        self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: AnchorBudget,
    ) -> Result<(), OperatorFault> {
        let kit = self.instruments;
        let point = concat!(module_path!(), stringify!(::eval_pending_matcher)).into();
        let start = kit.enter(point);
        let scratch = self.file;
        let owner = self.owner;
        let previous = scratch.hit_positions.len();
        let result = (|| {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            let (Some(matcher), Some(&state)) =
                (program.matchers.get(idx), scratch.states.get(idx))
            else {
                return Ok(());
            };
            let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
                return Ok(());
            };
            let Some(extent) = pending_extent(input.tree, state.status) else {
                return Ok(());
            };
            let ctx = HopEvaluator::new(
                &owner.walk,
                PatternEvalCtx {
                    predicates: &program.predicates,
                    input,
                    is_own: extent.is_own,
                    limit: extent.limit,
                    has_embedded: extent.has_embedded,
                    file_epoch: scratch.file_epoch,
                },
            );
            let pat_dispatch = owner.walk.resolve_pattern_dispatch(
                program,
                input.kind_words,
                scratch.dispatch_cache,
            );
            let node_codes = |reg| owner.walk.pattern_node_codes(pat_dispatch, mid, reg);
            let up_codes = pattern_text_codes(pat_dispatch, mid, Presence::Absent);
            let rhs_codes = pattern_text_codes(pat_dispatch, mid, Presence::Present);
            // Each register contributes at most one count. Reuse it for the emptiness check.
            let postings = ctx.posting_counts(pattern, pat_dispatch, mid);
            let choice = owner.pass.select_rarest_anchor(
                pattern,
                scratch.states,
                ctx.frame.file_epoch,
                ctx.frame.is_own,
                &postings,
            )?;
            if matches!(budget, AnchorBudget::AtMost(limit) if usize::from(choice.count) > usize::from(limit))
            {
                return Ok(());
            }
            if ctx.validate_upstream(pattern, up_codes, scratch.span_epochs)
                == WalkOutcome::Fallback
            {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
            } else {
                let any_empty_reg = usize::from(choice.count) == 0
                    || ctx.empty_register(pattern, scratch.states, &postings) == Presence::Present;
                let outcome = if any_empty_reg {
                    WalkOutcome::Done
                } else {
                    let anchor_codes = node_codes(choice.plan.anchor);
                    let mut exec = HopExecState {
                        rhs_validated: Presence::Absent,
                        rhs_kind_codes: rhs_codes,
                        hit_positions: scratch.hit_positions,
                        desc_stack: scratch.desc_stack,
                        span_epochs: scratch.span_epochs,
                    };
                    ctx.scan_chosen_anchor(&mut exec, pattern, &choice, anchor_codes)
                };
                commit_pattern_outcome(
                    scratch.states,
                    scratch.hit_positions,
                    mid,
                    Count::from(previous),
                    ctx.frame.is_own,
                    outcome,
                );
            }
            Ok(())
        })();
        if result.is_err() {
            kit.outcome(point, stringify!(Failed).into());
        }
        let added = scratch.hit_positions.len().saturating_sub(previous);
        kit.leave(
            start,
            &[MeasurementCount {
                name: stringify!(positions_out).into(),
                value: u64::try_from(added).unwrap_or(u64::MAX).into(),
            }],
        );
        result
    }

    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers(
        self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        own_end: Position,
        has_embedded: Presence,
    ) {
        let scratch = self.file;
        if scratch.pattern_active.is_empty() {
            return;
        }
        let elem_limit = Position::from(
            u32::try_from(usize::from(FileSummary::from(input.tree).elements)).unwrap_or(u32::MAX),
        );
        {
            let frame = PatternEvalCtx {
                predicates: &program.predicates,
                input,
                is_own: Presence::Absent,
                limit: elem_limit,
                has_embedded,
                file_epoch: scratch.file_epoch,
            };
            let whole = frame;
            let own = PatternEvalCtx {
                is_own: Presence::Present,
                limit: own_end,
                ..frame
            };
            let pat_dispatch = self.owner.walk.resolve_pattern_dispatch(
                program,
                input.kind_words,
                scratch.dispatch_cache,
            );
            for &mid in scratch.pattern_active.iter() {
                let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
                let (Some(matcher), Some(&state)) =
                    (program.matchers.get(idx), scratch.states.get(idx))
                else {
                    continue;
                };
                let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
                    continue;
                };
                let (extent, empty_status) = match state.status {
                    MatcherEvalStatus::PendingOwn => (&own, MatcherEvalStatus::EmptyOwn),
                    MatcherEvalStatus::PendingWhole => (&whole, MatcherEvalStatus::EmptyWhole),
                    MatcherEvalStatus::Unevaluated
                    | MatcherEvalStatus::Fallback
                    | MatcherEvalStatus::EmptyOwn
                    | MatcherEvalStatus::EmptyWhole
                    | MatcherEvalStatus::HitsOwn
                    | MatcherEvalStatus::HitsWhole
                    | MatcherEvalStatus::MultiOwn
                    | MatcherEvalStatus::MultiWhole
                    | MatcherEvalStatus::AllKindsOwn
                    | MatcherEvalStatus::AllKindsWhole => continue,
                };
                if pattern.upstream_all_spans == Presence::Present {
                    if self
                        .owner
                        .walk
                        .validate_all_spans(extent, scratch.span_epochs)
                        == WalkOutcome::Fallback
                    {
                        if let Some(slot) = scratch.states.get_mut(idx) {
                            slot.status = MatcherEvalStatus::Fallback;
                        }
                        continue;
                    }
                } else if !pattern.upstream_text_kinds.is_empty()
                    || !pattern.upstream_text_fields.is_empty()
                {
                    continue;
                } else {
                    // No upstream span validation required before O(1) emptiness prescreening.
                }
                if self.owner.walk.pattern_proved_empty(
                    extent,
                    pattern,
                    mid,
                    pat_dispatch,
                    scratch.states,
                ) == Presence::Present
                    && let Some(slot) = scratch.states.get_mut(idx)
                {
                    slot.status = empty_status;
                }
            }
        }
        scratch.pattern_active.clear();
    }
}

/// Visibility bounds of one pending matcher.
struct MatcherExtent {
    /// Whether this matcher stops at the host boundary.
    is_own: Presence,
    /// Exclusive element limit for this matcher.
    limit: Position,
    /// Whether the file contains embedded elements.
    has_embedded: Presence,
}
/// Resolve the visibility limit for a pending matcher.
fn pending_extent(tree: &FileColumns, status: MatcherEvalStatus) -> Option<MatcherExtent> {
    let own_end = FileSummary::from(tree).own_end;
    let elem_limit = Position::from(
        u32::try_from(usize::from(FileSummary::from(tree).elements)).unwrap_or(u32::MAX),
    );
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(FileSummary::from(tree).elements)
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let (is_own, limit) = match status {
        MatcherEvalStatus::PendingOwn => (Presence::Present, own_end),
        MatcherEvalStatus::PendingWhole => (Presence::Absent, elem_limit),
        MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | MatcherEvalStatus::EmptyOwn
        | MatcherEvalStatus::EmptyWhole
        | MatcherEvalStatus::HitsOwn
        | MatcherEvalStatus::HitsWhole
        | MatcherEvalStatus::MultiOwn
        | MatcherEvalStatus::MultiWhole
        | MatcherEvalStatus::AllKindsOwn
        | MatcherEvalStatus::AllKindsWhole => return None,
    };
    Some(MatcherExtent {
        is_own,
        limit,
        has_embedded,
    })
}
/// Walks the selected anchor and expands its hops with worker-local syntax operations.
struct HopEvaluator<'a, W> {
    /// Worker that enumerates candidates within the selected extent.
    walker: &'a W,
    /// Limits and borrowed input for the matching file.
    frame: PatternEvalCtx<'a>,
}
impl<'a, W: PrefixPatternWalkServicePort> HopEvaluator<'a, W> {
    /// Bind hop expansion to the current cursor.
    pub(super) const fn new(walker: &'a W, frame: PatternEvalCtx<'a>) -> Self {
        Self { walker, frame }
    }

    /// Validate required text before skipping a pattern with empty input.
    fn validate_upstream(
        &self,
        pattern: &TreePattern,
        up_codes: &[KindBits],
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome {
        if pattern.upstream_all_spans == Presence::Present
            || !up_codes.is_empty()
            || !pattern.upstream_text_fields.is_empty()
        {
            self.walker.validate_text_buckets(
                &self.frame,
                up_codes,
                &pattern.upstream_text_fields,
                pattern.upstream_all_spans,
                epochs,
            )
        } else {
            WalkOutcome::Done
        }
    }

    /// An empty seed or required posting list rules out every tuple.
    fn empty_register(
        &self,
        pattern: &TreePattern,
        states: &[MatcherFileState],
        postings: &[Count],
    ) -> Presence {
        if pattern.nodes.iter().enumerate().any(|(reg_idx, node)| {
            matches!(
                SeedStatus::from(SeedLookup {
                    node,
                    states,
                    file_epoch: self.frame.file_epoch,
                    is_own: self.frame.is_own
                }),
                SeedStatus::Empty
            ) || (!node.required_kinds.is_empty()
                && postings
                    .get(reg_idx)
                    .is_some_and(|count| usize::from(*count) == 0))
        }) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Count visible postings once per register using the selected walker.
    fn posting_counts(
        &self,
        pattern: &TreePattern,
        dispatch: &PatternKindDispatch,
        mid: PrefixMatcherId,
    ) -> [Count; MAX_PATTERN_REGS] {
        let mut counts = [Count::from(0_usize); MAX_PATTERN_REGS];
        for (slot, count) in counts.iter_mut().take(pattern.nodes.len()).enumerate() {
            let Ok(reg) = u8::try_from(slot) else { break };
            let codes = self
                .walker
                .pattern_node_codes(dispatch, mid, PrefixReg(reg));
            *count = self.walker.count_codes_postings(&self.frame, codes);
        }
        counts
    }
    /// Run the selected anchor scan (`SeedSlice` or `KindCodes`) and expand hops for each matching root.
    fn scan_chosen_anchor(
        &self,
        state: &mut HopExecState<'_>,
        pattern: &TreePattern,
        choice: &AnchorChoice<'_>,
        anchor_codes: &[KindBits],
    ) -> WalkOutcome {
        let plan = choice.plan;
        let Some(anchor_node) = pattern.nodes.get(usize::from(plan.anchor.0)) else {
            return WalkOutcome::Fallback;
        };
        let mut regs = [Position::from(0_u32); MAX_PATTERN_REGS];
        match choice.source {
            AnchorSource::Empty => WalkOutcome::Done,
            AnchorSource::SeedSlice(seed_start, seed_end) => {
                let start = usize::try_from(seed_start.0).unwrap_or(0);
                let end = usize::try_from(seed_end.0).unwrap_or(0);
                for hit_idx in start..end {
                    let Some(&pos) = state.hit_positions.get(hit_idx) else {
                        break;
                    };
                    match self.walker.check(&self.frame, anchor_node, pos) {
                        EvalOutcome::Fallback => return WalkOutcome::Fallback,
                        EvalOutcome::NoMatch => {}
                        EvalOutcome::Match => {
                            if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                                *slot = pos;
                            }
                            if self.eval_hops(state, pattern, plan, HopStep(0), &mut regs)
                                == WalkOutcome::Fallback
                            {
                                return WalkOutcome::Fallback;
                            }
                        }
                    }
                }
                WalkOutcome::Done
            }
            AnchorSource::KindCodes => {
                for &kind in anchor_codes {
                    if self.walker.presence(&self.frame, kind) == Presence::Absent {
                        continue;
                    }
                    let slice = self
                        .walker
                        .visible_positions(&self.frame, &self.frame.input.tree[kind]);
                    for &pos in slice {
                        match self.walker.check(&self.frame, anchor_node, pos) {
                            EvalOutcome::Fallback => return WalkOutcome::Fallback,
                            EvalOutcome::NoMatch => {}
                            EvalOutcome::Match => {
                                if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                                    *slot = pos;
                                }
                                if self.eval_hops(state, pattern, plan, HopStep(0), &mut regs)
                                    == WalkOutcome::Fallback
                                {
                                    return WalkOutcome::Fallback;
                                }
                            }
                        }
                    }
                }
                WalkOutcome::Done
            }
        }
    }
    /// Recursively bind `plan.hops[step..]` into `regs` and push matched tuples into `hit_positions`.
    fn eval_hops(
        &self,
        state: &mut HopExecState<'_>,
        pattern: &TreePattern,
        plan: &AnchorPlan,
        step: HopStep,
        regs: &mut [Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        let Some(hop) = plan.hops.get(step.0) else {
            return self.emit_matched_tuple(state, pattern, regs);
        };
        let next_step = HopStep(step.0 + 1);
        match *hop {
            HopOp::ToParent { from, target } => {
                let Some(&child) = regs.get(usize::from(from.0)) else {
                    return WalkOutcome::Fallback;
                };
                if u32::from(child) == 0 || child >= self.frame.limit {
                    return WalkOutcome::Done;
                }
                let parent = Element::from((self.frame.input.tree, child)).parent;
                if parent == child || parent >= self.frame.limit {
                    return WalkOutcome::Done;
                }
                let Some(node_check) = pattern.nodes.get(usize::from(target.0)) else {
                    return WalkOutcome::Fallback;
                };
                match self.walker.check(&self.frame, node_check, parent) {
                    EvalOutcome::Fallback => WalkOutcome::Fallback,
                    EvalOutcome::NoMatch => WalkOutcome::Done,
                    EvalOutcome::Match => {
                        if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                            *slot = parent;
                        }
                        self.eval_hops(state, pattern, plan, next_step, regs)
                    }
                }
            }
            HopOp::VerifyParent { child, parent } => {
                let (Some(&child_pos), Some(&parent_pos)) = (
                    regs.get(usize::from(child.0)),
                    regs.get(usize::from(parent.0)),
                ) else {
                    return WalkOutcome::Fallback;
                };
                if u32::from(child_pos) != 0
                    && child_pos < self.frame.limit
                    && parent_pos < self.frame.limit
                    && parent_pos != child_pos
                    && Element::from((self.frame.input.tree, child_pos)).parent == parent_pos
                {
                    self.eval_hops(state, pattern, plan, next_step, regs)
                } else {
                    WalkOutcome::Done
                }
            }
            HopOp::ToChild { from, target } => {
                let Some(&parent) = regs.get(usize::from(from.0)) else {
                    return WalkOutcome::Fallback;
                };
                let Some(node_check) = pattern.nodes.get(usize::from(target.0)) else {
                    return WalkOutcome::Fallback;
                };
                let flow =
                    self.walker
                        .children(&self.frame, parent)
                        .try_for_each(|child| {
                            match self.walker.check(&self.frame, node_check, child) {
                                EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                                EvalOutcome::NoMatch => ControlFlow::Continue(()),
                                EvalOutcome::Match => {
                                    if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                                        *slot = child;
                                    }
                                    match self.eval_hops(state, pattern, plan, next_step, regs) {
                                        WalkOutcome::Fallback => {
                                            ControlFlow::Break(WalkOutcome::Fallback)
                                        }
                                        WalkOutcome::Done => ControlFlow::Continue(()),
                                    }
                                }
                            }
                        });
                match flow {
                    ControlFlow::Break(out) => out,
                    ControlFlow::Continue(()) => WalkOutcome::Done,
                }
            }
            axis_hop @ HopOp::Axis { .. } => {
                self.eval_axis_hop(state, pattern, plan, axis_hop, next_step, regs)
            }
        }
    }
    /// Evaluate a single `HopOp::Axis` hop and recurse into `next_step`.
    fn eval_axis_hop(
        &self,
        state: &mut HopExecState<'_>,
        pattern: &TreePattern,
        plan: &AnchorPlan,
        hop: HopOp,
        next_step: HopStep,
        regs: &mut [Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        let HopOp::Axis { from, target, axis } = hop else {
            return WalkOutcome::Fallback;
        };
        if self.ensure_rhs_validated(state, pattern) == WalkOutcome::Fallback {
            return WalkOutcome::Fallback;
        }
        let Some(axis_spec): Option<&PatternAxisSpec> = pattern.axes.get(usize::from(axis.0))
        else {
            return WalkOutcome::Fallback;
        };
        let Some(target_check) = pattern.nodes.get(usize::from(target.0)) else {
            return WalkOutcome::Fallback;
        };
        let Some(&start) = regs.get(usize::from(from.0)) else {
            return WalkOutcome::Fallback;
        };
        let mut local_stack = std::mem::take(state.desc_stack);
        let walk_out = self
            .walker
            .axis(
                &self.frame,
                start,
                axis_spec.direction,
                &axis_spec.domain,
                axis_spec.exists,
                &mut local_stack,
            )
            .try_for_each(|step| {
                let rel = step?;
                match self.walker.check(&self.frame, target_check, rel) {
                    EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                    EvalOutcome::NoMatch => ControlFlow::Continue(()),
                    EvalOutcome::Match => {
                        if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                            *slot = rel;
                        }
                        match self.eval_hops(state, pattern, plan, next_step, regs) {
                            WalkOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                            WalkOutcome::Done => ControlFlow::Continue(()),
                        }
                    }
                }
            });
        *state.desc_stack = local_stack;
        walk_out.break_value().unwrap_or(WalkOutcome::Done)
    }
    /// Evaluate guards, existential checks, and emit matched registers at the leaf of `eval_hops`.
    fn emit_matched_tuple(
        &self,
        state: &mut HopExecState<'_>,
        pattern: &TreePattern,
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        match self
            .walker
            .eval_guards(&self.frame, &pattern.guards, &pattern.child_counts, regs)
        {
            EvalOutcome::Fallback => return WalkOutcome::Fallback,
            EvalOutcome::NoMatch => return WalkOutcome::Done,
            EvalOutcome::Match => {}
        }
        if self.ensure_rhs_validated(state, pattern) == WalkOutcome::Fallback {
            return WalkOutcome::Fallback;
        }
        for check in &pattern.checks {
            let Some(&host_pos) = regs.get(usize::from(check.host.0)) else {
                return WalkOutcome::Fallback;
            };
            match self
                .walker
                .eval_existential_check(&self.frame, check, host_pos, state.desc_stack)
            {
                EvalOutcome::Fallback => return WalkOutcome::Fallback,
                EvalOutcome::NoMatch => return WalkOutcome::Done,
                EvalOutcome::Match => {}
            }
        }
        for &emit_reg in &pattern.emit_regs {
            if let Some(&pos) = regs.get(usize::from(emit_reg.0)) {
                state.hit_positions.push(pos);
            }
        }
        WalkOutcome::Done
    }
    /// Ensure RHS text buckets / full-span check have been validated once before running checks or axes.
    fn ensure_rhs_validated(
        &self,
        state: &mut HopExecState<'_>,
        pattern: &TreePattern,
    ) -> WalkOutcome {
        if state.rhs_validated == Presence::Present {
            return WalkOutcome::Done;
        }
        if pattern.rhs_all_spans == Presence::Present
            || !state.rhs_kind_codes.is_empty()
            || !pattern.rhs_text_fields.is_empty()
        {
            if self.walker.validate_text_buckets(
                &self.frame,
                state.rhs_kind_codes,
                &pattern.rhs_text_fields,
                pattern.rhs_all_spans,
                state.span_epochs,
            ) == WalkOutcome::Fallback
            {
                return WalkOutcome::Fallback;
            }
            state.rhs_validated = Presence::Present;
        }
        WalkOutcome::Done
    }
}

/// Borrow the pre-resolved `KindBits` slice for `upstream_text_kinds` (`Absent`) or
/// `rhs_text_kinds` (`Present`) of `mid` in `dispatch`.
#[inline]
fn pattern_text_codes(
    dispatch: &PatternKindDispatch,
    mid: PrefixMatcherId,
    is_rhs: Presence,
) -> &[KindBits] {
    let mid_idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    let Some(base) = dispatch.matcher_text_base.get(mid_idx) else {
        return &[];
    };
    if base.0 == u32::MAX {
        return &[];
    }
    let offset = usize::from(is_rhs == Presence::Present);
    let slot = usize::try_from(base.0)
        .unwrap_or(usize::MAX)
        .saturating_add(offset);
    let Some(&[start, end]) = dispatch.text_offsets.get(slot..slot + 2) else {
        return &[];
    };
    let (Ok(from), Ok(to)) = (usize::try_from(start.0), usize::try_from(end.0)) else {
        return &[];
    };
    dispatch.text_codes.get(from..to).unwrap_or_default()
}
