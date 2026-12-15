//! Single-pass kind-dispatched evaluation over `FileTree` CSR without dictionary interning.

use super::types::{CachedRelationExtent, KindBucketSlice, SeededCounts};
use crate::compare::types::LiteralWord;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments as _;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixDispatchOffset, PrefixMatcher, PrefixMatcherId,
    SyntaxPrefixProgram,
};
use crate::prepare::concepts::prefix_anchors::service::build_kind_dispatch;
use crate::run::concepts::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHit, PrefixHitOffset,
    PrefixKindDispatch, PrefixScratch,
};
use crate::run::concepts::prefix_match::service::Scan;
use crate::run::concepts::prefix_match::service::TokenReader;
use crate::run::concepts::prefix_match::service::{
    EvalOutcome, SpanBytes, eval_condition, resolve_span,
};
use crate::run::concepts::prefix_pattern_eval::interface::PatternEvaluation as _;
use crate::run::concepts::prefix_pattern_eval::service::PrefixPass;
use crate::run::types::{NativeExtent, PrefixPassInput, TextCarriage};
use crate::steps::types::RelationInput;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_read::types::Presence;

/// Which matchers participate in a slice pass (`All` on own elements, `WholeOnly` on embedded tail).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtentScope {
    /// Both `Own` and `Whole` matchers inspect elements in this slice.
    All,
    /// Only `Whole` matchers inspect embedded elements past `own_end`.
    WholeOnly,
}

/// Borrowed view over a resolved kind-dispatch CSR table.
struct KindDispatchView<'a> {
    /// CSR offsets indexed by `u16 KindBits`.
    offsets: &'a [PrefixDispatchOffset],
    /// Flat CSR matcher entries.
    entries: &'a [PrefixMatcherId],
}

/// Immutable per-kind context shared across matchers during one fused slice scan.
struct KindSliceCtx<'a, T> {
    /// Syntax prefix program supplying matchers and predicates.
    program: &'a SyntaxPrefixProgram,
    /// Source and reader bound for this pass.
    input: &'a Scan<'a, T>,
    /// Dictionary word for the active kind.
    kind_word: LiteralWord,
    /// Whether elements of the active kind carry text.
    carriage: TextCarriage,
    /// Whether any active matcher on this kind inspects element text or base text.
    any_needs_text: Presence,
    /// Whether any active matcher on this kind inspects raw source spans.
    any_needs_span: Presence,
}

/// Advance `file_epoch` in O(1), clearing `states` and span caches only on 32-bit wraparound.
pub(crate) fn bump_file_epoch(scratch: &mut PrefixScratch) -> PrefixEpoch {
    let next = scratch.file_epoch.0.wrapping_add(1);
    if next == 0 {
        for state in &mut scratch.states {
            state.epoch = PrefixEpoch(0);
        }
        scratch.spans_valid_own.fill(PrefixEpoch(0));
        scratch.spans_invalid_own.fill(PrefixEpoch(0));
        scratch.spans_valid_whole.fill(PrefixEpoch(0));
        scratch.spans_invalid_whole.fill(PrefixEpoch(0));
        scratch.all_spans_valid_own = PrefixEpoch(0);
        scratch.all_spans_invalid_own = PrefixEpoch(0);
        scratch.all_spans_valid_whole = PrefixEpoch(0);
        scratch.all_spans_invalid_whole = PrefixEpoch(0);
        scratch.file_epoch = PrefixEpoch(1);
    } else {
        scratch.file_epoch = PrefixEpoch(next);
    }
    scratch.file_epoch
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

/// Borrow the CSR dispatch table matching `kind_words`, rebuilding worker cache if needed.
fn resolve_dispatch<'a>(
    program: &'a SyntaxPrefixProgram,
    kind_words: &[CellWord],
    cache: &'a mut PrefixKindDispatch,
) -> KindDispatchView<'a> {
    if !program.kind_offsets.is_empty()
        && words_match(&program.kind_words_snapshot, kind_words) == Presence::Present
    {
        return KindDispatchView {
            offsets: &program.kind_offsets,
            entries: &program.kind_entries,
        };
    }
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
    KindDispatchView {
        offsets: &cache.kind_offsets,
        entries: &cache.kind_entries,
    }
}

