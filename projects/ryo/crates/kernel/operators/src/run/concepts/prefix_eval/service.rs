//! Single-pass kind-dispatched evaluation over `FileTree` CSR without dictionary interning.
use super::interface::{ActivePassServicePort, PrefixEvalServicePort};
use super::types::{
    CachedRelationExtent, ExtentScope, KindBucketSlice, KindDispatchView, KindSlice, KindState,
    SeededCounts,
};
use crate::compare::types::LiteralWord;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHit, PrefixHitOffset,
    PrefixKindDispatch, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::prepare::concepts::prefix_anchors::service as prefix_anchors;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_match::types::EvalOutcome;
use crate::run::concepts::prefix_match::types::{ConditionInput, SpanBytes};
use crate::run::concepts::prefix_pattern_eval::interface::{
    PatternFileServicePort as _, PrefixPatternEvalServicePort,
};
use crate::run::concepts::prefix_pattern_eval::types::PatternState;
use crate::run::concepts::prefix_union::interface::{
    PrefixExtentServicePort as _, PrefixUnionServicePort,
};
use crate::run::concepts::prefix_union::types::UnionState;
use crate::run::types::{NativeExtent, PrefixPassInput, TextCarriage};
use crate::steps::types::RelationInput;
use MatcherEvalStatus::{EmptyOwn, HitsOwn, MultiOwn};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::Element;
use ryo_tree::tree_read::types::{FileSummary, Presence};

/// Advance `file_epoch` in O(1), clearing `states` and span caches only on 32-bit wraparound.
pub(crate) fn bump_file_epoch(scratch: &mut PrefixScratch) -> PrefixEpoch {
    let next = scratch.file_epoch.0.wrapping_add(1);
    if next == 0 {
        for state in &mut scratch.states {
            state.epoch = PrefixEpoch(0);
        }
        scratch.span_epochs.spans_valid_own.fill(PrefixEpoch(0));
        scratch.span_epochs.spans_invalid_own.fill(PrefixEpoch(0));
        scratch.span_epochs.spans_valid_whole.fill(PrefixEpoch(0));
        scratch.span_epochs.spans_invalid_whole.fill(PrefixEpoch(0));
        scratch.span_epochs.all_spans_valid_own = PrefixEpoch(0);
        scratch.span_epochs.all_spans_invalid_own = PrefixEpoch(0);
        scratch.span_epochs.all_spans_valid_whole = PrefixEpoch(0);
        scratch.span_epochs.all_spans_invalid_whole = PrefixEpoch(0);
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
        prefix_anchors::build_kind_dispatch(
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
    if !matches!(state.status, HitsOwn | MatcherEvalStatus::HitsWhole) {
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
    state.status = if state.status == HitsOwn {
        MultiOwn
    } else {
        MatcherEvalStatus::MultiWhole
    };
}

/// Promote an `Empty*` status to `Multi*` once a hit is staged into `multi_hits`.
const fn mark_multi_staged(status: MatcherEvalStatus) -> MatcherEvalStatus {
    match status {
        EmptyOwn | MultiOwn => MultiOwn,
        MatcherEvalStatus::EmptyWhole | MatcherEvalStatus::MultiWhole => {
            MatcherEvalStatus::MultiWhole
        }
        other @ (MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | HitsOwn
        | MatcherEvalStatus::HitsWhole
        | MatcherEvalStatus::AllKindsOwn
        | MatcherEvalStatus::AllKindsWhole
        | MatcherEvalStatus::PendingOwn
        | MatcherEvalStatus::PendingWhole) => other,
    }
}

/// Finalize staged multi-kind/multi-matcher hits into contiguous sorted slices in `hit_positions`.
fn finalize_multi_hits(file: &mut KindState<'_>) {
    if file.multi_hits.is_empty() {
        return;
    }
    file.multi_hits.sort_unstable();
    file.multi_hits.dedup();
    for group in file
        .multi_hits
        .chunk_by(|lhs, rhs| lhs.matcher == rhs.matcher)
    {
        let Some(first) = group.first() else {
            continue;
        };
        let idx = usize::try_from(first.matcher.0).unwrap_or(usize::MAX);
        let Some(state) = file.states.get_mut(idx) else {
            continue;
        };
        if state.status == MatcherEvalStatus::Fallback {
            continue;
        }
        let start_usize = file.hit_positions.len();
        for hit in group {
            file.hit_positions.push(hit.position);
        }
        if let (Ok(start), Ok(end)) = (
            u32::try_from(start_usize),
            u32::try_from(file.hit_positions.len()),
        ) {
            state.hit_start = PrefixHitOffset(start);
            state.hit_end = PrefixHitOffset(end);
            state.status = match state.status {
                EmptyOwn | HitsOwn | MultiOwn => HitsOwn,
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
            file.hit_positions.truncate(start_usize);
            state.status = MatcherEvalStatus::Fallback;
        }
    }
    file.multi_hits.clear();
}

/// Filter active matchers on one kind bucket, settling pure kind-only matchers in O(1).
fn collect_kind_active(
    program: &SyntaxPrefixProgram,
    bucket: &[PrefixMatcherId],
    own_ids: &[Position],
    ids: &[Position],
    file: &mut KindState<'_>,
) {
    let active_epoch = file.active_epoch;
    file.kind_active.clear();
    for &mid in bucket {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        if file.active_marks.get(idx).copied() != Some(active_epoch) {
            continue;
        }
        let (Some(matcher), Some(state)) = (program.matchers.get(idx), file.states.get_mut(idx))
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
            let is_own = matches!(state.status, EmptyOwn | MatcherEvalStatus::AllKindsOwn);
            let slice = if is_own { own_ids } else { ids };
            if !slice.is_empty() {
                state.status = if is_own {
                    MatcherEvalStatus::AllKindsOwn
                } else {
                    MatcherEvalStatus::AllKindsWhole
                };
            }
        } else {
            file.kind_active.push(mid);
        }
    }
}

/// Scans active syntax matchers in a single pass.
#[derive(Clone)]
pub(super) struct PrefixEvalService<I, M, P, U> {
    /// Worker recorder.
    instruments: I,
    /// Syntax operations for this worker.
    pass: M,
    /// Evaluation of deferred patterns.
    patterns: P,
    /// Branch agreement and post-scan settlement for the selected union policy.
    unions: U,
}
impl<I, M, P, U> PrefixEvalService<I, M, P, U>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, pass: M, patterns: P, unions: U) -> Self {
        Self {
            instruments,
            pass,
            patterns,
            unions,
        }
    }
}

impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    U: PrefixUnionServicePort,
> PrefixEvalServicePort for PrefixEvalService<I, M, P, U>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Active<'a, F>
        = ActivePassService<'a, I, Self, F>
    where
        Self: 'a,
        F: FnMut(RelationInput) -> NativeExtent + 'a;
}

