//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.

use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, BytePredicate, CheckPolarity, ChildCountSpec, ExistentialCheck, NodeCheck,
    PatternChildOrdinal, PatternGuard, PatternKindDispatch, PrefixMatcherId, PrefixReg, ProbeStep,
    SyntaxPrefixProgram,
};
use crate::prepare::concepts::prefix_anchors::service::{
    build_kind_dispatch, build_pattern_dispatch,
};
use crate::prepare::concepts::prefix_fields::service::field_is_always;
use crate::run::concepts::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::run::concepts::prefix_match::service::{
    EvalOutcome, GuardEvalCtx, eval_field_condition, eval_node_check, eval_ordinal_cmp,
    eval_pattern_guards, resolve_text,
};
use crate::run::types::TextCarriage;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};
use std::ops::ControlFlow;

/// Signal returned from recursive pattern/probe traversal when an invalid span forces fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WalkOutcome {
    /// Traversal completed normally without encountering any out-of-bounds spans.
    Done,
    /// Out-of-bounds span or overflow encountered; delegate this matcher to `RunService`.
    Fallback,
}

/// Result of testing whether a witness exists for an [`ExistentialCheck`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeOutcome {
    /// At least one witness satisfied the probe chain.
    Found,
    /// Zero witnesses satisfied the probe chain.
    NotFound,
    /// Invalid span encountered during probing; delegate matcher to `RunService`.
    Fallback,
}

/// Per-file immutable context shared across recursive pattern hops.
pub(crate) struct PatternEvalCtx<'a, T> {
    /// Deduplicated byte predicates from the compiled prefix program.
    pub predicates: &'a [BytePredicate],
    /// Per-file syntax tree, raw UTF-8 source, kind/field vocabularies, and text carriage flags.
    pub input: &'a crate::run::concepts::prefix::service::Scan<'a, T>,
    /// Active extent scope (`Present` = `Own`, `Absent` = `Whole`).
    pub is_own: Presence,
    /// Exclusive upper bound on admitted element `Position`s (`own_end` or `element_count`).
    pub limit: Position,
    /// Whether the tree contains embedded segments past `own_end`.
    pub has_embedded: Presence,
    /// Active file epoch for `spans_valid` / `spans_invalid` caching.
    pub file_epoch: PrefixEpoch,
}

/// Slice sorted tree positions to the visible extent (`Own` vs `Whole`).
#[inline]
pub(crate) fn slice_for_extent(
    slice: &[Position],
    is_own: Presence,
    limit: Position,
    has_embedded: Presence,
) -> &[Position] {
    if has_embedded == Presence::Absent || is_own == Presence::Absent {
        return slice;
    }
    let end = slice.partition_point(|pos| *pos < limit);
    slice.get(..end).unwrap_or(slice)
}

/// Iterate every visible direct `TreeForm::Edges` child of `parent` under `(is_own, limit)`.
pub(crate) fn for_each_child<T>(
    ctx: &PatternEvalCtx<'_, T>,
    parent: Position,
    mut visit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
) -> ControlFlow<WalkOutcome>
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let tree = ctx.input.file.tree;
    if ctx.has_embedded == Presence::Present && ctx.is_own == Presence::Absent {
        for child in ctx.input.reader.child_rows(tree, parent) {
            if u32::from(child) != 0 && child < ctx.limit {
                visit(child)?;
            }
        }
    } else {
        for &child in ryo_tree::tree_read::types::Element::from((tree, parent)).children {
            if u32::from(child) != 0
                && child < ctx.limit
                && child != parent
                && ryo_tree::tree_read::types::Element::from((tree, child)).parent == parent
            {
                visit(child)?;
            }
        }
    }
    ControlFlow::Continue(())
}

/// Exact sibling helper matching `kernels::concepts::axis::service::sibling`.
fn step_adjacent_sibling<T>(
    ctx: &PatternEvalCtx<'_, T>,
    start: Position,
    direction: AxisPatternDir,
) -> Option<Position>
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let tree = ctx.input.file.tree;
    if u32::from(start) == 0 || start >= ctx.limit {
        return None;
    }
    let parent = ryo_tree::tree_read::types::Element::from((tree, start)).parent;
    if parent == start {
        return None;
    }
    let children = ryo_tree::tree_read::types::Element::from((tree, parent)).children;
    let offset: isize = if direction == AxisPatternDir::NextSibling {
        1
    } else {
        -1
    };
    let pos = children.iter().position(|&at| at == start)?;
    let target = pos.checked_add_signed(offset)?;
    children.get(target).copied()
}