/// Spill any previously recorded direct hits for `mid` into `multi_hits` and pin `state` to `Multi*`.
fn spill_prior_direct_hits(
    mid: PrefixMatcherId,
    state: &mut MatcherFileState,
    hit_positions: &[Position],
    multi_hits: &mut Vec<PrefixHit>,
) {
    if !matches!(
        state.status,
        MatcherEvalStatus::HitsOwn | MatcherEvalStatus::HitsWhole
    ) {
        return;
    }
    let prev_start = usize::try_from(state.hit_start.0).unwrap_or(0);
    let prev_end = usize::try_from(state.hit_end.0).unwrap_or(0);
    if let Some(prev) = hit_positions.get(prev_start..prev_end) {
        for &position in prev {
            multi_hits.push(PrefixHit {
                matcher: mid,
                position,
            });
        }
    }
    state.status = if state.status == MatcherEvalStatus::HitsOwn {
        MatcherEvalStatus::MultiOwn
    } else {
        MatcherEvalStatus::MultiWhole
    };
}

/// Promote an `Empty*` status to `Multi*` once a hit is staged into `multi_hits`.
const fn mark_multi_staged(status: MatcherEvalStatus) -> MatcherEvalStatus {
    match status {
        MatcherEvalStatus::EmptyOwn | MatcherEvalStatus::MultiOwn => MatcherEvalStatus::MultiOwn,
        MatcherEvalStatus::EmptyWhole | MatcherEvalStatus::MultiWhole => {
            MatcherEvalStatus::MultiWhole
        }
        other @ (MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | MatcherEvalStatus::HitsOwn
        | MatcherEvalStatus::HitsWhole
        | MatcherEvalStatus::AllKindsOwn
        | MatcherEvalStatus::AllKindsWhole
        | MatcherEvalStatus::PendingOwn
        | MatcherEvalStatus::PendingWhole) => other,
    }
}

/// Finalize staged multi-kind/multi-matcher hits into contiguous sorted slices in `hit_positions`.
fn finalize_multi_hits(scratch: &mut PrefixScratch) {
    if scratch.multi_hits.is_empty() {
        return;
    }
    scratch.multi_hits.sort_unstable();
    scratch.multi_hits.dedup();
    for group in scratch
        .multi_hits
        .chunk_by(|lhs, rhs| lhs.matcher == rhs.matcher)
    {
        let Some(first) = group.first() else {
            continue;
        };
        let idx = usize::try_from(first.matcher.0).unwrap_or(usize::MAX);
        let Some(state) = scratch.states.get_mut(idx) else {
            continue;
        };
        if state.status == MatcherEvalStatus::Fallback {
            continue;
        }
        let start_usize = scratch.hit_positions.len();
        for hit in group {
            scratch.hit_positions.push(hit.position);
        }
        if let (Ok(start), Ok(end)) = (
            u32::try_from(start_usize),
            u32::try_from(scratch.hit_positions.len()),
        ) {
            state.hit_start = PrefixHitOffset(start);
            state.hit_end = PrefixHitOffset(end);
            state.status = match state.status {
                MatcherEvalStatus::EmptyOwn
                | MatcherEvalStatus::HitsOwn
                | MatcherEvalStatus::MultiOwn => MatcherEvalStatus::HitsOwn,
                MatcherEvalStatus::EmptyWhole
                | MatcherEvalStatus::HitsWhole
                | MatcherEvalStatus::MultiWhole
                | MatcherEvalStatus::Unevaluated
                | MatcherEvalStatus::Fallback
                | MatcherEvalStatus::AllKindsOwn
                | MatcherEvalStatus::AllKindsWhole
                | MatcherEvalStatus::PendingOwn
                | MatcherEvalStatus::PendingWhole => MatcherEvalStatus::HitsWhole,
            };
        } else {
            scratch.hit_positions.truncate(start_usize);
            state.status = MatcherEvalStatus::Fallback;
        }
    }
    scratch.multi_hits.clear();
}

