//! O(1) kind-presence prescreening and lazy rarest-kind anchor evaluation of [`TreePattern`] matchers.

use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, HopOp, MatcherPlan, PatternAxisSpec, PatternKindDispatch, PrefixMatcherId,
    PrefixReg, SyntaxPrefixProgram, TreePattern,
};
use crate::run::concepts::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use crate::run::concepts::prefix_match::service::{EvalOutcome, eval_node_check};
use crate::run::concepts::prefix_pattern_walk::interface::PatternDispatch as _;
use crate::run::concepts::prefix_pattern_walk::service::{
    PatternEvalCtx, WalkOutcome, count_codes_postings, eval_existential_check, eval_guards,
    for_each_child, pattern_node_codes, pattern_text_codes, slice_for_extent, validate_all_spans,
    validate_text_buckets, walk_axis,
};
use crate::run::types::PrefixPassInput;
use ryo_table::{Count, Position};
use ryo_tree::{KindBits, Presence, TreeRead};
use std::ops::ControlFlow;

/// Maximum anchor posting-list count evaluated eagerly inside `StopsService::known` to kill rules early.
/// Larger anchors remain `Pending*` until demanded in `try_materialize`, avoiding wasted scans on dead rules.
pub(crate) const LAZY_STOP_ANCHOR_LIMIT: usize = 64;

/// Step index inside [`AnchorPlan::hops`].
#[derive(Clone, Copy)]
struct HopStep(usize);

/// Source of candidate positions for the chosen [`AnchorPlan`].
#[derive(Clone, Copy)]
enum AnchorSource {
    /// Anchor is statically or dynamically proved empty (0 candidates).
    Empty,
    /// Pre-filtered hit slice in `scratch.hit_positions[start..end]` from a fused `SingleNode` seed.
    SeedSlice(PrefixHitOffset, PrefixHitOffset),
    /// Direct CSR `tree.ids_of_kind` scan over the anchor's resolved `KindBits`.
    KindCodes,
}

/// Rarest anchor plan chosen for the open file alongside its candidate count and source.
struct AnchorChoice<'a> {
    /// Selected anchor plan.
    plan: &'a AnchorPlan,
    /// Candidate count for the selected anchor.
    count: Count,
    /// Where to read anchor candidate positions from.
    source: AnchorSource,
}

/// Observed state of an optional fused `SingleNode` seed matcher for the active extent.
#[derive(Clone, Copy)]
enum SeedStatus {
    /// Seed unavailable, unevaluated, mismatched extent, or fell back.
    Unavailable,
    /// Seed ran cleanly on the matching extent and produced zero hits.
    Empty,
    /// Seed ran cleanly on the matching extent with hits in `hit_positions[start..end]`.
    Hits(PrefixHitOffset, PrefixHitOffset),
}

/// Read the per-file status of an optional `SingleNode` seed matcher for `is_own`.
#[inline]
fn inspect_seed(
    seed: Option<PrefixMatcherId>,
    states: &[MatcherFileState],
    file_epoch: PrefixEpoch,
    is_own: Presence,
) -> SeedStatus {
    let Some(seed_mid) = seed else {
        return SeedStatus::Unavailable;
    };
    let Some(&st) = states.get(usize::try_from(seed_mid.0).unwrap_or(usize::MAX)) else {
        return SeedStatus::Unavailable;
    };
    if st.epoch != file_epoch {
        return SeedStatus::Unavailable;
    }
    match (st.status, is_own) {
        (MatcherEvalStatus::EmptyOwn, Presence::Present)
        | (MatcherEvalStatus::EmptyWhole, Presence::Absent) => SeedStatus::Empty,
        (MatcherEvalStatus::HitsOwn, Presence::Present)
        | (MatcherEvalStatus::HitsWhole, Presence::Absent) => {
            SeedStatus::Hits(st.hit_start, st.hit_end)
        }
        _ => SeedStatus::Unavailable,
    }
}

/// Mutable state threaded through recursive [`eval_hops`] traversal.
struct HopExecState<'a> {
    /// Whether `rhs_text_kinds` / `rhs_text_fields` have already been validated for this matcher.
    rhs_validated: Presence,
    /// Pre-resolved `KindBits` for `rhs_text_kinds`.
    rhs_kind_codes: &'a [KindBits],
    /// Worker scratch supplying `hit_positions`, `desc_stack`, and `spans_valid` caches.
    scratch: &'a mut PrefixScratch,
}