/// Depth-first `Descendant` walk over `ctx.input.file.tree` using reusable `desc_stack`.
fn walk_descendants<T>(
    ctx: &PatternEvalCtx<'_, T>,
    start: Position,
    domain: &NodeCheck,
    exists: ExistsMark,
    desc_stack: &mut Vec<Position>,
    mut emit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
) -> WalkOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let base = desc_stack.len();
    desc_stack.push(start);
    let mut outcome = WalkOutcome::Done;
    while desc_stack.len() > base {
        let Some(cur) = desc_stack.pop() else {
            break;
        };
        let flow = for_each_child(ctx, cur, |child| {
            match eval_node_check(domain, ctx.predicates, ctx.input, child) {
                EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                EvalOutcome::Match => {
                    emit(child)?;
                    if exists == ExistsMark::Marked {
                        return ControlFlow::Break(WalkOutcome::Done);
                    }
                    desc_stack.push(child);
                    ControlFlow::Continue(())
                }
                EvalOutcome::NoMatch => {
                    desc_stack.push(child);
                    ControlFlow::Continue(())
                }
            }
        });
        if let ControlFlow::Break(out) = flow {
            outcome = out;
            break;
        }
    }
    desc_stack.truncate(base);
    outcome
}

/// Walk an axis from `start` with `domain` and `exists`, invoking `emit` for each admitted relative.
pub(crate) fn walk_axis<T>(
    ctx: &PatternEvalCtx<'_, T>,
    start: Position,
    direction: AxisPatternDir,
    domain: &NodeCheck,
    exists: ExistsMark,
    desc_stack: &mut Vec<Position>,
    mut emit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
) -> WalkOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let tree = ctx.input.file.tree;
    match direction {
        AxisPatternDir::Parent => {
            if u32::from(start) != 0 && start < ctx.limit {
                let parent = ryo_tree::tree_read::types::Element::from((tree, start)).parent;
                if parent != start && parent < ctx.limit {
                    match eval_node_check(domain, ctx.predicates, ctx.input, parent) {
                        EvalOutcome::Fallback => return WalkOutcome::Fallback,
                        EvalOutcome::Match => {
                            if let ControlFlow::Break(out) = emit(parent) {
                                return out;
                            }
                        }
                        EvalOutcome::NoMatch => {}
                    }
                }
            }
            WalkOutcome::Done
        }
        AxisPatternDir::Child => {
            let flow = for_each_child(ctx, start, |child| {
                match eval_node_check(domain, ctx.predicates, ctx.input, child) {
                    EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                    EvalOutcome::NoMatch => ControlFlow::Continue(()),
                    EvalOutcome::Match => {
                        emit(child)?;
                        if exists == ExistsMark::Marked {
                            ControlFlow::Break(WalkOutcome::Done)
                        } else {
                            ControlFlow::Continue(())
                        }
                    }
                }
            });
            match flow {
                ControlFlow::Break(out) => out,
                ControlFlow::Continue(()) => WalkOutcome::Done,
            }
        }
        AxisPatternDir::Ancestor | AxisPatternDir::NearestAncestor => {
            let max_steps =
                usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements).max(1);
            let mut cur = start;
            for _ in 0..max_steps {
                if u32::from(cur) == 0 || cur >= ctx.limit {
                    break;
                }
                let parent = ryo_tree::tree_read::types::Element::from((tree, cur)).parent;
                if parent == cur || parent >= ctx.limit {
                    break;
                }
                match eval_node_check(domain, ctx.predicates, ctx.input, parent) {
                    EvalOutcome::Fallback => return WalkOutcome::Fallback,
                    EvalOutcome::Match => {
                        if let ControlFlow::Break(out) = emit(parent) {
                            return out;
                        }
                        if direction == AxisPatternDir::NearestAncestor
                            || exists == ExistsMark::Marked
                        {
                            break;
                        }
                    }
                    EvalOutcome::NoMatch => {}
                }
                cur = parent;
            }
            WalkOutcome::Done
        }
        AxisPatternDir::NextSibling | AxisPatternDir::PreviousSibling => {
            if let Some(cand) = step_adjacent_sibling(ctx, start, direction) {
                match eval_node_check(domain, ctx.predicates, ctx.input, cand) {
                    EvalOutcome::Fallback => return WalkOutcome::Fallback,
                    EvalOutcome::Match => {
                        if let ControlFlow::Break(out) = emit(cand) {
                            return out;
                        }
                    }
                    EvalOutcome::NoMatch => {}
                }
            }
            WalkOutcome::Done
        }
        AxisPatternDir::Descendant => {
            walk_descendants(ctx, start, domain, exists, desc_stack, emit)
        }
    }
}