/// Resolve and cache one relation's [`NativeExtent`] inside `rel_cache`.
fn cached_extent(
    rel: RelationInput,
    rel_cache: &mut [Option<CachedRelationExtent>; 4],
    cached_len: &mut Count,
    resolve_extent: &mut impl FnMut(RelationInput) -> NativeExtent,
) -> NativeExtent {
    let len = usize::from(*cached_len);
    if let Some(entry) = rel_cache
        .get(..len)
        .and_then(|slice| slice.iter().flatten().find(|item| item.relation == rel))
    {
        return entry.extent;
    }
    let ext = resolve_extent(rel);
    if let Some(slot) = rel_cache.get_mut(len) {
        *slot = Some(CachedRelationExtent {
            relation: rel,
            extent: ext,
        });
        *cached_len = Count::from(len + 1);
    }
    ext
}

/// Initialize per-matcher states for `scratch.active_list`, partitioning single-node and pattern matchers.
fn seed_active_states(
    program: &SyntaxPrefixProgram,
    file_epoch: PrefixEpoch,
    mut resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    scratch: &mut PrefixScratch,
) -> SeededCounts {
    if scratch.states.len() < program.matchers.len() {
        scratch
            .states
            .resize(program.matchers.len(), MatcherFileState::default());
    }
    scratch.pattern_active.clear();
    scratch.union_active.clear();
    let mut rel_cache: [Option<CachedRelationExtent>; 4] = [None; 4];
    let mut cached_len = Count::from(0_usize);
    let mut single_nodes = 0_usize;
    let mut patterns = 0_usize;
    let mut unions = 0_usize;
    for &mid in &scratch.active_list {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let Some(matcher) = program.matchers.get(idx) else {
            continue;
        };
        let agreed_extent = crate::run::concepts::prefix_union::service::resolve_matcher_extent(
            program,
            matcher,
            &mut |rel| cached_extent(rel, &mut rel_cache, &mut cached_len, &mut resolve_extent),
        );
        let Some(extent) = agreed_extent else {
            if let Some(mark) = scratch.active_marks.get_mut(idx) {
                *mark = PrefixEpoch(0);
            }
            continue;
        };
        let init_status = match (&matcher.plan, extent) {
            (MatcherPlan::SingleNode { .. }, NativeExtent::Own) => MatcherEvalStatus::EmptyOwn,
            (MatcherPlan::SingleNode { .. }, NativeExtent::Whole) => MatcherEvalStatus::EmptyWhole,
            (_, NativeExtent::Own) => MatcherEvalStatus::PendingOwn,
            (_, NativeExtent::Whole) => MatcherEvalStatus::PendingWhole,
            (_, NativeExtent::Filled) => continue,
        };
        if let Some(slot) = scratch.states.get_mut(idx) {
            *slot = MatcherFileState {
                epoch: file_epoch,
                status: init_status,
                hit_start: PrefixHitOffset(0),
                hit_end: PrefixHitOffset(0),
            };
            match &matcher.plan {
                MatcherPlan::SingleNode { .. } => single_nodes += 1,
                MatcherPlan::TreePattern(_) => {
                    scratch.pattern_active.push(mid);
                    patterns += 1;
                }
                MatcherPlan::Union(_) => {
                    scratch.union_active.push(mid);
                    unions += 1;
                }
            }
        }
    }
    SeededCounts {
        single_nodes: Count::from(single_nodes),
        patterns: Count::from(patterns),
        unions: Count::from(unions),
    }
}