/// Ensure RHS text buckets / full-span check have been validated once before running checks or axes.
fn ensure_rhs_validated<T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &TreePattern,
    exec: &mut HopExecState<'_>,
) -> WalkOutcome
where
    T: TreeRead,
{
    if exec.rhs_validated == Presence::Present {
        return WalkOutcome::Done;
    }
    if pattern.rhs_all_spans == Presence::Present
        || !exec.rhs_kind_codes.is_empty()
        || !pattern.rhs_text_fields.is_empty()
    {
        if validate_text_buckets(
            ctx,
            exec.rhs_kind_codes,
            &pattern.rhs_text_fields,
            pattern.rhs_all_spans,
            exec.scratch,
        ) == WalkOutcome::Fallback
        {
            return WalkOutcome::Fallback;
        }
        exec.rhs_validated = Presence::Present;
    }
    WalkOutcome::Done
}

/// Evaluate guards, existential checks, and emit matched registers at the leaf of [`eval_hops`].
fn emit_matched_tuple<T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &TreePattern,
    regs: &[Position; MAX_PATTERN_REGS],
    exec: &mut HopExecState<'_>,
) -> WalkOutcome
where
    T: TreeRead,
{
    match eval_guards(ctx, &pattern.guards, &pattern.child_counts, regs) {
        EvalOutcome::Fallback => return WalkOutcome::Fallback,
        EvalOutcome::NoMatch => return WalkOutcome::Done,
        EvalOutcome::Match => {}
    }
    if ensure_rhs_validated(ctx, pattern, exec) == WalkOutcome::Fallback {
        return WalkOutcome::Fallback;
    }
    for check in &pattern.checks {
        let Some(&host_pos) = regs.get(usize::from(check.host.0)) else {
            return WalkOutcome::Fallback;
        };
        match eval_existential_check(ctx, check, host_pos, &mut exec.scratch.desc_stack) {
            EvalOutcome::Fallback => return WalkOutcome::Fallback,
            EvalOutcome::NoMatch => return WalkOutcome::Done,
            EvalOutcome::Match => {}
        }
    }
    for &emit_reg in &pattern.emit_regs {
        if let Some(&pos) = regs.get(usize::from(emit_reg.0)) {
            exec.scratch.hit_positions.push(pos);
        }
    }
    WalkOutcome::Done
}

/// Evaluate a single `HopOp::Axis` hop and recurse into `next_step`.
fn eval_axis_hop<T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &TreePattern,
    plan: &AnchorPlan,
    hop: HopOp,
    next_step: HopStep,
    regs: &mut [Position; MAX_PATTERN_REGS],
    exec: &mut HopExecState<'_>,
) -> WalkOutcome
where
    T: TreeRead,
{
    let HopOp::Axis { from, target, axis } = hop else {
        return WalkOutcome::Fallback;
    };
    if ensure_rhs_validated(ctx, pattern, exec) == WalkOutcome::Fallback {
        return WalkOutcome::Fallback;
    }
    let Some(axis_spec): Option<&PatternAxisSpec> = pattern.axes.get(usize::from(axis.0)) else {
        return WalkOutcome::Fallback;
    };
    let Some(target_check) = pattern.nodes.get(usize::from(target.0)) else {
        return WalkOutcome::Fallback;
    };
    let Some(&start) = regs.get(usize::from(from.0)) else {
        return WalkOutcome::Fallback;
    };
    let mut local_stack = std::mem::take(&mut exec.scratch.desc_stack);
    let walk_out = walk_axis(
        ctx,
        start,
        axis_spec.direction,
        &axis_spec.domain,
        axis_spec.exists,
        &mut local_stack,
        |rel| match eval_node_check(target_check, ctx.predicates, ctx.input, rel) {
            EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
            EvalOutcome::NoMatch => ControlFlow::Continue(()),
            EvalOutcome::Match => {
                if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                    *slot = rel;
                }
                match eval_hops(ctx, pattern, plan, next_step, regs, exec) {
                    WalkOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                    WalkOutcome::Done => ControlFlow::Continue(()),
                }
            }
        },
    );
    exec.scratch.desc_stack = local_stack;
    walk_out
}

