//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.
use super::interface::PrefixPatternWalkServicePort;
use super::types::{AxisTarget, PatternEvalCtx, ProbeOutcome, WalkOutcome};
use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::prefix::types::{MatcherFileState, PrefixEpoch, PrefixKindDispatch, SpanEpochs};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::FieldConstraint;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, CheckPolarity, ChildCountSpec, ExistentialCheck, NodeCheck,
    PatternChildOrdinal, PatternGuard, PatternKindDispatch, PrefixMatcherId, PrefixReg, ProbeStep,
    SyntaxPrefixProgram, TreePattern,
};
use crate::prepare::schema::KindDispatch;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_match::types::{
    EvalOutcome, FieldTest, GuardEvalCtx, OrdinalTest, SeedLookup, SeedStatus,
};
use crate::run::types::TextCarriage;
use instrumentation::Instruments;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FieldCode, FileSummary, KindBits, Presence};
use std::ops::ControlFlow;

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

/// Measured dispatch and traversal for a worker's selected lookup.
#[derive(Clone)]
pub(super) struct PrefixPatternWalkService<I, M> {
    /// Worker recorder.
    instruments: I,
    /// Syntax operations for this worker.
    pass: M,
}
impl<I, M> PrefixPatternWalkService<I, M>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, pass: M) -> Self {
        Self { instruments, pass }
    }
}
impl<I: Instruments, M: PrefixMatchServicePort> PrefixPatternWalkServicePort
    for PrefixPatternWalkService<I, M>
{
    fn resolve_pattern_dispatch<'a>(
        &self,
        program: &'a SyntaxPrefixProgram,
        kind_words: &[CellWord],
        cache: &'a mut PrefixKindDispatch,
    ) -> &'a PatternKindDispatch {
        self.instruments.measure(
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
                        let index = KindDispatch {
                            offsets: std::mem::take(&mut cache.kind_offsets),
                            entries: std::mem::take(&mut cache.kind_entries),
                        };
                        let rebuilt =
                            KindDispatch::from((program.matchers.as_ref(), kind_words, index));
                        cache.kind_offsets = rebuilt.offsets;
                        cache.kind_entries = rebuilt.entries;
                    }
                    cache.pattern_dispatch =
                        PatternKindDispatch::from((program.matchers.as_ref(), kind_words));
                }
                &cache.pattern_dispatch
            },
        )
    }

    /// Borrow the pre-resolved `KindBits` slice for register `reg` of `mid` in `dispatch`.
    #[inline]
    fn pattern_node_codes<'d>(
        &self,
        dispatch: &'d PatternKindDispatch,
        mid: PrefixMatcherId,
        reg: PrefixReg,
    ) -> &'d [KindBits] {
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

    #[inline]
    fn visible_positions<'positions>(
        &self,
        frame: &PatternEvalCtx<'_>,
        positions: &'positions [Position],
    ) -> &'positions [Position] {
        if frame.has_embedded == Presence::Absent || frame.is_own == Presence::Absent {
            return positions;
        }
        let end = positions.partition_point(|pos| *pos < frame.limit);
        positions.get(..end).unwrap_or(positions)
    }
    /// Check a candidate against the active predicates.
    fn check(&self, frame: &PatternEvalCtx<'_>, node: &NodeCheck, at: Position) -> EvalOutcome {
        self.pass
            .eval_node_check(frame.input, node, frame.predicates, at)
    }
    /// Check the current file's kind mask.
    fn presence(&self, frame: &PatternEvalCtx<'_>, kind: KindBits) -> Presence {
        self.pass.reader().presence_of(frame.input.tree, kind)
    }
    /// Check whether any register of `pattern` is proved empty by an empty `seed` or absent kind.
    fn pattern_proved_empty(
        &self,
        frame: &PatternEvalCtx<'_>,
        pattern: &TreePattern,
        mid: PrefixMatcherId,
        pat_dispatch: &PatternKindDispatch,
        states: &[MatcherFileState],
    ) -> Presence {
        for (reg_idx, node) in pattern.nodes.iter().enumerate() {
            match SeedStatus::from(SeedLookup {
                node,
                states,
                file_epoch: frame.file_epoch,
                is_own: frame.is_own,
            }) {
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
            let reg_codes = self.pattern_node_codes(pat_dispatch, mid, PrefixReg(raw));
            let any_present = reg_codes.iter().any(|&kind| {
                self.pass.reader().presence_of(frame.input.tree, kind) == Presence::Present
                    && (frame.has_embedded == Presence::Absent
                        || frame.is_own == Presence::Absent
                        || !self
                            .visible_positions(frame, &frame.input.tree[kind])
                            .is_empty())
            });
            if !any_present {
                return Presence::Present;
            }
        }
        Presence::Absent
    }
    /// Validate spans for pre-resolved `kind_codes`, `text_fields`, and optional full-tree span flag.
    fn validate_text_buckets(
        &self,
        frame: &PatternEvalCtx<'_>,
        kind_codes: &[KindBits],
        text_fields: &[LiteralWord],
        all_spans: Presence,
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome {
        if all_spans == Presence::Present {
            return self.validate_all_spans(frame, epochs);
        }
        for &kind in kind_codes {
            if self.validate_kind_spans(frame, kind, epochs) == WalkOutcome::Fallback {
                return WalkOutcome::Fallback;
            }
        }
        if !text_fields.is_empty() {
            for (field_idx, &word) in frame.input.field_words.iter().enumerate() {
                if text_fields
                    .binary_search(&LiteralWord(u64::from(word)))
                    .is_ok()
                    && let Ok(code) = u16::try_from(field_idx)
                {
                    let slice =
                        self.visible_positions(frame, &frame.input.tree[FieldCode::from(code)]);
                    for &pos in slice {
                        let kind_idx =
                            usize::from(u16::from(Element::from((frame.input.tree, pos)).kind));
                        let carriage = frame
                            .input
                            .text_kinds
                            .get(kind_idx)
                            .copied()
                            .unwrap_or(TextCarriage::Omitted);
                        if self
                            .pass
                            .resolve_text(frame.input.tree, frame.input.source, pos, carriage)
                            .is_err()
                        {
                            return WalkOutcome::Fallback;
                        }
                    }
                }
            }
        }
        WalkOutcome::Done
    }
    /// Validate spans across every present `TextCarriage::Carries` kind once per file (cached in `epochs`).
    fn validate_all_spans(
        &self,
        frame: &PatternEvalCtx<'_>,
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome {
        let (valid_epoch, invalid_epoch) = if frame.is_own == Presence::Present {
            (epochs.all_spans_valid_own, epochs.all_spans_invalid_own)
        } else {
            (epochs.all_spans_valid_whole, epochs.all_spans_invalid_whole)
        };
        if valid_epoch == frame.file_epoch {
            return WalkOutcome::Done;
        }
        if invalid_epoch == frame.file_epoch {
            return WalkOutcome::Fallback;
        }
        for kind in self.pass.reader().kinds(frame.input.tree) {
            if self.validate_kind_spans(frame, kind, epochs) == WalkOutcome::Fallback {
                if frame.is_own == Presence::Present {
                    epochs.all_spans_invalid_own = frame.file_epoch;
                } else {
                    epochs.all_spans_invalid_whole = frame.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if frame.is_own == Presence::Present {
            epochs.all_spans_valid_own = frame.file_epoch;
        } else {
            epochs.all_spans_valid_whole = frame.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Count visible positions across a pre-resolved `KindBits` slice in O(codes.len()).
    #[inline]
    fn count_codes_postings(&self, frame: &PatternEvalCtx<'_>, codes: &[KindBits]) -> Count {
        let mut total = 0_usize;
        for &kind in codes {
            if self.pass.reader().presence_of(frame.input.tree, kind) == Presence::Absent {
                continue;
            }
            let slice = self.visible_positions(frame, &frame.input.tree[kind]);
            total = total.saturating_add(slice.len());
        }
        Count::from(total)
    }
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    fn eval_guards(
        &self,
        frame: &PatternEvalCtx<'_>,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome {
        self.pass.eval_pattern_guards(
            &GuardEvalCtx {
                predicates: frame.predicates,
                input: frame.input,
                is_own: frame.is_own,
                limit: frame.limit,
                has_embedded: frame.has_embedded,
            },
            guards,
            child_counts,
            regs,
        )
    }
    /// Evaluate one [`ExistentialCheck`] rooted at `host_pos`.
    fn eval_existential_check(
        &self,
        frame: &PatternEvalCtx<'_>,
        check: &ExistentialCheck,
        host_pos: Position,
        desc_stack: &mut Vec<Position>,
    ) -> EvalOutcome {
        let witness = match self.check(frame, &check.host_cond, host_pos) {
            EvalOutcome::Fallback => ProbeOutcome::Fallback,
            EvalOutcome::NoMatch => ProbeOutcome::NotFound,
            EvalOutcome::Match => self.eval_probe_steps(frame, &check.steps, host_pos, desc_stack),
        };
        match (check.polarity, witness) {
            (_, ProbeOutcome::Fallback) => EvalOutcome::Fallback,
            (CheckPolarity::Exists, ProbeOutcome::Found)
            | (CheckPolarity::NotExists, ProbeOutcome::NotFound) => EvalOutcome::Match,
            (CheckPolarity::Exists, ProbeOutcome::NotFound)
            | (CheckPolarity::NotExists, ProbeOutcome::Found) => EvalOutcome::NoMatch,
        }
    }
    /// Yield matches in the original traversal order and stop at the first invalid span.
    fn axis<'a>(
        &'a self,
        frame: &'a PatternEvalCtx<'_>,
        start: Position,
        direction: AxisPatternDir,
        domain: &'a NodeCheck,
        exists: ExistsMark,
        desc_stack: &'a mut Vec<Position>,
    ) -> impl Iterator<Item = ControlFlow<WalkOutcome, Position>> + 'a {
        AxisTraversal::with(
            self,
            frame,
            start,
            AxisTarget {
                direction,
                domain,
                exists,
            },
            desc_stack,
            Self::children,
        )
    }
    fn children<'a>(
        &'a self,
        frame: &'a PatternEvalCtx<'_>,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let limit = frame.limit;
        let tree = frame.input.tree;
        let expanded = frame.has_embedded == Presence::Present && frame.is_own == Presence::Absent;
        let attached = expanded.then(|| self.pass.reader().child_rows(tree, parent));
        let children = if expanded {
            &[][..]
        } else {
            Element::from((tree, parent)).children
        };
        attached
            .into_iter()
            .flatten()
            .chain(children.iter().copied().filter(move |&child| {
                child != parent && Element::from((tree, child)).parent == parent
            }))
            .filter(move |&child| u32::from(child) != 0 && child < limit)
    }
}

impl<I: Instruments, M: PrefixMatchServicePort> PrefixPatternWalkService<I, M> {
    /// Validate spans for one `KindBits` bucket, caching per `(kind, is_own)` in `epochs`.
    fn validate_kind_spans(
        &self,
        frame: &PatternEvalCtx<'_>,
        kind: KindBits,
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome {
        let kind_code = usize::from(u16::from(kind));
        if frame.input.text_kinds.get(kind_code) != Some(&TextCarriage::Carries) {
            return WalkOutcome::Done;
        }
        let (valid_vec, invalid_vec) = if frame.is_own == Presence::Present {
            (&mut epochs.spans_valid_own, &mut epochs.spans_invalid_own)
        } else {
            (
                &mut epochs.spans_valid_whole,
                &mut epochs.spans_invalid_whole,
            )
        };
        if valid_vec.get(kind_code).copied() == Some(frame.file_epoch) {
            return WalkOutcome::Done;
        }
        if invalid_vec.get(kind_code).copied() == Some(frame.file_epoch) {
            return WalkOutcome::Fallback;
        }
        let slice = self.visible_positions(frame, &frame.input.tree[kind]);
        for &pos in slice {
            if self
                .pass
                .resolve_text(
                    frame.input.tree,
                    frame.input.source,
                    pos,
                    TextCarriage::Carries,
                )
                .is_err()
            {
                if invalid_vec.len() <= kind_code {
                    invalid_vec.resize(kind_code + 1, PrefixEpoch(0));
                }
                if let Some(slot) = invalid_vec.get_mut(kind_code) {
                    *slot = frame.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if valid_vec.len() <= kind_code {
            valid_vec.resize(kind_code + 1, PrefixEpoch(0));
        }
        if let Some(slot) = valid_vec.get_mut(kind_code) {
            *slot = frame.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Recursively test whether any witness satisfies `steps` starting from `cur`.
    fn eval_probe_steps(
        &self,
        frame: &PatternEvalCtx<'_>,
        steps: &[ProbeStep],
        cur: Position,
        desc_stack: &mut Vec<Position>,
    ) -> ProbeOutcome {
        let Some((first, rest)) = steps.split_first() else {
            return ProbeOutcome::Found;
        };
        match first {
            ProbeStep::ToParent {
                child_field,
                target,
            } => {
                if u32::from(cur) == 0 || cur >= frame.limit {
                    return ProbeOutcome::NotFound;
                }
                let row = Element::from((frame.input.tree, cur));
                if FieldConstraint::from(child_field) != FieldConstraint::Always
                    && Presence::from(FieldTest(child_field, row.field, frame.input.field_words))
                        == Presence::Absent
                {
                    return ProbeOutcome::NotFound;
                }
                let parent = row.parent;
                if parent == cur || parent >= frame.limit {
                    return ProbeOutcome::NotFound;
                }
                match self.check(frame, target, parent) {
                    EvalOutcome::Fallback => ProbeOutcome::Fallback,
                    EvalOutcome::NoMatch => ProbeOutcome::NotFound,
                    EvalOutcome::Match => self.eval_probe_steps(frame, rest, parent, desc_stack),
                }
            }
            ProbeStep::ToChild { target } => {
                let mut result = ProbeOutcome::NotFound;
                let _flow = self.children(frame, cur).try_for_each(|child| {
                    match self.check(frame, target, child) {
                        EvalOutcome::Fallback => {
                            result = ProbeOutcome::Fallback;
                            ControlFlow::Break(WalkOutcome::Fallback)
                        }
                        EvalOutcome::NoMatch => ControlFlow::Continue(()),
                        EvalOutcome::Match => {
                            match self.eval_probe_steps(frame, rest, child, desc_stack) {
                                ProbeOutcome::Found => {
                                    result = ProbeOutcome::Found;
                                    ControlFlow::Break(WalkOutcome::Done)
                                }
                                ProbeOutcome::Fallback => {
                                    result = ProbeOutcome::Fallback;
                                    ControlFlow::Break(WalkOutcome::Fallback)
                                }
                                ProbeOutcome::NotFound => ControlFlow::Continue(()),
                            }
                        }
                    }
                });
                result
            }
            ProbeStep::ToSibling { .. } => {
                self.eval_sibling_probe(frame, first, rest, cur, desc_stack)
            }
            ProbeStep::Axis {
                direction,
                domain,
                target,
            } => {
                let mut local_stack = std::mem::take(desc_stack);
                let result = self
                    .axis(
                        frame,
                        cur,
                        *direction,
                        domain,
                        ExistsMark::Unmarked,
                        &mut local_stack,
                    )
                    .find_map(|step| {
                        let ControlFlow::Continue(rel) = step else {
                            return Some(ProbeOutcome::Fallback);
                        };
                        match self.check(frame, target, rel) {
                            EvalOutcome::Fallback => Some(ProbeOutcome::Fallback),
                            EvalOutcome::NoMatch => None,
                            EvalOutcome::Match => {
                                match self.eval_probe_steps(frame, rest, rel, desc_stack) {
                                    ProbeOutcome::NotFound => None,
                                    outcome @ (ProbeOutcome::Found | ProbeOutcome::Fallback) => {
                                        Some(outcome)
                                    }
                                }
                            }
                        }
                    });
                *desc_stack = local_stack;
                result.unwrap_or(ProbeOutcome::NotFound)
            }
        }
    }
    /// Evaluate a `ProbeStep::ToSibling` witness step starting from `cur`.
    fn eval_sibling_probe(
        &self,
        frame: &PatternEvalCtx<'_>,
        step: &ProbeStep,
        rest: &[ProbeStep],
        cur: Position,
        desc_stack: &mut Vec<Position>,
    ) -> ProbeOutcome {
        let ProbeStep::ToSibling {
            self_field,
            ordinal_cmp,
            target,
        } = step
        else {
            return ProbeOutcome::NotFound;
        };
        let tree = frame.input.tree;
        if u32::from(cur) == 0 || cur >= frame.limit {
            return ProbeOutcome::NotFound;
        }
        if FieldConstraint::from(self_field) != FieldConstraint::Always
            && Presence::from(FieldTest(
                self_field,
                Element::from((tree, cur)).field,
                frame.input.field_words,
            )) == Presence::Absent
        {
            return ProbeOutcome::NotFound;
        }
        let parent = Element::from((tree, cur)).parent;
        if parent == cur || parent >= frame.limit {
            return ProbeOutcome::NotFound;
        }
        let self_ord = u32::from(Element::from((tree, cur)).ordinal);
        let mut result = ProbeOutcome::NotFound;
        let _flow = self.children(frame, parent).try_for_each(|sib| {
            if sib == cur {
                return ControlFlow::Continue(());
            }
            if let Some(op) = *ordinal_cmp
                && Presence::from(OrdinalTest(
                    PatternChildOrdinal(u32::from(Element::from((tree, sib)).ordinal)),
                    PatternChildOrdinal(self_ord),
                    op,
                )) == Presence::Absent
            {
                return ControlFlow::Continue(());
            }
            match self.check(frame, target, sib) {
                EvalOutcome::Fallback => {
                    result = ProbeOutcome::Fallback;
                    ControlFlow::Break(WalkOutcome::Fallback)
                }
                EvalOutcome::NoMatch => ControlFlow::Continue(()),
                EvalOutcome::Match => match self.eval_probe_steps(frame, rest, sib, desc_stack) {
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
}

/// Exact sibling helper matching `kernels::concepts::axis::service::sibling`.
fn step_adjacent_sibling(
    frame: &PatternEvalCtx<'_>,
    start: Position,
    direction: AxisPatternDir,
) -> Option<Position> {
    let tree = frame.input.tree;
    if u32::from(start) == 0 || start >= frame.limit {
        return None;
    }
    let parent = Element::from((tree, start)).parent;
    if parent == start {
        return None;
    }
    let children = Element::from((tree, parent)).children;
    let offset: isize = if direction == AxisPatternDir::NextSibling {
        1
    } else {
        -1
    };
    let pos = children.iter().position(|&at| at == start)?;
    let target = pos.checked_add_signed(offset)?;
    children.get(target).copied()
}

/// Lazy axis iterator with the worker's child lookup and domain check bound for this hop.
struct AxisTraversal<'a, 'tree, W, C, Open> {
    /// The same selected walker evaluates each relative and opens its children.
    walker: &'a W,
    /// Axis and admission check shared by every relative.
    target: AxisTarget<'a>,
    /// Restrict every step to this file's visible positions.
    frame: &'a PatternEvalCtx<'tree>,
    /// Current parent, sibling or ancestor.
    current: Position,
    /// Schedule descent only after the caller consumes the current child.
    pending: Option<Position>,
    /// Prevent yielding more than one witness or fallback.
    done: Presence,
    /// Number of pending outer descendants to restore on drop.
    base: Count,
    /// Stack shared with nested traversal.
    desc_stack: &'a mut Vec<Position>,
    /// Bound parent traversal even with malformed cycles.
    remaining: Count,
    /// Children of the current parent.
    children: Option<C>,
    /// Reopen a child iterator for the next pending node.
    open_children: Open,
}

impl<'a, 'tree, W: 'a, C, Open: Fn(&'a W, &'a PatternEvalCtx<'tree>, Position) -> C>
    AxisTraversal<'a, 'tree, W, C, Open>
{
    /// Bind the worker and its child enumerator to the current walk.
    pub(super) fn with(
        walker: &'a W,
        frame: &'a PatternEvalCtx<'tree>,
        start: Position,
        target: AxisTarget<'a>,
        desc_stack: &'a mut Vec<Position>,
        open_children: Open,
    ) -> Self {
        let direction = target.direction;
        let tree = frame.input.tree;
        let remaining = match direction {
            AxisPatternDir::Ancestor | AxisPatternDir::NearestAncestor => {
                usize::from(FileSummary::from(tree).elements).max(1)
            }
            AxisPatternDir::Parent
            | AxisPatternDir::Child
            | AxisPatternDir::NextSibling
            | AxisPatternDir::PreviousSibling
            | AxisPatternDir::Descendant => 1,
        };
        let children = matches!(
            direction,
            AxisPatternDir::Child | AxisPatternDir::Descendant
        )
        .then(|| open_children(walker, frame, start));

        Self {
            frame,
            current: start,
            target,
            pending: None,
            done: Presence::Absent,
            base: desc_stack.len().into(),
            desc_stack,
            remaining: remaining.into(),
            children,
            open_children,
            walker,
        }
    }
}

impl<
    'a,
    'tree,
    W: PrefixPatternWalkServicePort + 'a,
    C: Iterator<Item = Position>,
    Open: Fn(&'a W, &'a PatternEvalCtx<'tree>, Position) -> C,
> Iterator for AxisTraversal<'a, 'tree, W, C, Open>
{
    type Item = ControlFlow<WalkOutcome, Position>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.frame;
        let tree = frame.input.tree;
        while self.done == Presence::Absent {
            let candidate = match self.target.direction {
                AxisPatternDir::Parent
                | AxisPatternDir::Ancestor
                | AxisPatternDir::NearestAncestor => {
                    if usize::from(self.remaining) == 0
                        || u32::from(self.current) == 0
                        || self.current >= frame.limit
                    {
                        return None;
                    }
                    self.remaining = (usize::from(self.remaining) - 1).into();
                    let parent = Element::from((tree, self.current)).parent;
                    if parent == self.current || parent >= frame.limit {
                        return None;
                    }
                    self.current = parent;
                    parent
                }
                AxisPatternDir::NextSibling | AxisPatternDir::PreviousSibling => {
                    self.done = Presence::Present;
                    step_adjacent_sibling(frame, self.current, self.target.direction)?
                }
                AxisPatternDir::Child | AxisPatternDir::Descendant => {
                    if let Some(previous) = self.pending.take() {
                        self.desc_stack.push(previous);
                    }
                    if let Some(child) = self.children.as_mut()?.next() {
                        if self.target.direction == AxisPatternDir::Descendant {
                            self.pending = Some(child);
                        }
                        child
                    } else if self.target.direction == AxisPatternDir::Descendant
                        && self.desc_stack.len() > usize::from(self.base)
                    {
                        self.children = Some((self.open_children)(
                            self.walker,
                            frame,
                            self.desc_stack.pop()?,
                        ));
                        continue;
                    } else {
                        return None;
                    }
                }
            };
            match self.walker.check(frame, self.target.domain, candidate) {
                EvalOutcome::Fallback => {
                    self.done = Presence::Present;
                    return Some(ControlFlow::Break(WalkOutcome::Fallback));
                }
                EvalOutcome::Match => {
                    if self.target.direction == AxisPatternDir::NearestAncestor
                        || self.target.exists == ExistsMark::Marked
                    {
                        self.done = Presence::Present;
                    }
                    return Some(ControlFlow::Continue(candidate));
                }
                EvalOutcome::NoMatch => {}
            }
        }
        None
    }
}

/// Dropping a partial walk restores the outer traversal, even on invalid spans.
impl<W, C, Open> Drop for AxisTraversal<'_, '_, W, C, Open> {
    fn drop(&mut self) {
        self.desc_stack.truncate(usize::from(self.base));
    }
}