/// Filter active matchers on one kind bucket, settling pure kind-only matchers in O(1).
fn collect_kind_active(
    program: &SyntaxPrefixProgram,
    bucket: &[PrefixMatcherId],
    own_ids: &[Position],
    ids: &[Position],
    scratch: &mut PrefixScratch,
) {
    let active_epoch = scratch.active_epoch;
    scratch.kind_active.clear();
    for &mid in bucket {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        if scratch.active_marks.get(idx).copied() != Some(active_epoch) {
            continue;
        }
        let (Some(matcher), Some(state)) = (program.matchers.get(idx), scratch.states.get_mut(idx))
        else {
            continue;
        };
        if state.status == MatcherEvalStatus::Fallback {
            continue;
        }
        let MatcherPlan::SingleNode { condition, .. } = &matcher.plan else {
            continue;
        };
        if matches!(condition, PrefixCondition::Always) {
            let is_own = matches!(
                state.status,
                MatcherEvalStatus::EmptyOwn | MatcherEvalStatus::AllKindsOwn
            );
            let slice = if is_own { own_ids } else { ids };
            if !slice.is_empty() {
                state.status = if is_own {
                    MatcherEvalStatus::AllKindsOwn
                } else {
                    MatcherEvalStatus::AllKindsWhole
                };
            }
        } else {
            scratch.kind_active.push(mid);
        }
    }
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    super::interface::ActivePass for PrefixPass<'_, I, T>
{
    fn run_active_pass(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        scratch: &mut PrefixScratch,
    ) {
        let input = &Scan::new(self.reader, input);
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::run_active_pass)).into(),
            || {
                let file_epoch = bump_file_epoch(scratch);
                scratch.evaluated_fingerprint = program.fingerprint;
                scratch.hit_positions.clear();
                scratch.multi_hits.clear();
                if program.matchers.is_empty()
                    || scratch.active_list.is_empty()
                    || input.file.kind_words.is_empty()
                {
                    return;
                }
                if input
                    .reader
                    .kinds(input.file.tree)
                    .any(|code| usize::from(u16::from(code)) >= input.file.kind_words.len())
                {
                    return;
                }
                let seeded = seed_active_states(program, file_epoch, resolve_extent, scratch);
                if usize::from(seeded.single_nodes)
                    + usize::from(seeded.patterns)
                    + usize::from(seeded.unions)
                    == 0
                {
                    return;
                }

                let own_end =
                    ryo_tree::tree_read::types::FileSummary::from(input.file.tree).own_end;
                let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
                    < usize::from(
                        ryo_tree::tree_read::types::FileSummary::from(input.file.tree).elements,
                    ) {
                    Presence::Present
                } else {
                    Presence::Absent
                };
                if usize::from(seeded.single_nodes) > 0 {
                    self.scan_kind_buckets(input.file, program, own_end, has_embedded, scratch);
                }
                if usize::from(seeded.patterns) > 0 {
                    self.prescreen_pattern_matchers(
                        program,
                        input.file,
                        own_end,
                        has_embedded,
                        scratch,
                    );
                }
                if usize::from(seeded.unions) > 0 {
                    crate::run::concepts::prefix_union::service::prescreen_union_matchers(
                        program, scratch,
                    );
                }
            },
        );
    }
    /// Scan all present kind buckets with the active single-node matchers.
    fn scan_kind_buckets(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        own_end: Position,
        has_embedded: Presence,
        scratch: &mut PrefixScratch,
    ) {
        let mut dispatch_cache = std::mem::take(&mut scratch.dispatch_cache);
        {
            let dispatch = resolve_dispatch(program, input.kind_words, &mut dispatch_cache);
            let kind_offsets = dispatch.offsets;
            let kind_entries = dispatch.entries;

            for kind in self.reader.kinds(input.tree) {
                let code = usize::from(u16::from(kind));
                let Some(&[off_start, off_end]) = kind_offsets.get(code..code + 2) else {
                    continue;
                };
                if off_start == off_end {
                    continue;
                }
                let (Ok(from), Ok(to)) = (usize::try_from(off_start.0), usize::try_from(off_end.0))
                else {
                    continue;
                };
                let Some(bucket) = kind_entries.get(from..to) else {
                    continue;
                };
                let ids = &input.tree[kind];
                if ids.is_empty() {
                    continue;
                }
                let own_ids = if has_embedded == Presence::Present {
                    let split = ids.partition_point(|pos| *pos < own_end);
                    ids.get(..split).unwrap_or(ids)
                } else {
                    ids
                };
                collect_kind_active(program, bucket, own_ids, ids, scratch);
                if scratch.kind_active.is_empty() {
                    continue;
                }
                let Some(&kind_word) = input.kind_words.get(code) else {
                    continue;
                };
                let carriage = input
                    .text_kinds
                    .get(code)
                    .copied()
                    .unwrap_or(TextCarriage::Omitted);
                self.eval_kind_bucket(
                    input,
                    program,
                    &KindBucketSlice {
                        kind_word: LiteralWord(u64::from(kind_word)),
                        carriage,
                        has_embedded,
                        own_ids,
                        ids,
                    },
                    scratch,
                );
            }
        }
        scratch.dispatch_cache = dispatch_cache;
        finalize_multi_hits(scratch);
    }
    /// Evaluate all non-trivial active matchers gathered in `scratch.kind_active` for one kind bucket.
    fn eval_kind_bucket(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        bucket: &KindBucketSlice<'_>,
        scratch: &mut PrefixScratch,
    ) {
        let mut any_needs_text = Presence::Absent;
        let mut any_needs_span = Presence::Absent;
        let mut any_whole = Presence::Absent;
        for &mid in &scratch.kind_active {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let (Some(matcher), Some(state)) =
                (program.matchers.get(idx), scratch.states.get(idx))
            {
                if let MatcherPlan::SingleNode {
                    reads_base_text,
                    needs_text,
                    needs_span,
                    ..
                } = &matcher.plan
                {
                    if *needs_text == Presence::Present || *reads_base_text == Presence::Present {
                        any_needs_text = Presence::Present;
                    }
                    if *needs_span == Presence::Present {
                        any_needs_span = Presence::Present;
                    }
                }
                if matches!(
                    state.status,
                    MatcherEvalStatus::EmptyWhole
                        | MatcherEvalStatus::HitsWhole
                        | MatcherEvalStatus::MultiWhole
                ) {
                    any_whole = Presence::Present;
                }
            }
        }
        let ctx = KindSliceCtx {
            program,
            input: &Scan::new(self.reader, input),
            kind_word: bucket.kind_word,
            carriage: bucket.carriage,
            any_needs_text,
            any_needs_span,
        };
        if let &[mid] = scratch.kind_active.as_slice() {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let (Some(matcher), Some(state)) =
                (program.matchers.get(idx), scratch.states.get_mut(idx))
            {
                let slice = if matches!(
                    state.status,
                    MatcherEvalStatus::EmptyOwn
                        | MatcherEvalStatus::HitsOwn
                        | MatcherEvalStatus::MultiOwn
                ) {
                    bucket.own_ids
                } else {
                    bucket.ids
                };
                ctx.eval_single_matcher(
                    mid,
                    matcher,
                    slice,
                    state,
                    &mut scratch.hit_positions,
                    &mut scratch.multi_hits,
                );
            }
            return;
        }
        for &mid in &scratch.kind_active {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let Some(state) = scratch.states.get_mut(idx) {
                spill_prior_direct_hits(
                    mid,
                    state,
                    &scratch.hit_positions,
                    &mut scratch.multi_hits,
                );
            }
        }
        if !bucket.own_ids.is_empty() {
            ctx.eval_multi_matchers(
                &scratch.kind_active,
                bucket.own_ids,
                ExtentScope::All,
                &mut scratch.states,
                &mut scratch.multi_hits,
            );
        }
        if bucket.has_embedded == Presence::Present
            && any_whole == Presence::Present
            && bucket.own_ids.len() < bucket.ids.len()
            && let Some(tail) = bucket.ids.get(bucket.own_ids.len()..)
        {
            ctx.eval_multi_matchers(
                &scratch.kind_active,
                tail,
                ExtentScope::WholeOnly,
                &mut scratch.states,
                &mut scratch.multi_hits,
            );
        }
    }
}

