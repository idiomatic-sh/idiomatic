//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.

use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, BytePredicate, CheckPolarity, ChildCountSpec, ExistentialCheck, NodeCheck,
    PatternChildOrdinal, PatternGuard, PatternKindDispatch, PrefixMatcherId, PrefixReg, ProbeStep,
    SyntaxPrefixProgram, TreePattern,
};
use crate::prepare::concepts::prefix_anchors::service::{
    build_kind_dispatch, build_pattern_dispatch,
};
use crate::prepare::concepts::prefix_fields::service::field_is_always;
use crate::run::concepts::prefix::types::{
    MatcherFileState, PrefixEpoch, PrefixKindDispatch, PrefixScratch,
};
use crate::run::concepts::prefix_match::service::Scan;
use crate::run::concepts::prefix_match::service::TokenReader;
use crate::run::concepts::prefix_match::service::{
    EvalOutcome, GuardEvalCtx, eval_field_condition, eval_ordinal_cmp, inspect_seed,
};
use crate::run::concepts::prefix_match::types::SeedStatus;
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
    pub input: &'a Scan<'a, T>,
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

impl<T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> PatternEvalCtx<'_, T> {
    /// Check whether any register of `pattern` is proved empty by an empty `seed` or absent kind.
    pub(crate) fn pattern_proved_empty(
        &self,
        pattern: &TreePattern,
        mid: PrefixMatcherId,
        pat_dispatch: &PatternKindDispatch,
        states: &[MatcherFileState],
    ) -> Presence {
        for (reg_idx, node) in pattern.nodes.iter().enumerate() {
            match inspect_seed(node.seed, states, self.file_epoch, self.is_own) {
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
                self.input.reader.presence_of(self.input.file.tree, kind) == Presence::Present
                    && (self.has_embedded == Presence::Absent
                        || self.is_own == Presence::Absent
                        || !slice_for_extent(
                            &self.input.file.tree[kind],
                            self.is_own,
                            self.limit,
                            self.has_embedded,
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
    pub(crate) fn validate_text_buckets(
        &self,
        kind_codes: &[KindBits],
        text_fields: &[LiteralWord],
        all_spans: Presence,
        scratch: &mut PrefixScratch,
    ) -> WalkOutcome {
        if all_spans == Presence::Present {
            return self.validate_all_spans(scratch);
        }
        for &kind in kind_codes {
            if self.validate_kind_spans(kind, scratch) == WalkOutcome::Fallback {
                return WalkOutcome::Fallback;
            }
        }
        if !text_fields.is_empty() {
            for (field_idx, &word) in self.input.file.field_words.iter().enumerate() {
                if text_fields
                    .binary_search(&LiteralWord(u64::from(word)))
                    .is_ok()
                    && let Ok(code) = u16::try_from(field_idx)
                {
                    let slice = slice_for_extent(
                        &self.input.file.tree[FieldCode::from(code)],
                        self.is_own,
                        self.limit,
                        self.has_embedded,
                    );
                    for &pos in slice {
                        let kind_idx = usize::from(u16::from(
                            ryo_tree::tree_read::types::Element::from((self.input.file.tree, pos))
                                .kind,
                        ));
                        let carriage = self
                            .input
                            .file
                            .text_kinds
                            .get(kind_idx)
                            .copied()
                            .unwrap_or(TextCarriage::Omitted);
                        if TokenReader(self.input.reader)
                            .resolve_text(
                                self.input.file.tree,
                                self.input.file.source,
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
    /// Validate spans across every present `TextCarriage::Carries` kind once per file (cached in `scratch`).
    pub(crate) fn validate_all_spans(&self, scratch: &mut PrefixScratch) -> WalkOutcome {
        let (valid_epoch, invalid_epoch) = if self.is_own == Presence::Present {
            (scratch.all_spans_valid_own, scratch.all_spans_invalid_own)
        } else {
            (
                scratch.all_spans_valid_whole,
                scratch.all_spans_invalid_whole,
            )
        };
        if valid_epoch == self.file_epoch {
            return WalkOutcome::Done;
        }
        if invalid_epoch == self.file_epoch {
            return WalkOutcome::Fallback;
        }
        for kind in self.input.reader.kinds(self.input.file.tree) {
            if self.validate_kind_spans(kind, scratch) == WalkOutcome::Fallback {
                if self.is_own == Presence::Present {
                    scratch.all_spans_invalid_own = self.file_epoch;
                } else {
                    scratch.all_spans_invalid_whole = self.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if self.is_own == Presence::Present {
            scratch.all_spans_valid_own = self.file_epoch;
        } else {
            scratch.all_spans_valid_whole = self.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Validate spans for one `KindBits` bucket, caching per `(kind, is_own)` in `scratch`.
    fn validate_kind_spans(&self, kind: KindBits, scratch: &mut PrefixScratch) -> WalkOutcome {
        let kind_code = usize::from(u16::from(kind));
        if self.input.file.text_kinds.get(kind_code) != Some(&TextCarriage::Carries) {
            return WalkOutcome::Done;
        }
        let (valid_vec, invalid_vec) = if self.is_own == Presence::Present {
            (&mut scratch.spans_valid_own, &mut scratch.spans_invalid_own)
        } else {
            (
                &mut scratch.spans_valid_whole,
                &mut scratch.spans_invalid_whole,
            )
        };
        if valid_vec.get(kind_code).copied() == Some(self.file_epoch) {
            return WalkOutcome::Done;
        }
        if invalid_vec.get(kind_code).copied() == Some(self.file_epoch) {
            return WalkOutcome::Fallback;
        }
        let slice = slice_for_extent(
            &self.input.file.tree[kind],
            self.is_own,
            self.limit,
            self.has_embedded,
        );
        for &pos in slice {
            if TokenReader(self.input.reader)
                .resolve_text(
                    self.input.file.tree,
                    self.input.file.source,
                    pos,
                    TextCarriage::Carries,
                )
                .is_none()
            {
                if invalid_vec.len() <= kind_code {
                    invalid_vec.resize(kind_code + 1, PrefixEpoch(0));
                }
                if let Some(slot) = invalid_vec.get_mut(kind_code) {
                    *slot = self.file_epoch;
                }
                return WalkOutcome::Fallback;
            }
        }
        if valid_vec.len() <= kind_code {
            valid_vec.resize(kind_code + 1, PrefixEpoch(0));
        }
        if let Some(slot) = valid_vec.get_mut(kind_code) {
            *slot = self.file_epoch;
        }
        WalkOutcome::Done
    }
    /// Count visible positions across a pre-resolved `KindBits` slice in O(codes.len()).
    #[inline]
    pub(crate) fn count_codes_postings(&self, codes: &[KindBits]) -> Count {
        let mut total = 0_usize;
        for &kind in codes {
            if self.input.reader.presence_of(self.input.file.tree, kind) == Presence::Absent {
                continue;
            }
            let slice = slice_for_extent(
                &self.input.file.tree[kind],
                self.is_own,
                self.limit,
                self.has_embedded,
            );
            total = total.saturating_add(slice.len());
        }
        Count::from(total)
    }
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    pub(crate) fn eval_guards(
        &self,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome {
        GuardEvalCtx {
            predicates: self.predicates,
            input: self.input,
            is_own: self.is_own,
            limit: self.limit,
            has_embedded: self.has_embedded,
        }
        .eval_pattern_guards(guards, child_counts, regs)
    }
    /// Evaluate one [`ExistentialCheck`] rooted at `host_pos`.
    pub(crate) fn eval_existential_check(
        &self,
        check: &ExistentialCheck,
        host_pos: Position,
        desc_stack: &mut Vec<Position>,
    ) -> EvalOutcome {
        let witness = match self
            .input
            .eval_node_check(&check.host_cond, self.predicates, host_pos)
        {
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
                if u32::from(cur) == 0 || cur >= self.limit {
                    return ProbeOutcome::NotFound;
                }
                let row = ryo_tree::tree_read::types::Element::from((self.input.file.tree, cur));
                if field_is_always(child_field) == Presence::Absent
                    && eval_field_condition(child_field, row.field, self.input.file.field_words)
                        == Presence::Absent
                {
                    return ProbeOutcome::NotFound;
                }
                let parent = row.parent;
                if parent == cur || parent >= self.limit {
                    return ProbeOutcome::NotFound;
                }
                match self.input.eval_node_check(target, self.predicates, parent) {
                    EvalOutcome::Fallback => ProbeOutcome::Fallback,
                    EvalOutcome::NoMatch => ProbeOutcome::NotFound,
                    EvalOutcome::Match => self.eval_probe_steps(rest, parent, desc_stack),
                }
            }
            ProbeStep::ToChild { target } => {
                let mut result = ProbeOutcome::NotFound;
                let _flow = self.for_each_child(cur, |child| {
                    match self.input.eval_node_check(target, self.predicates, child) {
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
                let mut result = ProbeOutcome::NotFound;
                let mut local_stack = std::mem::take(desc_stack);
                let walk_res = self.walk_axis(
                    cur,
                    *direction,
                    domain,
                    ExistsMark::Unmarked,
                    &mut local_stack,
                    |rel| match self.input.eval_node_check(target, self.predicates, rel) {
                        EvalOutcome::Fallback => {
                            result = ProbeOutcome::Fallback;
                            ControlFlow::Break(WalkOutcome::Fallback)
                        }
                        EvalOutcome::NoMatch => ControlFlow::Continue(()),
                        EvalOutcome::Match => match self.eval_probe_steps(rest, rel, desc_stack) {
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
        let tree = self.input.file.tree;
        if u32::from(cur) == 0 || cur >= self.limit {
            return ProbeOutcome::NotFound;
        }
        if field_is_always(self_field) == Presence::Absent
            && eval_field_condition(
                self_field,
                ryo_tree::tree_read::types::Element::from((tree, cur)).field,
                self.input.file.field_words,
            ) == Presence::Absent
        {
            return ProbeOutcome::NotFound;
        }
        let parent = ryo_tree::tree_read::types::Element::from((tree, cur)).parent;
        if parent == cur || parent >= self.limit {
            return ProbeOutcome::NotFound;
        }
        let self_ord = u32::from(ryo_tree::tree_read::types::Element::from((tree, cur)).ordinal);
        let mut result = ProbeOutcome::NotFound;
        let _flow = self.for_each_child(parent, |sib| {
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
            match self.input.eval_node_check(target, self.predicates, sib) {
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
    /// Walk an axis from `start` with `domain` and `exists`, invoking `emit` for each admitted relative.
    pub(crate) fn walk_axis(
        &self,
        start: Position,
        direction: AxisPatternDir,
        domain: &NodeCheck,
        exists: ExistsMark,
        desc_stack: &mut Vec<Position>,
        mut emit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
    ) -> WalkOutcome {
        let tree = self.input.file.tree;
        match direction {
            AxisPatternDir::Parent => {
                if u32::from(start) != 0 && start < self.limit {
                    let parent = ryo_tree::tree_read::types::Element::from((tree, start)).parent;
                    if parent != start && parent < self.limit {
                        match self.input.eval_node_check(domain, self.predicates, parent) {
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
                let flow = self.for_each_child(start, |child| {
                    match self.input.eval_node_check(domain, self.predicates, child) {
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
                    usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements)
                        .max(1);
                let mut cur = start;
                for _ in 0..max_steps {
                    if u32::from(cur) == 0 || cur >= self.limit {
                        break;
                    }
                    let parent = ryo_tree::tree_read::types::Element::from((tree, cur)).parent;
                    if parent == cur || parent >= self.limit {
                        break;
                    }
                    match self.input.eval_node_check(domain, self.predicates, parent) {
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
                if let Some(cand) = self.step_adjacent_sibling(start, direction) {
                    match self.input.eval_node_check(domain, self.predicates, cand) {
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
                self.walk_descendants(start, domain, exists, desc_stack, emit)
            }
        }
    }
    /// Depth-first `Descendant` walk over `ctx.input.file.tree` using reusable `desc_stack`.
    fn walk_descendants(
        &self,
        start: Position,
        domain: &NodeCheck,
        exists: ExistsMark,
        desc_stack: &mut Vec<Position>,
        mut emit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
    ) -> WalkOutcome {
        let base = desc_stack.len();
        desc_stack.push(start);
        let mut outcome = WalkOutcome::Done;
        while desc_stack.len() > base {
            let Some(cur) = desc_stack.pop() else {
                break;
            };
            let flow = self.for_each_child(cur, |child| {
                match self.input.eval_node_check(domain, self.predicates, child) {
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
    /// Exact sibling helper matching `kernels::concepts::axis::service::sibling`.
    fn step_adjacent_sibling(
        &self,
        start: Position,
        direction: AxisPatternDir,
    ) -> Option<Position> {
        let tree = self.input.file.tree;
        if u32::from(start) == 0 || start >= self.limit {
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
    /// Iterate every visible direct `TreeForm::Edges` child of `parent` under `(is_own, limit)`.
    pub(crate) fn for_each_child(
        &self,
        parent: Position,
        mut visit: impl FnMut(Position) -> ControlFlow<WalkOutcome>,
    ) -> ControlFlow<WalkOutcome> {
        let tree = self.input.file.tree;
        if self.has_embedded == Presence::Present && self.is_own == Presence::Absent {
            for child in self.input.reader.child_rows(tree, parent) {
                if u32::from(child) != 0 && child < self.limit {
                    visit(child)?;
                }
            }
        } else {
            for &child in ryo_tree::tree_read::types::Element::from((tree, parent)).children {
                if u32::from(child) != 0
                    && child < self.limit
                    && child != parent
                    && ryo_tree::tree_read::types::Element::from((tree, child)).parent == parent
                {
                    visit(child)?;
                }
            }
        }
        ControlFlow::Continue(())
    }
}