/// Evaluate a `ProbeStep::ToSibling` witness step starting from `cur`.
fn eval_sibling_probe<T>(
    ctx: &PatternEvalCtx<'_, T>,
    self_field: &crate::prepare::concepts::prefix::types::FieldCondition,
    ordinal_cmp: Option<crate::compare::types::Comparator>,
    target: &NodeCheck,
    rest: &[ProbeStep],
    cur: Position,
    desc_stack: &mut Vec<Position>,
) -> ProbeOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let tree = ctx.input.file.tree;
    if u32::from(cur) == 0 || cur >= ctx.limit {
        return ProbeOutcome::NotFound;
    }
    if field_is_always(self_field) == Presence::Absent
        && eval_field_condition(
            self_field,
            ryo_tree::tree_read::types::Element::from((tree, cur)).field,
            ctx.input.file.field_words,
        ) == Presence::Absent
    {
        return ProbeOutcome::NotFound;
    }
    let parent = ryo_tree::tree_read::types::Element::from((tree, cur)).parent;
    if parent == cur || parent >= ctx.limit {
        return ProbeOutcome::NotFound;
    }
    let self_ord = u32::from(ryo_tree::tree_read::types::Element::from((tree, cur)).ordinal);
    let mut result = ProbeOutcome::NotFound;
    let _flow = for_each_child(ctx, parent, |sib| {
        if sib == cur {
            return ControlFlow::Continue(());
        }
        if let Some(op) = ordinal_cmp
            && eval_ordinal_cmp(
                PatternChildOrdinal(u32::from(
                    ryo_tree::tree_read::types::Element::from((tree, sib)).ordinal,
                )),
                PatternChildOrdinal(self_ord),
                op,
            ) == Presence::Absent
        {
            return ControlFlow::Continue(());
        }
        match eval_node_check(target, ctx.predicates, ctx.input, sib) {
            EvalOutcome::Fallback => {
                result = ProbeOutcome::Fallback;
                ControlFlow::Break(WalkOutcome::Fallback)
            }
            EvalOutcome::NoMatch => ControlFlow::Continue(()),
            EvalOutcome::Match => match eval_probe_steps(ctx, rest, sib, desc_stack) {
                ProbeOutcome::Found => {
                    result = ProbeOutcome::Found;
                    ControlFlow::Break(WalkOutcome::Done)
                }
                ProbeOutcome::Fallback => {
                    result = ProbeOutcome::Fallback;
                    ControlFlow::Break(WalkOutcome::Fallback)
                }
                ProbeOutcome::NotFound => ControlFlow::Continue(()),
            },
        }
    });
    result
}