/// Recursively bind `plan.hops[step..]` into `regs` and push matched tuples into `hit_positions`.
fn eval_hops<T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &TreePattern,
    plan: &AnchorPlan,
    step: HopStep,
    regs: &mut [Position; MAX_PATTERN_REGS],
    exec: &mut HopExecState<'_>,
) -> WalkOutcome
where
    T: TreeRead,
{
    let Some(hop) = plan.hops.get(step.0) else {
        return emit_matched_tuple(ctx, pattern, regs, exec);
    };
    let next_step = HopStep(step.0 + 1);
    match *hop {
        HopOp::ToParent { from, target } => {
            let Some(&child) = regs.get(usize::from(from.0)) else {
                return WalkOutcome::Fallback;
            };
            if u32::from(child) == 0 || child >= ctx.limit {
                return WalkOutcome::Done;
            }
            let parent = ctx.input.tree.parent_of(child);
            if parent == child || parent >= ctx.limit {
                return WalkOutcome::Done;
            }
            let Some(node_check) = pattern.nodes.get(usize::from(target.0)) else {
                return WalkOutcome::Fallback;
            };
            match eval_node_check(node_check, ctx.predicates, ctx.input, parent) {
                EvalOutcome::Fallback => WalkOutcome::Fallback,
                EvalOutcome::NoMatch => WalkOutcome::Done,
                EvalOutcome::Match => {
                    if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                        *slot = parent;
                    }
                    eval_hops(ctx, pattern, plan, next_step, regs, exec)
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
                && child_pos < ctx.limit
                && parent_pos < ctx.limit
                && parent_pos != child_pos
                && ctx.input.tree.parent_of(child_pos) == parent_pos
            {
                eval_hops(ctx, pattern, plan, next_step, regs, exec)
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
            let flow = for_each_child(ctx, parent, |child| {
                match eval_node_check(node_check, ctx.predicates, ctx.input, child) {
                    EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                    EvalOutcome::NoMatch => ControlFlow::Continue(()),
                    EvalOutcome::Match => {
                        if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                            *slot = child;
                        }
                        match eval_hops(ctx, pattern, plan, next_step, regs, exec) {
                            WalkOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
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
            eval_axis_hop(ctx, pattern, plan, axis_hop, next_step, regs, exec)
        }
    }
}

/// Select the rarest anchor plan for `pattern` in `ctx`, preferring fused `SingleNode` seed hits.
fn select_rarest_anchor<'a, T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &'a TreePattern,
    dispatch: &PatternKindDispatch,
    mid: PrefixMatcherId,
    states: &[MatcherFileState],
) -> Option<AnchorChoice<'a>>
where
    T: TreeRead,
{
    let mut best: Option<AnchorChoice<'a>> = None;
    for plan in &pattern.anchors {
        let node = pattern.nodes.get(usize::from(plan.anchor.0))?;
        let (count, source) = match inspect_seed(node.seed, states, ctx.file_epoch, ctx.is_own) {
            SeedStatus::Empty => {
                return Some(AnchorChoice {
                    plan,
                    count: Count::from(0_usize),
                    source: AnchorSource::Empty,
                });
            }
            SeedStatus::Hits(start, end) => {
                let len = usize::try_from(end.0.saturating_sub(start.0)).unwrap_or(usize::MAX);
                (Count::from(len), AnchorSource::SeedSlice(start, end))
            }
            SeedStatus::Unavailable => (
                count_codes_postings(ctx, pattern_node_codes(dispatch, mid, plan.anchor)),
                AnchorSource::KindCodes,
            ),
        };
        if usize::from(count) == 0 {
            return Some(AnchorChoice {
                plan,
                count: Count::from(0_usize),
                source: AnchorSource::Empty,
            });
        }
        match &best {
            None => {
                best = Some(AnchorChoice {
                    plan,
                    count,
                    source,
                });
            }
            Some(prev)
                if (usize::from(count), plan.branch_weight)
                    < (usize::from(prev.count), prev.plan.branch_weight) =>
            {
                best = Some(AnchorChoice {
                    plan,
                    count,
                    source,
                });
            }
            Some(_) => {}
        }
    }
    best
}

/// Run the selected anchor scan (`SeedSlice` or `KindCodes`) and expand hops for each matching root.
fn scan_chosen_anchor<T>(
    ctx: &PatternEvalCtx<'_, T>,
    pattern: &TreePattern,
    choice: &AnchorChoice<'_>,
    anchor_codes: &[KindBits],
    exec: &mut HopExecState<'_>,
) -> WalkOutcome
where
    T: TreeRead,
{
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
                let Some(&pos) = exec.scratch.hit_positions.get(hit_idx) else {
                    break;
                };
                match eval_node_check(anchor_node, ctx.predicates, ctx.input, pos) {
                    EvalOutcome::Fallback => return WalkOutcome::Fallback,
                    EvalOutcome::NoMatch => {}
                    EvalOutcome::Match => {
                        if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                            *slot = pos;
                        }
                        if eval_hops(ctx, pattern, plan, HopStep(0), &mut regs, exec)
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
            let present = ctx.input.tree.kinds_present();
            for &kind in anchor_codes {
                if ryo_tree::tree_read::service::presence_of(present, kind) == Presence::Absent {
                    continue;
                }
                let slice = slice_for_extent(
                    ctx.input.tree.ids_of_kind(kind),
                    ctx.is_own,
                    ctx.limit,
                    ctx.has_embedded,
                );
                for &pos in slice {
                    match eval_node_check(anchor_node, ctx.predicates, ctx.input, pos) {
                        EvalOutcome::Fallback => return WalkOutcome::Fallback,
                        EvalOutcome::NoMatch => {}
                        EvalOutcome::Match => {
                            if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                                *slot = pos;
                            }
                            if eval_hops(ctx, pattern, plan, HopStep(0), &mut regs, exec)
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

/// Record final matcher status (`Hits*`, `Empty*`, or `Fallback`) after running [`scan_chosen_anchor`].
fn commit_pattern_outcome(
    scratch: &mut PrefixScratch,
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
        scratch.hit_positions.truncate(start_pos);
        if let Some(slot) = scratch.states.get_mut(idx) {
            slot.status = MatcherEvalStatus::Fallback;
        }
        return;
    }
    let hit_end = scratch.hit_positions.len();
    if let Some(slot) = scratch.states.get_mut(idx) {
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
            scratch.hit_positions.truncate(start_pos);
            slot.status = MatcherEvalStatus::Fallback;
        }
    }
}

/// Check whether any register of `pattern` is proved empty by an empty `seed` or absent kind.
fn pattern_proved_empty<T>(
    pattern: &TreePattern,
    mid: PrefixMatcherId,
    pat_dispatch: &PatternKindDispatch,
    ctx: &PatternEvalCtx<'_, T>,
    states: &[MatcherFileState],
) -> Presence
where
    T: TreeRead,
{
    let present = ctx.input.tree.kinds_present();
    for (reg_idx, node) in pattern.nodes.iter().enumerate() {
        match inspect_seed(node.seed, states, ctx.file_epoch, ctx.is_own) {
            SeedStatus::Empty => return Presence::Present,
            SeedStatus::Hits(..) => continue,
            SeedStatus::Unavailable => {}
        }
        if node.required_kinds.is_empty() {
            continue;
        }
        let Ok(raw) = u8::try_from(reg_idx) else {
            continue;
        };
        let reg_codes = pattern_node_codes(pat_dispatch, mid, PrefixReg(raw));
        let any_present = reg_codes.iter().any(|&kind| {
            ryo_tree::tree_read::service::presence_of(present, kind) == Presence::Present
                && (ctx.has_embedded == Presence::Absent
                    || ctx.is_own == Presence::Absent
                    || !slice_for_extent(
                        ctx.input.tree.ids_of_kind(kind),
                        ctx.is_own,
                        ctx.limit,
                        ctx.has_embedded,
                    )
                    .is_empty())
        });
        if !any_present {
            return Presence::Present;
        }
    }
    Presence::Absent
}

/// Resolve the visibility limit for the pending extent, declining already settled matchers.
fn pending_context<'a, T>(
    program: &'a SyntaxPrefixProgram,
    input: &'a PrefixPassInput<'a, T>,
    status: MatcherEvalStatus,
    file_epoch: PrefixEpoch,
) -> Option<PatternEvalCtx<'a, T>>
where
    T: TreeRead,
{
    let own_end = input.tree.own_end();
    let elem_limit =
        Position::from(u32::try_from(usize::from(input.tree.element_count())).unwrap_or(u32::MAX));
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(input.tree.element_count())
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
    Some(PatternEvalCtx {
        predicates: &program.predicates,
        input,
        is_own,
        limit,
        has_embedded,
        file_epoch,
    })
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::PatternEvaluation for Owner
{
    fn eval_pending_matcher<T>(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_, T>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead,
    {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::eval_pending_matcher)).into();
        let start = kit.enter(point);
        let previous = scratch.hit_positions.len();
        self.evaluate_pattern(program, mid, input, max_anchor_count, scratch);
        let added = scratch.hit_positions.len().saturating_sub(previous);
        kit.leave(
            start,
            &[instrumentation::MeasurementCount {
                name: stringify!(positions_out).into(),
                value: u64::try_from(added).unwrap_or(u64::MAX).into(),
            }],
        );
    }

    /// Evaluate one pending [`TreePattern`] matcher on demand (optionally bounded by `max_anchor_count`
    /// when invoked speculatively from `StopsService::known`).
    fn evaluate_pattern<T>(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_, T>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead,
    {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), scratch.states.get(idx))
        else {
            return;
        };
        let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
            return;
        };
        let Some(ctx) = pending_context(program, input, state.status, scratch.file_epoch) else {
            return;
        };
        let mut dispatch_cache = std::mem::take(&mut scratch.dispatch_cache);
        {
            let pat_dispatch =
                self.resolve_pattern_dispatch(program, input.kind_words, &mut dispatch_cache);
            let up_codes = pattern_text_codes(pat_dispatch, mid, Presence::Absent);
            let rhs_codes = pattern_text_codes(pat_dispatch, mid, Presence::Present);
            if let Some(choice) =
                select_rarest_anchor(&ctx, pattern, pat_dispatch, mid, &scratch.states)
                && max_anchor_count
                    .is_none_or(|budget| usize::from(choice.count) <= usize::from(budget))
            {
                if (pattern.upstream_all_spans == Presence::Present
                    || !up_codes.is_empty()
                    || !pattern.upstream_text_fields.is_empty())
                    && validate_text_buckets(
                        &ctx,
                        up_codes,
                        &pattern.upstream_text_fields,
                        pattern.upstream_all_spans,
                        scratch,
                    ) == WalkOutcome::Fallback
                {
                    if let Some(slot) = scratch.states.get_mut(idx) {
                        slot.status = MatcherEvalStatus::Fallback;
                    }
                } else {
                    let any_empty_reg = usize::from(choice.count) == 0
                        || pattern.nodes.iter().enumerate().any(|(reg_idx, node)| {
                            matches!(
                                inspect_seed(
                                    node.seed,
                                    &scratch.states,
                                    ctx.file_epoch,
                                    ctx.is_own
                                ),
                                SeedStatus::Empty
                            ) || (!node.required_kinds.is_empty()
                                && u8::try_from(reg_idx).is_ok_and(|raw| {
                                    usize::from(count_codes_postings(
                                        &ctx,
                                        pattern_node_codes(pat_dispatch, mid, PrefixReg(raw)),
                                    )) == 0
                                }))
                        });
                    let hit_start = scratch.hit_positions.len();
                    let outcome = if any_empty_reg {
                        WalkOutcome::Done
                    } else {
                        let anchor_codes =
                            pattern_node_codes(pat_dispatch, mid, choice.plan.anchor);
                        let mut exec = HopExecState {
                            rhs_validated: Presence::Absent,
                            rhs_kind_codes: rhs_codes,
                            scratch,
                        };
                        scan_chosen_anchor(&ctx, pattern, &choice, anchor_codes, &mut exec)
                    };
                    commit_pattern_outcome(
                        scratch,
                        mid,
                        Count::from(hit_start),
                        ctx.is_own,
                        outcome,
                    );
                }
            }
        }
        scratch.dispatch_cache = dispatch_cache;
    }

    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers<T>(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_, T>,
        own_end: Position,
        has_embedded: Presence,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead,
    {
        if scratch.pattern_active.is_empty() {
            return;
        }
        let elem_limit = Position::from(
            u32::try_from(usize::from(input.tree.element_count())).unwrap_or(u32::MAX),
        );
        let active = std::mem::take(&mut scratch.pattern_active);
        let mut dispatch_cache = std::mem::take(&mut scratch.dispatch_cache);
        {
            let pat_dispatch =
                self.resolve_pattern_dispatch(program, input.kind_words, &mut dispatch_cache);
            for &mid in &active {
                let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
                let (Some(matcher), Some(&state)) =
                    (program.matchers.get(idx), scratch.states.get(idx))
                else {
                    continue;
                };
                let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
                    continue;
                };
                let (is_own, limit, empty_status) = match state.status {
                    MatcherEvalStatus::PendingOwn => {
                        (Presence::Present, own_end, MatcherEvalStatus::EmptyOwn)
                    }
                    MatcherEvalStatus::PendingWhole => {
                        (Presence::Absent, elem_limit, MatcherEvalStatus::EmptyWhole)
                    }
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
                let ctx = PatternEvalCtx {
                    predicates: &program.predicates,
                    input,
                    is_own,
                    limit,
                    has_embedded,
                    file_epoch: scratch.file_epoch,
                };
                if pattern.upstream_all_spans == Presence::Present {
                    if validate_all_spans(&ctx, scratch) == WalkOutcome::Fallback {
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
                if pattern_proved_empty(pattern, mid, pat_dispatch, &ctx, &scratch.states)
                    == Presence::Present
                    && let Some(slot) = scratch.states.get_mut(idx)
                {
                    slot.status = empty_status;
                }
            }
        }
        scratch.dispatch_cache = dispatch_cache;
        scratch.pattern_active = active;
        scratch.pattern_active.clear();
    }
}
