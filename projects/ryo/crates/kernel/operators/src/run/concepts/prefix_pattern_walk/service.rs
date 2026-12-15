//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.

use super::interface::PatternDispatch as _;
use super::types::{AxisRequest, PatternEvalCtx, ProbeOutcome, WalkOutcome};
use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments as _;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, CheckPolarity, ChildCountSpec, ExistentialCheck, NodeCheck,
    PatternChildOrdinal, PatternGuard, PatternKindDispatch, PrefixMatcherId, PrefixReg, ProbeStep,
    SyntaxPrefixProgram, TreePattern,
};
use crate::prepare::concepts::prefix_anchors::service::{
    build_kind_dispatch, build_pattern_dispatch,
};
use crate::prepare::concepts::prefix_fields::service::field_is_always;
use crate::run::concepts::prefix::types::{
    MatcherFileState, PrefixEpoch, PrefixKindDispatch, SpanEpochs,
};
use crate::run::concepts::prefix_match::interface::AnchorSelection as _;
use crate::run::concepts::prefix_match::service::PrefixPass;
use crate::run::concepts::prefix_match::service::{
    eval_field_condition, eval_ordinal_cmp, inspect_seed, slice_for_extent,
};
use crate::run::concepts::prefix_match::types::SeedStatus;
use crate::run::concepts::prefix_match::types::{EvalOutcome, GuardEvalCtx};
use crate::run::types::TextCarriage;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_read::types::Element;
use ryo_tree::tree_read::types::FileSummary;
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};
use std::ops::ControlFlow;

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