/// Recursively test whether any witness satisfies `steps` starting from `cur`.
fn eval_probe_steps<T>(
    ctx: &PatternEvalCtx<'_, T>,
    steps: &[ProbeStep],
    cur: Position,
    desc_stack: &mut Vec<Position>,
) -> ProbeOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let Some((first, rest)) = steps.split_first() else {
        return ProbeOutcome::Found;
    };
    match first {
        ProbeStep::ToParent {
            child_field,
            target,
        } => {
            if u32::from(cur) == 0 || cur >= ctx.limit {
                return ProbeOutcome::NotFound;
            }
            let row = ryo_tree::tree_read::types::Element::from((ctx.input.file.tree, cur));
            if field_is_always(child_field) == Presence::Absent
                && eval_field_condition(child_field, row.field, ctx.input.file.field_words)
                    == Presence::Absent
            {
                return ProbeOutcome::NotFound;
            }
            let parent = row.parent;
            if parent == cur || parent >= ctx.limit {
                return ProbeOutcome::NotFound;
            }
            match eval_node_check(target, ctx.predicates, ctx.input, parent) {
                EvalOutcome::Fallback => ProbeOutcome::Fallback,
                EvalOutcome::NoMatch => ProbeOutcome::NotFound,
                EvalOutcome::Match => eval_probe_steps(ctx, rest, parent, desc_stack),
            }
        }
        ProbeStep::ToChild { target } => {
            let mut result = ProbeOutcome::NotFound;
            let _flow = for_each_child(ctx, cur, |child| {
                match eval_node_check(target, ctx.predicates, ctx.input, child) {
                    EvalOutcome::Fallback => {
                        result = ProbeOutcome::Fallback;
                        ControlFlow::Break(WalkOutcome::Fallback)
                    }
                    EvalOutcome::NoMatch => ControlFlow::Continue(()),
                    EvalOutcome::Match => match eval_probe_steps(ctx, rest, child, desc_stack) {
                        ProbeOutcome::Found => {
                            result = ProbeOutcome::Found;
                            ControlFlow::Break(WalkOutcome::Done)
                        }
                        ProbeOutcome::Fallback => {
                            result = ProbeOutcome::Fallback;
                            ControlFlow::Break(WalkOutcome::Fallback)
                        }
                        ProbeOutcome::NotFound => ControlFlow::Continue(()),
                    },
                }
            });
            result
        }
        ProbeStep::ToSibling {
            self_field,
            ordinal_cmp,
            target,
        } => eval_sibling_probe(ctx, self_field, *ordinal_cmp, target, rest, cur, desc_stack),
        ProbeStep::Axis {
            direction,
            domain,
            target,
        } => {
            let mut result = ProbeOutcome::NotFound;
            let mut local_stack = std::mem::take(desc_stack);
            let walk_res = walk_axis(
                ctx,
                cur,
                *direction,
                domain,
                ExistsMark::Unmarked,
                &mut local_stack,
                |rel| match eval_node_check(target, ctx.predicates, ctx.input, rel) {
                    EvalOutcome::Fallback => {
                        result = ProbeOutcome::Fallback;
                        ControlFlow::Break(WalkOutcome::Fallback)
                    }
                    EvalOutcome::NoMatch => ControlFlow::Continue(()),
                    EvalOutcome::Match => match eval_probe_steps(ctx, rest, rel, desc_stack) {
                        ProbeOutcome::Found => {
                            result = ProbeOutcome::Found;
                            ControlFlow::Break(WalkOutcome::Done)
                        }
                        ProbeOutcome::Fallback => {
                            result = ProbeOutcome::Fallback;
                            ControlFlow::Break(WalkOutcome::Fallback)
                        }
                        ProbeOutcome::NotFound => ControlFlow::Continue(()),
                    },
                },
            );
            *desc_stack = local_stack;
            if walk_res == WalkOutcome::Fallback {
                ProbeOutcome::Fallback
            } else {
                result
            }
        }
    }
}

/// Evaluate one [`ExistentialCheck`] rooted at `host_pos`.
pub(crate) fn eval_existential_check<T>(
    ctx: &PatternEvalCtx<'_, T>,
    check: &ExistentialCheck,
    host_pos: Position,
    desc_stack: &mut Vec<Position>,
) -> EvalOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let witness = match eval_node_check(&check.host_cond, ctx.predicates, ctx.input, host_pos) {
        EvalOutcome::Fallback => ProbeOutcome::Fallback,
        EvalOutcome::NoMatch => ProbeOutcome::NotFound,
        EvalOutcome::Match => eval_probe_steps(ctx, &check.steps, host_pos, desc_stack),
    };
    match (check.polarity, witness) {
        (_, ProbeOutcome::Fallback) => EvalOutcome::Fallback,
        (CheckPolarity::Exists, ProbeOutcome::Found)
        | (CheckPolarity::NotExists, ProbeOutcome::NotFound) => EvalOutcome::Match,
        (CheckPolarity::Exists, ProbeOutcome::NotFound)
        | (CheckPolarity::NotExists, ProbeOutcome::Found) => EvalOutcome::NoMatch,
    }
}

/// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
pub(crate) fn eval_guards<T>(
    ctx: &PatternEvalCtx<'_, T>,
    guards: &[PatternGuard],
    child_counts: &[ChildCountSpec],
    regs: &[Position; MAX_PATTERN_REGS],
) -> EvalOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    eval_pattern_guards(
        &GuardEvalCtx {
            predicates: ctx.predicates,
            input: ctx.input,
            is_own: ctx.is_own,
            limit: ctx.limit,
            has_embedded: ctx.has_embedded,
        },
        guards,
        child_counts,
        regs,
    )
}