impl<T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> KindSliceCtx<'_, T> {
    /// Evaluate multiple active matchers on the same kind in one fused pass over `slice`.
    fn eval_multi_matchers(
        &self,
        active: &[PrefixMatcherId],
        slice: &[Position],
        scope: ExtentScope,
        states: &mut [MatcherFileState],
        multi_hits: &mut Vec<PrefixHit>,
    ) {
        for &pos in slice {
            let text = if self.any_needs_text == Presence::Present {
                TokenReader(self.input.reader).resolve_text(
                    self.input.file.tree,
                    self.input.file.source,
                    pos,
                    self.carriage,
                )
            } else {
                Some(TextBytes::from([].as_slice()))
            };
            let span = if self.any_needs_span == Presence::Present {
                resolve_span(self.input.file.tree, self.input.file.source, pos)
            } else {
                SpanBytes::NoSpan
            };
            for &mid in active {
                let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
                let (Some(matcher), Some(state)) =
                    (self.program.matchers.get(idx), states.get_mut(idx))
                else {
                    continue;
                };
                if state.status == MatcherEvalStatus::Fallback {
                    continue;
                }
                if scope == ExtentScope::WholeOnly
                    && !matches!(
                        state.status,
                        MatcherEvalStatus::EmptyWhole
                            | MatcherEvalStatus::HitsWhole
                            | MatcherEvalStatus::MultiWhole
                    )
                {
                    continue;
                }
                let MatcherPlan::SingleNode {
                    condition,
                    reads_base_text,
                    ..
                } = &matcher.plan
                else {
                    continue;
                };
                if *reads_base_text == Presence::Present && text.is_none() {
                    state.status = MatcherEvalStatus::Fallback;
                    continue;
                }
                match eval_condition(
                    condition,
                    &self.program.predicates,
                    self.kind_word,
                    text,
                    span,
                ) {
                    EvalOutcome::Fallback => state.status = MatcherEvalStatus::Fallback,
                    EvalOutcome::Match => {
                        multi_hits.push(PrefixHit {
                            matcher: mid,
                            position: pos,
                        });
                        state.status = mark_multi_staged(state.status);
                    }
                    EvalOutcome::NoMatch => {}
                }
            }
        }
    }
    /// Evaluate one active matcher over `slice` (single-matcher fast path).
    fn eval_single_matcher(
        &self,
        mid: PrefixMatcherId,
        matcher: &PrefixMatcher,
        slice: &[Position],
        state: &mut MatcherFileState,
        hit_positions: &mut Vec<Position>,
        multi_hits: &mut Vec<PrefixHit>,
    ) {
        if slice.is_empty() {
            return;
        }
        let MatcherPlan::SingleNode {
            required_kinds,
            condition,
            reads_base_text,
            ..
        } = &matcher.plan
        else {
            return;
        };
        let direct_hits = required_kinds.len() == 1
            && matches!(
                state.status,
                MatcherEvalStatus::EmptyOwn | MatcherEvalStatus::EmptyWhole
            );
        if !direct_hits {
            spill_prior_direct_hits(mid, state, hit_positions, multi_hits);
        }
        let hit_start = hit_positions.len();
        for &pos in slice {
            let text = if self.any_needs_text == Presence::Present {
                TokenReader(self.input.reader).resolve_text(
                    self.input.file.tree,
                    self.input.file.source,
                    pos,
                    self.carriage,
                )
            } else {
                Some(TextBytes::from([].as_slice()))
            };
            if *reads_base_text == Presence::Present && text.is_none() {
                if direct_hits {
                    hit_positions.truncate(hit_start);
                }
                state.status = MatcherEvalStatus::Fallback;
                return;
            }
            let span = if self.any_needs_span == Presence::Present {
                resolve_span(self.input.file.tree, self.input.file.source, pos)
            } else {
                SpanBytes::NoSpan
            };
            match eval_condition(
                condition,
                &self.program.predicates,
                self.kind_word,
                text,
                span,
            ) {
                EvalOutcome::Fallback => {
                    if direct_hits {
                        hit_positions.truncate(hit_start);
                    }
                    state.status = MatcherEvalStatus::Fallback;
                    return;
                }
                EvalOutcome::Match => {
                    if direct_hits {
                        hit_positions.push(pos);
                    } else {
                        multi_hits.push(PrefixHit {
                            matcher: mid,
                            position: pos,
                        });
                        state.status = mark_multi_staged(state.status);
                    }
                }
                EvalOutcome::NoMatch => {}
            }
        }
        if direct_hits && hit_positions.len() > hit_start {
            if let (Ok(start), Ok(end)) =
                (u32::try_from(hit_start), u32::try_from(hit_positions.len()))
            {
                state.hit_start = PrefixHitOffset(start);
                state.hit_end = PrefixHitOffset(end);
                state.status = match state.status {
                    MatcherEvalStatus::EmptyOwn => MatcherEvalStatus::HitsOwn,
                    MatcherEvalStatus::EmptyWhole
                    | MatcherEvalStatus::Unevaluated
                    | MatcherEvalStatus::Fallback
                    | MatcherEvalStatus::HitsOwn
                    | MatcherEvalStatus::HitsWhole
                    | MatcherEvalStatus::MultiOwn
                    | MatcherEvalStatus::MultiWhole
                    | MatcherEvalStatus::AllKindsOwn
                    | MatcherEvalStatus::AllKindsWhole
                    | MatcherEvalStatus::PendingOwn
                    | MatcherEvalStatus::PendingWhole => MatcherEvalStatus::HitsWhole,
                };
            } else {
                hit_positions.truncate(hit_start);
                state.status = MatcherEvalStatus::Fallback;
            }
        }
    }
}