/// Applies the configured syntax lookup to a file's pattern and extent.
pub(crate) struct PatternWalker<'a, I, T> {
    /// Measured syntax operations for this file.
    pass: PrefixPass<'a, I, T>,
    /// Borrowed pattern, visibility and source data.
    frame: PatternEvalCtx<'a>,
}
impl<
    'a,
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> PatternWalker<'a, I, T>
{
    /// Bind the file to this worker's syntax operations.
    pub(crate) const fn new(instruments: &'a I, reader: &'a T, frame: PatternEvalCtx<'a>) -> Self {
        Self {
            pass: PrefixPass::new(instruments, reader),
            frame,
        }
    }

    /// Validate spans for one `KindBits` bucket, caching per `(kind, is_own)` in `epochs`.
    fn validate_kind_spans(&self, kind: KindBits, epochs: &mut SpanEpochs) -> WalkOutcome {
        let kind_code = usize::from(u16::from(kind));
        if self.frame.input.text_kinds.get(kind_code) != Some(&TextCarriage::Carries) {
            return WalkOutcome::Done;
        }
        let (valid_vec, invalid_vec) = if self.frame.is_own == Presence::Present {
            (&mut epochs.spans_valid_own, &mut epochs.spans_invalid_own)
        } else {
            (
                &mut epochs.spans_valid_whole,
                &mut epochs.spans_invalid_whole,
            )
        };
        if valid_vec.get(kind_code).copied() == Some(self.frame.file_epoch) {
            return WalkOutcome::Done;
        }
        if invalid_vec.get(kind_code).copied() == Some(self.frame.file_epoch) {
            return WalkOutcome::Fallback;
        }
        let slice = slice_for_extent(
            &self.frame.input.tree[kind],
            self.frame.is_own,
            self.frame.limit,
            self.frame.has_embedded,
        );
        for &pos in slice {
            if self
                .pass
                .resolve_text(
                    self.frame.input.tree,
                    self.frame.input.source,
                    pos,
                    TextCarriage::Carries,
                )
                .is_none()
            {
                if invalid_vec.len() <= kind_code {
                    invalid_vec.resize(kind_code + 1, PrefixEpoch(0));
                }
                if let Some(slot) = invalid_vec.get_mut(kind_code) {
                    *slot = self.frame.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if valid_vec.len() <= kind_code {
            valid_vec.resize(kind_code + 1, PrefixEpoch(0));
        }
        if let Some(slot) = valid_vec.get_mut(kind_code) {
            *slot = self.frame.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Recursively test whether any witness satisfies `steps` starting from `cur`.
    fn eval_probe_steps(
        &self,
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
                if u32::from(cur) == 0 || cur >= self.frame.limit {
                    return ProbeOutcome::NotFound;
                }
                let row = Element::from((self.frame.input.tree, cur));
                if field_is_always(child_field) == Presence::Absent
                    && eval_field_condition(child_field, row.field, self.frame.input.field_words)
                        == Presence::Absent
                {
                    return ProbeOutcome::NotFound;
                }
                let parent = row.parent;
                if parent == cur || parent >= self.frame.limit {
                    return ProbeOutcome::NotFound;
                }
                match self.check(target, parent) {
                    EvalOutcome::Fallback => ProbeOutcome::Fallback,
                    EvalOutcome::NoMatch => ProbeOutcome::NotFound,
                    EvalOutcome::Match => self.eval_probe_steps(rest, parent, desc_stack),
                }
            }
            ProbeStep::ToChild { target } => {
                let mut result = ProbeOutcome::NotFound;
                let _flow =
                    self.children(cur)
                        .try_for_each(|child| match self.check(target, child) {
                            EvalOutcome::Fallback => {
                                result = ProbeOutcome::Fallback;
                                ControlFlow::Break(WalkOutcome::Fallback)
                            }
                            EvalOutcome::NoMatch => ControlFlow::Continue(()),
                            EvalOutcome::Match => {
                                match self.eval_probe_steps(rest, child, desc_stack) {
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
                        });
                result
            }
            ProbeStep::ToSibling {
                self_field,
                ordinal_cmp,
                target,
            } => self.eval_sibling_probe(self_field, *ordinal_cmp, target, rest, cur, desc_stack),
            ProbeStep::Axis {
                direction,
                domain,
                target,
            } => {
                let mut local_stack = std::mem::take(desc_stack);
                let result = self
                    .axis(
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
                        match self.check(target, rel) {
                            EvalOutcome::Fallback => Some(ProbeOutcome::Fallback),
                            EvalOutcome::NoMatch => None,
                            EvalOutcome::Match => {
                                match self.eval_probe_steps(rest, rel, desc_stack) {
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
        self_field: &crate::prepare::concepts::prefix::types::FieldCondition,
        ordinal_cmp: Option<crate::compare::types::Comparator>,
        target: &NodeCheck,
        rest: &[ProbeStep],
        cur: Position,
        desc_stack: &mut Vec<Position>,
    ) -> ProbeOutcome {
        let tree = self.frame.input.tree;
        if u32::from(cur) == 0 || cur >= self.frame.limit {
            return ProbeOutcome::NotFound;
        }
        if field_is_always(self_field) == Presence::Absent
            && eval_field_condition(
                self_field,
                Element::from((tree, cur)).field,
                self.frame.input.field_words,
            ) == Presence::Absent
        {
            return ProbeOutcome::NotFound;
        }
        let parent = Element::from((tree, cur)).parent;
        if parent == cur || parent >= self.frame.limit {
            return ProbeOutcome::NotFound;
        }
        let self_ord = u32::from(Element::from((tree, cur)).ordinal);
        let mut result = ProbeOutcome::NotFound;
        let _flow = self.children(parent).try_for_each(|sib| {
            if sib == cur {
                return ControlFlow::Continue(());
            }
            if let Some(op) = ordinal_cmp
                && eval_ordinal_cmp(
                    PatternChildOrdinal(u32::from(Element::from((tree, sib)).ordinal)),
                    PatternChildOrdinal(self_ord),
                    op,
                ) == Presence::Absent
            {
                return ControlFlow::Continue(());
            }
            match self.check(target, sib) {
                EvalOutcome::Fallback => {
                    result = ProbeOutcome::Fallback;
                    ControlFlow::Break(WalkOutcome::Fallback)
                }
                EvalOutcome::NoMatch => ControlFlow::Continue(()),
                EvalOutcome::Match => match self.eval_probe_steps(rest, sib, desc_stack) {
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
    /// Exact sibling helper matching `kernels::concepts::axis::service::sibling`.
    fn step_adjacent_sibling(
        &self,
        start: Position,
        direction: AxisPatternDir,
    ) -> Option<Position> {
        let tree = self.frame.input.tree;
        if u32::from(start) == 0 || start >= self.frame.limit {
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
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    super::interface::PatternDispatch for PatternWalker<'_, I, T>
{
    fn resolve_pattern_dispatch<'a>(
        &self,
        program: &'a SyntaxPrefixProgram,
        kind_words: &[CellWord],
        cache: &'a mut PrefixKindDispatch,
    ) -> &'a PatternKindDispatch {
        self.pass.operation_observer().measure(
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
    /// The active limits and borrowed file data.
    fn frame(&self) -> &PatternEvalCtx<'_> {
        &self.frame
    }
    /// Check a candidate against the active predicates.
    fn check(&self, node: &NodeCheck, at: Position) -> EvalOutcome {
        self.pass
            .eval_node_check(self.frame.input, node, self.frame.predicates, at)
    }
    /// Check the current file's kind mask.
    fn presence(&self, kind: KindBits) -> Presence {
        self.pass.reader().presence_of(self.frame.input.tree, kind)
    }
    /// Check whether any register of `pattern` is proved empty by an empty `seed` or absent kind.
    fn pattern_proved_empty(
        &self,
        pattern: &TreePattern,
        mid: PrefixMatcherId,
        pat_dispatch: &PatternKindDispatch,
        states: &[MatcherFileState],
    ) -> Presence {
        for (reg_idx, node) in pattern.nodes.iter().enumerate() {
            match inspect_seed(node.seed, states, self.frame.file_epoch, self.frame.is_own) {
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
                self.pass.reader().presence_of(self.frame.input.tree, kind) == Presence::Present
                    && (self.frame.has_embedded == Presence::Absent
                        || self.frame.is_own == Presence::Absent
                        || !slice_for_extent(
                            &self.frame.input.tree[kind],
                            self.frame.is_own,
                            self.frame.limit,
                            self.frame.has_embedded,
                        )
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
        kind_codes: &[KindBits],
        text_fields: &[LiteralWord],
        all_spans: Presence,
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome {
        if all_spans == Presence::Present {
            return self.validate_all_spans(epochs);
        }
        for &kind in kind_codes {
            if self.validate_kind_spans(kind, epochs) == WalkOutcome::Fallback {
                return WalkOutcome::Fallback;
            }
        }
        if !text_fields.is_empty() {
            for (field_idx, &word) in self.frame.input.field_words.iter().enumerate() {
                if text_fields
                    .binary_search(&LiteralWord(u64::from(word)))
                    .is_ok()
                    && let Ok(code) = u16::try_from(field_idx)
                {
                    let slice = slice_for_extent(
                        &self.frame.input.tree[FieldCode::from(code)],
                        self.frame.is_own,
                        self.frame.limit,
                        self.frame.has_embedded,
                    );
                    for &pos in slice {
                        let kind_idx = usize::from(u16::from(
                            Element::from((self.frame.input.tree, pos)).kind,
                        ));
                        let carriage = self
                            .frame
                            .input
                            .text_kinds
                            .get(kind_idx)
                            .copied()
                            .unwrap_or(TextCarriage::Omitted);
                        if self
                            .pass
                            .resolve_text(
                                self.frame.input.tree,
                                self.frame.input.source,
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
    /// Validate spans across every present `TextCarriage::Carries` kind once per file (cached in `epochs`).
    fn validate_all_spans(&self, epochs: &mut SpanEpochs) -> WalkOutcome {
        let (valid_epoch, invalid_epoch) = if self.frame.is_own == Presence::Present {
            (epochs.all_spans_valid_own, epochs.all_spans_invalid_own)
        } else {
            (epochs.all_spans_valid_whole, epochs.all_spans_invalid_whole)
        };
        if valid_epoch == self.frame.file_epoch {
            return WalkOutcome::Done;
        }
        if invalid_epoch == self.frame.file_epoch {
            return WalkOutcome::Fallback;
        }
        for kind in self.pass.reader().kinds(self.frame.input.tree) {
            if self.validate_kind_spans(kind, epochs) == WalkOutcome::Fallback {
                if self.frame.is_own == Presence::Present {
                    epochs.all_spans_invalid_own = self.frame.file_epoch;
                } else {
                    epochs.all_spans_invalid_whole = self.frame.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if self.frame.is_own == Presence::Present {
            epochs.all_spans_valid_own = self.frame.file_epoch;
        } else {
            epochs.all_spans_valid_whole = self.frame.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Count visible positions across a pre-resolved `KindBits` slice in O(codes.len()).
    #[inline]
    fn count_codes_postings(&self, codes: &[KindBits]) -> Count {
        let mut total = 0_usize;
        for &kind in codes {
            if self.pass.reader().presence_of(self.frame.input.tree, kind) == Presence::Absent {
                continue;
            }
            let slice = slice_for_extent(
                &self.frame.input.tree[kind],
                self.frame.is_own,
                self.frame.limit,
                self.frame.has_embedded,
            );
            total = total.saturating_add(slice.len());
        }
        Count::from(total)
    }
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    fn eval_guards(
        &self,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome {
        self.pass.eval_pattern_guards(
            &GuardEvalCtx {
                predicates: self.frame.predicates,
                input: self.frame.input,
                is_own: self.frame.is_own,
                limit: self.frame.limit,
                has_embedded: self.frame.has_embedded,
            },
            guards,
            child_counts,
            regs,
        )
    }
    /// Evaluate one [`ExistentialCheck`] rooted at `host_pos`.
    fn eval_existential_check(
        &self,
        check: &ExistentialCheck,
        host_pos: Position,
        desc_stack: &mut Vec<Position>,
    ) -> EvalOutcome {
        let witness = match self.check(&check.host_cond, host_pos) {
            EvalOutcome::Fallback => ProbeOutcome::Fallback,
            EvalOutcome::NoMatch => ProbeOutcome::NotFound,
            EvalOutcome::Match => self.eval_probe_steps(&check.steps, host_pos, desc_stack),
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
        start: Position,
        direction: AxisPatternDir,
        domain: &'a NodeCheck,
        exists: ExistsMark,
        desc_stack: &'a mut Vec<Position>,
    ) -> impl Iterator<Item = ControlFlow<WalkOutcome, Position>> + 'a {
        AxisTraversal::new(
            self.pass.operation_observer(),
            self.pass.reader(),
            self.frame,
            AxisRequest {
                start,
                direction,
                domain,
                exists,
            },
            desc_stack,
            PatternWalker::visible_children,
        )
    }
    fn children(&self, parent: Position) -> impl Iterator<Item = Position> + '_ {
        self.visible_children(parent)
    }
}
impl<
    'tree,
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> PatternWalker<'tree, I, T>
{
    /// Child iterators borrow only the immutable file and lookup.
    fn visible_children(
        &self,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'tree + use<'tree, I, T> {
        let limit = self.frame.limit;
        let tree = self.frame.input.tree;
        let expanded =
            self.frame.has_embedded == Presence::Present && self.frame.is_own == Presence::Absent;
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

/// Lazy traversal. Discard only the scratch entries owned by this axis on early exit.
struct AxisTraversal<'a, W, C, F> {
    /// Selected file walker.
    walker: W,
    /// Origin, relation, filter and stopping condition.
    request: AxisRequest<'a>,
    /// Current ancestor or initial sibling.
    current: Position,
    /// Bound on remaining parent links.
    remaining: Count,
    /// Initial stack depth for this axis.
    base: Count,
    /// Pending descendant expansions.
    desc_stack: &'a mut Vec<Position>,
    /// Children of the expanded node.
    children: Option<C>,
    /// Statically dispatched child iterator constructor.
    descend: F,
    /// A yielded child needs stacking only on the next request.
    pending: Option<Position>,
    /// Whether traversal has reached its stopping condition.
    done: Presence,
}
impl<
    'a,
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    C,
    F: Fn(&PatternWalker<'a, I, T>, Position) -> C,
> AxisTraversal<'a, PatternWalker<'a, I, T>, C, F>
{
    /// Bind one lazy traversal to the selected lookup, recorder and file.
    pub(super) fn new(
        instruments: &'a I,
        reader: &'a T,
        frame: PatternEvalCtx<'a>,
        request: AxisRequest<'a>,
        desc_stack: &'a mut Vec<Position>,
        descend: F,
    ) -> Self {
        let direction = request.direction;
        let walker = PatternWalker::new(instruments, reader, frame);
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
        .then(|| descend(&walker, request.start));

        Self {
            walker,
            current: request.start,
            request,
            remaining: remaining.into(),
            base: desc_stack.len().into(),
            desc_stack,
            children,
            descend,
            pending: None,
            done: Presence::Absent,
        }
    }
}
impl<W, C, F> Drop for AxisTraversal<'_, W, C, F> {
    fn drop(&mut self) {
        self.desc_stack.truncate(self.base.into());
    }
}

impl<
    'tree,
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    C: Iterator<Item = Position>,
    F: Fn(&PatternWalker<'tree, I, T>, Position) -> C,
> Iterator for AxisTraversal<'_, PatternWalker<'tree, I, T>, C, F>
{
    type Item = ControlFlow<WalkOutcome, Position>;
    fn next(&mut self) -> Option<Self::Item> {
        let tree = self.walker.frame.input.tree;
        let direction = self.request.direction;
        while self.done == Presence::Absent {
            let candidate = match direction {
                AxisPatternDir::Parent
                | AxisPatternDir::Ancestor
                | AxisPatternDir::NearestAncestor => {
                    if usize::from(self.remaining) == 0
                        || u32::from(self.current) == 0
                        || self.current >= self.walker.frame.limit
                    {
                        return None;
                    }
                    self.remaining = (usize::from(self.remaining) - 1).into();
                    let parent = Element::from((tree, self.current)).parent;
                    if parent == self.current || parent >= self.walker.frame.limit {
                        return None;
                    }
                    self.current = parent;
                    parent
                }
                AxisPatternDir::NextSibling | AxisPatternDir::PreviousSibling => {
                    self.done = Presence::Present;
                    self.walker.step_adjacent_sibling(self.current, direction)?
                }
                AxisPatternDir::Child | AxisPatternDir::Descendant => {
                    if let Some(previous) = self.pending.take() {
                        self.desc_stack.push(previous);
                    }
                    if let Some(child) = self.children.as_mut()?.next() {
                        if direction == AxisPatternDir::Descendant {
                            self.pending = Some(child);
                        }
                        child
                    } else if direction == AxisPatternDir::Descendant
                        && self.desc_stack.len() > usize::from(self.base)
                    {
                        self.children = Some((self.descend)(&self.walker, self.desc_stack.pop()?));
                        continue;
                    } else {
                        return None;
                    }
                }
            };
            match self.walker.check(self.request.domain, candidate) {
                EvalOutcome::Fallback => {
                    self.done = Presence::Present;
                    return Some(ControlFlow::Break(WalkOutcome::Fallback));
                }
                EvalOutcome::Match => {
                    if direction == AxisPatternDir::NearestAncestor
                        || self.request.exists == ExistsMark::Marked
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