/// Exclusive active matcher state and the relation visibility source for one pass.
pub(super) struct ActivePassService<'a, I, A, F> {
    /// Recorder supplied by the chosen scan policy.
    instruments: &'a I,
    /// Configured scan policy.
    owner: &'a A,
    /// File-local outcomes and cache.
    file: &'a mut PrefixScratch,
    /// Extent provider shared across every matcher.
    resolve_extent: F,
}
impl<'a, I: Instruments, A, F> ActivePassService<'a, I, A, F> {
    /// Bind the scan, recorder and resolver for the active file.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a A,
        file: &'a mut PrefixScratch,
        resolve_extent: F,
    ) -> Self {
        Self {
            instruments,
            owner,
            file,
            resolve_extent,
        }
    }
}
impl<'a, I: Instruments, A: PrefixEvalServicePort<Kit = I>, F>
    From<(&'a A, &'a mut PrefixScratch, F)> for ActivePassService<'a, I, A, F>
{
    fn from((owner, file, resolve_extent): (&'a A, &'a mut PrefixScratch, F)) -> Self {
        Self::new(owner.observer(), owner, file, resolve_extent)
    }
}
impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    U: PrefixUnionServicePort,
    F: FnMut(RelationInput) -> NativeExtent,
> ActivePassServicePort for ActivePassService<'_, I, PrefixEvalService<I, M, P, U>, F>
{
    fn run_active_pass(mut self, program: &SyntaxPrefixProgram, input: &PrefixPassInput<'_>) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::run_active_pass)).into(),
            || {
                let file_epoch = bump_file_epoch(self.file);
                self.file.evaluated_fingerprint = program.fingerprint;
                self.file.hit_positions.clear();
                self.file.multi_hits.clear();
                if program.matchers.is_empty()
                    || self.file.active_list.is_empty()
                    || input.kind_words.is_empty()
                {
                    return;
                }
                if self
                    .owner
                    .pass
                    .reader()
                    .kinds(input.tree)
                    .any(|code| usize::from(u16::from(code)) >= input.kind_words.len())
                {
                    return;
                }
                let seeded = self.seed_active_states(program, file_epoch);
                let scratch = &mut *self.file;
                if usize::from(seeded.single_nodes)
                    + usize::from(seeded.patterns)
                    + usize::from(seeded.unions)
                    == 0
                {
                    return;
                }

                let own_end = FileSummary::from(input.tree).own_end;
                let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
                    < usize::from(FileSummary::from(input.tree).elements)
                {
                    Presence::Present
                } else {
                    Presence::Absent
                };
                if usize::from(seeded.single_nodes) > 0 {
                    self.owner.scan_kind_buckets(
                        input,
                        program,
                        own_end,
                        has_embedded,
                        &mut KindState::from(&mut *scratch),
                    );
                }
                if usize::from(seeded.patterns) > 0 {
                    P::File::from((&self.owner.patterns, &mut PatternState::from(&mut *scratch)))
                        .prescreen_pattern_matchers(program, input, own_end, has_embedded);
                }
                if usize::from(seeded.unions) > 0 {
                    self.owner
                        .unions
                        .prescreen_union_matchers(program, UnionState::from(scratch));
                }
            },
        );
    }
}
impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    U: PrefixUnionServicePort,
    F: FnMut(RelationInput) -> NativeExtent,