/// Borrow the pre-resolved `KindBits` slice for register `reg` of `mid` in `dispatch`.
#[inline]
pub(crate) fn pattern_node_codes(
    dispatch: &PatternKindDispatch,
    mid: PrefixMatcherId,
    reg: PrefixReg,
) -> &[KindBits] {
    let mid_idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    let Some(base) = dispatch.matcher_node_base.get(mid_idx) else {
        return &[];
    };
    if base.0 == u32::MAX {
        return &[];
    }
    let slot = usize::try_from(base.0)
        .unwrap_or(usize::MAX)
        .saturating_add(usize::from(reg.0));
    let Some(&[start, end]) = dispatch.node_offsets.get(slot..slot + 2) else {
        return &[];
    };
    let (Ok(from), Ok(to)) = (usize::try_from(start.0), usize::try_from(end.0)) else {
        return &[];
    };
    dispatch.node_codes.get(from..to).unwrap_or_default()
}

/// Borrow the pre-resolved `KindBits` slice for `upstream_text_kinds` (`Absent`) or
/// `rhs_text_kinds` (`Present`) of `mid` in `dispatch`.
#[inline]
pub(crate) fn pattern_text_codes(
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

/// Compare a stored `LiteralWord` slice against runtime `CellWord` slice element-by-element.
fn words_match(stored: &[LiteralWord], runtime: &[CellWord]) -> Presence {
    if stored.len() == runtime.len()
        && stored
            .iter()
            .zip(runtime)
            .all(|(lhs, rhs)| lhs.0 == u64::from(*rhs))
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::PatternDispatch for Owner
{
    fn resolve_pattern_dispatch<'a>(
        &self,
        program: &'a SyntaxPrefixProgram,
        kind_words: &[CellWord],
        cache: &'a mut PrefixKindDispatch,
    ) -> &'a PatternKindDispatch {
        use instrumentation::Instruments as _;
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::resolve_pattern_dispatch)).into(),
            || {
                if !program.pattern_dispatch.matcher_node_base.is_empty()
                    && words_match(&program.kind_words_snapshot, kind_words) == Presence::Present
                {
                    return &program.pattern_dispatch;
                }
                if cache.fingerprint != program.fingerprint
                    || words_match(&cache.kind_words, kind_words) == Presence::Absent
                    || cache.pattern_dispatch.matcher_node_base.is_empty()
                {
                    if cache.fingerprint != program.fingerprint
                        || words_match(&cache.kind_words, kind_words) == Presence::Absent
                    {
                        cache.fingerprint = program.fingerprint;
                        cache.kind_words.clear();
                        cache
                            .kind_words
                            .extend(kind_words.iter().map(|word| LiteralWord(u64::from(*word))));
                        build_kind_dispatch(
                            &program.matchers,
                            kind_words,
                            &mut cache.kind_offsets,
                            &mut cache.kind_entries,
                        );
                    }
                    cache.pattern_dispatch = build_pattern_dispatch(&program.matchers, kind_words);
                }
                &cache.pattern_dispatch
            },
        )
    }
}

/// Count visible positions across a pre-resolved `KindBits` slice in O(codes.len()).
#[inline]
pub(crate) fn count_codes_postings<T>(ctx: &PatternEvalCtx<'_, T>, codes: &[KindBits]) -> Count
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let mut total = 0_usize;
    for &kind in codes {
        if ctx.input.reader.presence_of(ctx.input.file.tree, kind) == Presence::Absent {
            continue;
        }
        let slice = slice_for_extent(
            &ctx.input.file.tree[kind],
            ctx.is_own,
            ctx.limit,
            ctx.has_embedded,
        );
        total = total.saturating_add(slice.len());
    }
    Count::from(total)
}