> ActivePassService<'_, I, PrefixEvalService<I, M, P, U>, F>
{
    /// Initialize per-matcher states for `scratch.active_list`, partitioning single-node and pattern matchers.
    fn seed_active_states(
        &mut self,
        program: &SyntaxPrefixProgram,
        file_epoch: PrefixEpoch,
    ) -> SeededCounts {
        let scratch = &mut *self.file;
        if scratch.states.len() < program.matchers.len() {
            scratch
                .states
                .resize(program.matchers.len(), MatcherFileState::default());
        }
        scratch.pattern_active.clear();
        scratch.union_active.clear();
        let mut rel_cache: [Option<CachedRelationExtent>; 4] = [None; 4];
        let mut cached_len = Count::from(0_usize);
        let mut extents = U::Extents::from(|rel| {
            let len = usize::from(cached_len);
            if let Some(entry) = rel_cache
                .get(..len)
                .and_then(|slice| slice.iter().flatten().find(|item| item.relation == rel))
            {
                return entry.extent;
            }
            let ext = (self.resolve_extent)(rel);
            if let Some(slot) = rel_cache.get_mut(len) {
                *slot = Some(CachedRelationExtent {
                    relation: rel,
                    extent: ext,
                });
                cached_len = Count::from(len + 1);
            }
            ext
        });
        let mut single_nodes = 0_usize;
        let mut patterns = 0_usize;
        let mut unions = 0_usize;
        for &mid in &scratch.active_list {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            let Some(matcher) = program.matchers.get(idx) else {
                continue;
            };
            let agreed_extent = extents.resolve_matcher_extent(program, matcher);
            let PrefixResolution::Ready(extent) = agreed_extent else {
                if let Some(mark) = scratch.active_marks.get_mut(idx) {
                    *mark = PrefixEpoch(0);
                }
                continue;
            };
            let init_status = match (&matcher.plan, extent) {
                (MatcherPlan::SingleNode { .. }, NativeExtent::Own) => EmptyOwn,
                (MatcherPlan::SingleNode { .. }, NativeExtent::Whole) => {
                    MatcherEvalStatus::EmptyWhole
                }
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
}
impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    U: PrefixUnionServicePort,
> PrefixEvalService<I, M, P, U>
{
    /// Scan all present kind buckets with the active single-node matchers.
    fn scan_kind_buckets(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        own_end: Position,
        has_embedded: Presence,
        file: &mut KindState<'_>,
    ) {
        let mut dispatch_cache = std::mem::take(file.dispatch_cache);
        {
            let dispatch = resolve_dispatch(program, input.kind_words, &mut dispatch_cache);
            let kind_offsets = dispatch.offsets;
            let kind_entries = dispatch.entries;

            for kind in self.pass.reader().kinds(input.tree) {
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
                collect_kind_active(program, bucket, own_ids, ids, file);
                if file.kind_active.is_empty() {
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
                    file,
                );
            }
        }
        *file.dispatch_cache = dispatch_cache;
        finalize_multi_hits(file);
    }
    /// Evaluate all non-trivial active matchers gathered in `scratch.kind_active` for one kind bucket.
    fn eval_kind_bucket(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        bucket: &KindBucketSlice<'_>,
        file: &mut KindState<'_>,
    ) {
        let mut any_needs_text = Presence::Absent;
        let mut any_needs_span = Presence::Absent;
        let mut any_whole = Presence::Absent;
        for &mid in file.kind_active.iter() {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let (Some(matcher), Some(state)) = (program.matchers.get(idx), file.states.get(idx))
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
        let active = KindSlice {
            program,
            input,
            kind_word: bucket.kind_word,
            carriage: bucket.carriage,
            any_needs_text,
            any_needs_span,
        };
        let ctx = KindSliceCtx::new(&self.pass, active);
        if let &[mid] = file.kind_active.as_slice() {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let (Some(matcher), Some(state)) =
                (program.matchers.get(idx), file.states.get_mut(idx))
            {
                let slice = if matches!(state.status, EmptyOwn | HitsOwn | MultiOwn) {
                    bucket.own_ids
                } else {
                    bucket.ids
                };
                ctx.eval_single_matcher(
                    mid,
                    matcher,
                    slice,
                    state,
                    file.hit_positions,
                    file.multi_hits,
                );
            }
            return;
        }
        for &mid in file.kind_active.iter() {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            if let Some(state) = file.states.get_mut(idx) {
                spill_prior_direct_hits(mid, state, file.hit_positions, file.multi_hits);
            }
        }
        if !bucket.own_ids.is_empty() {
            ctx.eval_multi_matchers(
                file.kind_active,
                bucket.own_ids,
                ExtentScope::All,
                file.states,
                file.multi_hits,
            );
        }
        if bucket.has_embedded == Presence::Present
            && any_whole == Presence::Present
            && bucket.own_ids.len() < bucket.ids.len()
            && let Some(tail) = bucket.ids.get(bucket.own_ids.len()..)
        {
            ctx.eval_multi_matchers(
                file.kind_active,
                tail,
                ExtentScope::WholeOnly,
                file.states,
                file.multi_hits,
            );
        }
    }
}

/// Evaluator for one dispatch slice.
struct KindSliceCtx<'a, M> {
    /// Measured syntax operations for this file.
    pass: &'a M,
    /// Borrowed kind-specific input.
    slice: KindSlice<'a>,
}
impl<'a, M: PrefixMatchServicePort> KindSliceCtx<'a, M> {
    /// Borrow one active bucket for dispatch.
    pub(super) const fn new(pass: &'a M, slice: KindSlice<'a>) -> Self {
        Self { pass, slice }
    }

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
            let text = if self.slice.any_needs_text == Presence::Present {
                self.pass.resolve_text(
                    self.slice.input.tree,
                    self.slice.input.source,
                    pos,
                    self.slice.carriage,
                )
            } else {
                Ok(TextBytes::from([].as_slice()))
            };
            let span = if self.slice.any_needs_span == Presence::Present {
                SpanBytes::from((
                    Element::from((self.slice.input.tree, pos)).span,
                    self.slice.input.source,
                ))
            } else {
                SpanBytes::NoSpan
            };
            for &mid in active {
                let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
                let (Some(matcher), Some(state)) =
                    (self.slice.program.matchers.get(idx), states.get_mut(idx))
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
                if *reads_base_text == Presence::Present && text.is_err() {
                    state.status = MatcherEvalStatus::Fallback;
                    continue;
                }
                match EvalOutcome::from(ConditionInput {
                    cond: condition,
                    predicates: &self.slice.program.predicates,
                    kind_word: self.slice.kind_word,
                    text: &text,
                    span,
                }) {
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
            && matches!(state.status, EmptyOwn | MatcherEvalStatus::EmptyWhole);
        if !direct_hits {
            spill_prior_direct_hits(mid, state, hit_positions, multi_hits);
        }
        let hit_start = hit_positions.len();
        for &pos in slice {
            let text = if self.slice.any_needs_text == Presence::Present {
                self.pass.resolve_text(
                    self.slice.input.tree,
                    self.slice.input.source,
                    pos,
                    self.slice.carriage,
                )
            } else {
                Ok(TextBytes::from([].as_slice()))
            };
            if *reads_base_text == Presence::Present && text.is_err() {
                if direct_hits {
                    hit_positions.truncate(hit_start);
                }
                state.status = MatcherEvalStatus::Fallback;
                return;
            }
            let span = if self.slice.any_needs_span == Presence::Present {
                SpanBytes::from((
                    Element::from((self.slice.input.tree, pos)).span,
                    self.slice.input.source,
                ))
            } else {
                SpanBytes::NoSpan
            };
            match EvalOutcome::from(ConditionInput {
                cond: condition,
                predicates: &self.slice.program.predicates,
                kind_word: self.slice.kind_word,
                text: &text,
                span,
            }) {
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
                    EmptyOwn => HitsOwn,
                    MatcherEvalStatus::EmptyWhole
                    | MatcherEvalStatus::Unevaluated
                    | MatcherEvalStatus::Fallback
                    | HitsOwn
                    | MatcherEvalStatus::HitsWhole
                    | MultiOwn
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