/// Validate spans for one `KindBits` bucket, caching per `(kind, is_own)` in `scratch`.
fn validate_kind_spans<T>(
    ctx: &PatternEvalCtx<'_, T>,
    kind: KindBits,
    scratch: &mut PrefixScratch,
) -> WalkOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let kind_code = usize::from(u16::from(kind));
    if ctx.input.file.text_kinds.get(kind_code) != Some(&TextCarriage::Carries) {
        return WalkOutcome::Done;
    }
    let (valid_vec, invalid_vec) = if ctx.is_own == Presence::Present {
        (&mut scratch.spans_valid_own, &mut scratch.spans_invalid_own)
    } else {
        (
            &mut scratch.spans_valid_whole,
            &mut scratch.spans_invalid_whole,
        )
    };
    if valid_vec.get(kind_code).copied() == Some(ctx.file_epoch) {
        return WalkOutcome::Done;
    }
    if invalid_vec.get(kind_code).copied() == Some(ctx.file_epoch) {
        return WalkOutcome::Fallback;
    }
    let slice = slice_for_extent(
        &ctx.input.file.tree[kind],
        ctx.is_own,
        ctx.limit,
        ctx.has_embedded,
    );
    for &pos in slice {
        if resolve_text(
            ctx.input.file.tree,
            ctx.input.reader,
            ctx.input.file.source,
            pos,
            TextCarriage::Carries,
        )
        .is_none()
        {
            if invalid_vec.len() <= kind_code {
                invalid_vec.resize(kind_code + 1, PrefixEpoch(0));
            }
            if let Some(slot) = invalid_vec.get_mut(kind_code) {
                *slot = ctx.file_epoch;
            }
            return WalkOutcome::Fallback;
        }
    }
    if valid_vec.len() <= kind_code {
        valid_vec.resize(kind_code + 1, PrefixEpoch(0));
    }
    if let Some(slot) = valid_vec.get_mut(kind_code) {
        *slot = ctx.file_epoch;
    }
    WalkOutcome::Done
}

/// Validate spans across every present `TextCarriage::Carries` kind once per file (cached in `scratch`).
pub(crate) fn validate_all_spans<T>(
    ctx: &PatternEvalCtx<'_, T>,
    scratch: &mut PrefixScratch,
) -> WalkOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let (valid_epoch, invalid_epoch) = if ctx.is_own == Presence::Present {
        (scratch.all_spans_valid_own, scratch.all_spans_invalid_own)
    } else {
        (
            scratch.all_spans_valid_whole,
            scratch.all_spans_invalid_whole,
        )
    };
    if valid_epoch == ctx.file_epoch {
        return WalkOutcome::Done;
    }
    if invalid_epoch == ctx.file_epoch {
        return WalkOutcome::Fallback;
    }
    for kind in ctx.input.reader.kinds(ctx.input.file.tree) {
        if validate_kind_spans(ctx, kind, scratch) == WalkOutcome::Fallback {
            if ctx.is_own == Presence::Present {
                scratch.all_spans_invalid_own = ctx.file_epoch;
            } else {
                scratch.all_spans_invalid_whole = ctx.file_epoch;
            }
            return WalkOutcome::Fallback;
        }
    }
    if ctx.is_own == Presence::Present {
        scratch.all_spans_valid_own = ctx.file_epoch;
    } else {
        scratch.all_spans_valid_whole = ctx.file_epoch;
    }
    WalkOutcome::Done
}

/// Validate spans for pre-resolved `kind_codes`, `text_fields`, and optional full-tree span flag.
pub(crate) fn validate_text_buckets<T>(
    ctx: &PatternEvalCtx<'_, T>,
    kind_codes: &[KindBits],
    text_fields: &[LiteralWord],
    all_spans: Presence,
    scratch: &mut PrefixScratch,
) -> WalkOutcome
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    if all_spans == Presence::Present {
        return validate_all_spans(ctx, scratch);
    }
    for &kind in kind_codes {
        if validate_kind_spans(ctx, kind, scratch) == WalkOutcome::Fallback {
            return WalkOutcome::Fallback;
        }
    }
    if !text_fields.is_empty() {
        for (field_idx, &word) in ctx.input.file.field_words.iter().enumerate() {
            if text_fields
                .binary_search(&LiteralWord(u64::from(word)))
                .is_ok()
                && let Ok(code) = u16::try_from(field_idx)
            {
                let slice = slice_for_extent(
                    &ctx.input.file.tree[FieldCode::from(code)],
                    ctx.is_own,
                    ctx.limit,
                    ctx.has_embedded,
                );
                for &pos in slice {
                    let kind_idx = usize::from(u16::from(
                        ryo_tree::tree_read::types::Element::from((ctx.input.file.tree, pos)).kind,
                    ));
                    let carriage = ctx
                        .input
                        .file
                        .text_kinds
                        .get(kind_idx)
                        .copied()
                        .unwrap_or(TextCarriage::Omitted);
                    if resolve_text(
                        ctx.input.file.tree,
                        ctx.input.reader,
                        ctx.input.file.source,
                        pos,
                        carriage,
                    )
                    .is_none()
                    {
                        return WalkOutcome::Fallback;
                    }
                }
            }
        }
    }
    WalkOutcome::Done
}
