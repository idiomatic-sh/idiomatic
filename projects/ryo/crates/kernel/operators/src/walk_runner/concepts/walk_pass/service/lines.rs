//! Source line tokenization, line fast-gating, spatial CSR caching, and pure span helpers.

use super::super::constants::{
    ACTIVE_LINES_RETAIN_CAP, ANC_KIND_COUNTS_RETAIN_CAP, CANDIDATES_RETAIN_CAP,
    LEX_BINDINGS_RETAIN_CAP, LEX_DIRECT_ENTRIES_RETAIN_CAP, LEX_DIRECT_TOKS_RETAIN_CAP,
    LEX_FRAME_TOKS_RETAIN_CAP, LEX_FRAMES_RETAIN_CAP, LEX_GROUP_SPANS_RETAIN_CAP,
    LEX_HIT_ANC_RETAIN_CAP, LEX_HIT_BINDINGS_RETAIN_CAP, LEX_HIT_HEADERS_RETAIN_CAP,
    LEX_PENDING_RETAIN_CAP, LEX_REGS_RETAIN_CAP, LEX_SLOT_POS_RETAIN_CAP, LEX_TUPLE_BUF_RETAIN_CAP,
    LEXICAL_TOKENS_RETAIN_CAP, LINE_LIVE_CHUNKS_RETAIN_CAP, LINE_STARTS_RETAIN_CAP,
    LINE_TOKENS_RETAIN_CAP, SPATIAL_CSR_RETAIN_CAP, SPATIAL_SETS_RETAIN_CAP,
    SPATIAL_SPANS_RETAIN_CAP, TOKEN_HITS_RETAIN_CAP,
};
use super::super::types::{
    AdmittedBitset, CachedSpatialSet, KindSpanCsr, LazyBytes, LexExecState, LexStackMark, LexStage,
    MergedUnionId, SpanLen, SpanOffset, SpanRange, SpatialMask, SpatialSetCache, SpatialSpan,
    TokenSpanMatch, WalkPassAsciiByte, WalkPassScratch,
};
use super::local_helpers;
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::matcher::types::AncKindCount;
use crate::direct_match::concepts::program_ir::constants::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDLE_TWICE,
};
use crate::direct_match::concepts::program_ir::schema::{ClauseSpatialRef, SpatialSetId};
use crate::direct_match::concepts::screener::constants::KF_ACTIVE;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, KindFlagBits, SourceBytes};
use crate::direct_match::schema::{CompiledClause, DirectProgram, RuleOrdinal};
use crate::walk_runner::types::ActiveDispatch;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Map node kind flags and token-root overlap state to an `ActiveDispatch` mode.
#[inline]
pub(super) const fn classify_dispatch(
    kf: KindFlagBits,
    tok_match: TokenSpanMatch,
) -> ActiveDispatch {
    match ((kf.0 & KF_ACTIVE) != 0, tok_match) {
        (true, TokenSpanMatch::Overlaps) => ActiveDispatch::Both,
        (true, TokenSpanMatch::None) => ActiveDispatch::NodeOnly,
        (false, TokenSpanMatch::Overlaps) => ActiveDispatch::TokenOnly,
        (false, TokenSpanMatch::None) => ActiveDispatch::ProfileOnly,
    }
}

/// Test whether an ASCII byte is present in `clause.first_byte`'s 128-bit ASCII bitset.
#[inline]
pub(super) fn ascii_mask_contains(clause: &CompiledClause, byte: WalkPassAsciiByte) -> Flag {
    if byte.0 < 128 {
        let word_idx = usize::from(byte.0 >> 6_u8);
        if let Some(&word) = clause.first_byte.get(word_idx)
            && (word & (1_u64 << (byte.0 & 63_u8))) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Slice a byte span out of `src`, returning `WalkError::Library` if out of bounds.
#[inline]
pub(super) fn slice_span(
    src: SourceBytes<'_>,
    span: ByteSpan,
) -> Result<SourceBytes<'_>, WalkError> {
    let lo = usize::try_from(span.start.0).map_err(|_| WalkError::Library)?;
    let hi = usize::try_from(span.end.0).map_err(|_| WalkError::Library)?;
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

/// Test whether any hit header in `headers` matches `cid` (used for `probe_once` resume dedup).
#[inline]
pub(super) fn headers_contain_clause(headers: &[HitHeader], cid: ClauseId) -> Flag {
    for hdr in headers {
        if hdr.clause == cid {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether `node_span` encloses any Phase-1 hit belonging to `rule`.
#[inline]
pub(super) fn span_contains_any_rule_hit(
    node_span: ByteSpan,
    rule: RuleOrdinal,
    active: &ActiveScreenView<'_>,
) -> Flag {
    let rule_hits = active.exclude_rule_hits;
    let idx = rule_hits.partition_point(|hit| {
        hit.rule.0 < rule.0 || (hit.rule.0 == rule.0 && hit.span.start < node_span.start)
    });
    let tail = match rule_hits.get(idx..) {
        Some(slice) => slice,
        None => &[],
    };
    for hit in tail {
        if hit.rule.0 != rule.0 || hit.span.start > node_span.end {
            break;
        }
        if hit.span.end <= node_span.end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether `node_span` encloses any sorted byte span in `tok_spans`.
#[inline]
pub(super) fn span_contains_any_tok(node_span: ByteSpan, tok_spans: &[ByteSpan]) -> Flag {
    let Some(first) = tok_spans.first() else {
        return Flag::Lowered;
    };
    let Some(last) = tok_spans.last() else {
        return Flag::Lowered;
    };
    if node_span.end < first.start || node_span.start > last.end {
        return Flag::Lowered;
    }
    let idx = tok_spans.partition_point(|span| span.start < node_span.start);
    let tail = match tok_spans.get(idx..) {
        Some(slice) => slice,
        None => &[],
    };
    for &span in tail {
        if span.start > node_span.end {
            break;
        }
        if span.end <= node_span.end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Evaluate a line-root clause's fast gate against one line's byte span and slice.
#[inline]
pub(super) fn line_passes_fast_gate(
    program: &DirectProgram,
    cid: ClauseId,
    span: ByteSpan,
    bytes: SourceBytes<'_>,
) -> Flag {
    let Some(&gate) = program.body.fast_gates.get(cid.0) else {
        return Flag::Lowered;
    };
    if bytes.0.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, bytes.0).is_some()
        } else if (gate.flags & FG_NEEDLE_TWICE) != 0 {
            memchr::memchr(gate.needle_a, bytes.0).is_some_and(|pos| {
                bytes
                    .0
                    .get(pos + 1..)
                    .is_some_and(|rest| memchr::memchr(gate.needle_a, rest).is_some())
            })
        } else {
            memchr::memchr(gate.needle_a, bytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = bytes.0.first()
        && byte < 128
        && ascii_mask_contains(clause, WalkPassAsciiByte(byte)) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0
        && local_helpers::needles_ok(&clause.root_needles, bytes) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Build the union kind mask required to collect AST spatial spans for `active_lines`.
pub(super) fn build_spatial_mask(
    program: &DirectProgram,
    active_lines: &[ClauseId],
) -> SpatialMask {
    let mut mask = KindMask::EMPTY;
    let mut active = Flag::Lowered;
    let set_count = program.body.spatial_sets.len();
    if set_count == 0 {
        return SpatialMask { mask, active };
    }
    let mut seen_sets = vec![Flag::Lowered; set_count];
    for &cid in active_lines {
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        let set_idx = match clause.spatial_ref {
            ClauseSpatialRef::None => continue,
            ClauseSpatialRef::Outside(id) | ClauseSpatialRef::Inside(id) => usize::from(id.0),
        };
        if seen_sets.get(set_idx).copied() == Some(Flag::Raised) {
            continue;
        }
        if let Some(slot) = seen_sets.get_mut(set_idx) {
            *slot = Flag::Raised;
        }
        if let Some(kinds) = program.body.spatial_sets.get(set_idx)
            && !kinds.is_empty()
        {
            mask.extend(kinds.iter().copied());
            active = Flag::Raised;
        }
    }
    SpatialMask { mask, active }
}

/// K-way merge pre-sorted non-overlapping per-kind interval lists for `>= 2` present kinds.
fn kway_merge_kind_spans(present_kinds: &[KindBits], by_kind: &KindSpanCsr) -> Vec<ByteSpan> {
    let mut lists: Vec<&[ByteSpan]> = Vec::with_capacity(present_kinds.len());
    let mut total_spans = 0_usize;
    for &kind in present_kinds {
        let spans = by_kind.spans_for(kind);
        if !spans.is_empty() {
            total_spans = total_spans.saturating_add(spans.len());
            lists.push(spans);
        }
    }
    let mut heap: BinaryHeap<Reverse<(Offset, Offset, usize, usize)>> =
        BinaryHeap::with_capacity(lists.len());
    for (list_idx, list) in lists.iter().enumerate() {
        if let Some(&first) = list.first() {
            heap.push(Reverse((first.start, first.end, list_idx, 0_usize)));
        }
    }
    let mut merged: Vec<ByteSpan> = Vec::with_capacity(total_spans);
    while let Some(Reverse((start, end, list_idx, elem_idx))) = heap.pop() {
        if let Some(last) = merged.last_mut()
            && start <= last.end
        {
            if end > last.end {
                last.end = end;
            }
        } else {
            merged.push(ByteSpan { start, end });
        }
        let next_idx = elem_idx + 1;
        if let Some(&next_span) = lists.get(list_idx).and_then(|list| list.get(next_idx)) {
            heap.push(Reverse((
                next_span.start,
                next_span.end,
                list_idx,
                next_idx,
            )));
        }
    }
    merged
}

/// Test whether `line` overlaps any merged span in `spans` via a single `O(log S)` binary search.
#[inline]
fn line_overlaps_spans(line: ByteSpan, spans: &[ByteSpan]) -> Flag {
    let idx = spans.partition_point(|span| span.end <= line.start);
    let overlaps = spans.get(idx).is_some_and(|span| {
        if line.start == line.end {
            span.start <= line.start && line.start < span.end
        } else {
            span.start < line.end && line.start < span.end
        }
    });
    if overlaps {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `line` is fully contained inside the maximally merged union `spans` in `O(log S)`.
#[inline]
fn line_inside_merged_spans(line: ByteSpan, spans: &[ByteSpan]) -> Flag {
    let idx = spans.partition_point(|span| span.end <= line.start);
    let contained = spans.get(idx).is_some_and(|span| {
        if line.start == line.end {
            span.start <= line.start && line.start < span.end
        } else {
            span.start <= line.start && line.end <= span.end
        }
    });
    if contained {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'a> LazyBytes<'a> {
    /// Lazily validate and slice `span` out of `source` at most once per active node.
    #[inline]
    pub(super) fn ensure(
        &mut self,
        source: SourceBytes<'a>,
        span: ByteSpan,
    ) -> Result<SourceBytes<'a>, WalkError> {
        match *self {
            LazyBytes::Loaded(bytes) => Ok(bytes),
            LazyBytes::Unloaded => {
                let bytes = slice_span(source, span)?;
                *self = LazyBytes::Loaded(bytes);
                Ok(bytes)
            }
        }
    }
}

impl AdmittedBitset<'_> {
    /// Return `Flag::Raised` iff any clause ID in `clauses` is active in the admission bitset.
    #[inline]
    pub(super) fn any_live(self, clauses: &[ClauseId]) -> Flag {
        for &cid in clauses {
            if self
                .0
                .get(cid.0 >> 6_u32)
                .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63))) != 0)
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

impl KindSpanCsr {
    /// Reset and rebuild flat CSR storage from `collected` reusing internal scratch capacities.
    pub(super) fn reset_from_collected(&mut self, collected: &[SpatialSpan]) {
        self.ranges = BTreeMap::new();
        self.spans.clear();
        if self.spans.capacity() > SPATIAL_CSR_RETAIN_CAP {
            self.spans.shrink_to(SPATIAL_CSR_RETAIN_CAP);
        }
        self.sorted_scratch.clear();
        if self.sorted_scratch.capacity() > SPATIAL_CSR_RETAIN_CAP {
            self.sorted_scratch.shrink_to(SPATIAL_CSR_RETAIN_CAP);
        }
        if collected.is_empty() {
            return;
        }
        self.sorted_scratch.extend_from_slice(collected);
        self.sorted_scratch
            .sort_unstable_by_key(|entry| (entry.kind, entry.span.start, entry.span.end));
        let mut iter = self.sorted_scratch.drain(..);
        if let Some(first) = iter.next() {
            let mut cur_kind = first.kind;
            let mut run_start = 0_usize;
            self.spans.push(first.span);
            for entry in iter {
                if entry.kind == cur_kind {
                    if let Some(last) = self.spans.last_mut()
                        && entry.span.start <= last.end
                    {
                        if entry.span.end > last.end {
                            last.end = entry.span.end;
                        }
                    } else {
                        self.spans.push(entry.span);
                    }
                } else {
                    let run_len = self.spans.len().saturating_sub(run_start);
                    self.ranges.extend([(
                        cur_kind,
                        SpanRange {
                            start: SpanOffset(run_start),
                            len: SpanLen(run_len),
                        },
                    )]);
                    cur_kind = entry.kind;
                    run_start = self.spans.len();
                    self.spans.push(entry.span);
                }
            }
            let run_len = self.spans.len().saturating_sub(run_start);
            self.ranges.extend([(
                cur_kind,
                SpanRange {
                    start: SpanOffset(run_start),
                    len: SpanLen(run_len),
                },
            )]);
        }
    }

    /// Return whether `kind` has at least one span recorded in this CSR.
    #[inline]
    pub(super) fn contains_kind(&self, kind: KindBits) -> Flag {
        if self.ranges.contains_key(&kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Borrow the sorted non-overlapping span slice for `kind`.
    #[inline]
    pub(super) fn spans_for(&self, kind: KindBits) -> &[ByteSpan] {
        let Some(&range) = self.ranges.get(&kind) else {
            return &[];
        };
        let lo = range.start.0;
        let hi = lo.saturating_add(range.len.0);
        match self.spans.get(lo..hi) {
            Some(slice) => slice,
            None => &[],
        }
    }
}

impl SpatialSetCache {
    /// Reset all cached projections and rebuild CSR storage from `collected` reusing capacities.
    pub(super) fn reset_from_collected(
        &mut self,
        collected: &[SpatialSpan],
        spatial_set_count: Count,
    ) {
        self.by_kind.reset_from_collected(collected);
        self.sets.clear();
        if self.sets.capacity() > SPATIAL_SETS_RETAIN_CAP {
            self.sets.shrink_to(SPATIAL_SETS_RETAIN_CAP);
        }
        self.sets.reserve(spatial_set_count.0);
        for _ in 0..spatial_set_count.0 {
            self.sets.push(CachedSpatialSet::Unbuilt);
        }
        self.merged_index = BTreeMap::new();
        self.merged_unions.clear();
        if self.merged_unions.capacity() > SPATIAL_SETS_RETAIN_CAP {
            self.merged_unions.shrink_to(SPATIAL_SETS_RETAIN_CAP);
        }
    }

    /// Return the lazily resolved non-overlapping spans for `set_id` with zero allocation for 0/1 kinds.
    fn merged_set(&mut self, set_id: SpatialSetId, kinds: &[KindBits]) -> &[ByteSpan] {
        let idx = usize::from(set_id.0);
        if idx >= self.sets.len() {
            return &[];
        }
        let needs_build = matches!(self.sets.get(idx), Some(CachedSpatialSet::Unbuilt));
        if needs_build {
            let mut first = KindBits(0);
            let mut has_first = Flag::Lowered;
            let mut has_multiple = Flag::Lowered;
            for &kind in kinds {
                if self.by_kind.contains_kind(kind) == Flag::Lowered {
                    continue;
                }
                if has_first == Flag::Lowered {
                    first = kind;
                    has_first = Flag::Raised;
                } else if kind != first {
                    has_multiple = Flag::Raised;
                    break;
                } else {
                    // Duplicate of the sole present kind seen so far.
                }
            }
            let resolved = if has_first == Flag::Lowered {
                CachedSpatialSet::Empty
            } else if has_multiple == Flag::Lowered {
                CachedSpatialSet::SingleKind(first)
            } else {
                let mut present: Vec<KindBits> = kinds
                    .iter()
                    .copied()
                    .filter(|&kind| self.by_kind.contains_kind(kind) == Flag::Raised)
                    .collect();
                present.sort_unstable();
                present.dedup();
                let key: Box<[KindBits]> = present.into_boxed_slice();
                let union_id = if let Some(&existing) = self.merged_index.get(&key) {
                    existing
                } else {
                    let built = kway_merge_kind_spans(&key, &self.by_kind);
                    let new_id = MergedUnionId(self.merged_unions.len());
                    self.merged_unions.push(built);
                    self.merged_index.extend([(key, new_id)]);
                    new_id
                };
                CachedSpatialSet::Merged(union_id)
            };
            if let Some(slot) = self.sets.get_mut(idx) {
                *slot = resolved;
            }
        }
        match self.sets.get(idx) {
            Some(CachedSpatialSet::SingleKind(kind)) => self.by_kind.spans_for(*kind),
            Some(CachedSpatialSet::Merged(union_id)) => match self.merged_unions.get(union_id.0) {
                Some(spans) => spans.as_slice(),
                None => &[],
            },
            Some(CachedSpatialSet::Empty | CachedSpatialSet::Unbuilt) | None => &[],
        }
    }

    /// Return the number of materialized multi-kind merged span vectors (test inspection).
    #[cfg(test)]
    pub(super) const fn merged_union_count(&self) -> Count {
        Count(self.merged_unions.len())
    }

    /// Test whether `line` lies strictly outside all spans in `set_id` via a single `O(log S)` search.
    #[inline]
    pub(super) fn line_outside(
        &mut self,
        line: ByteSpan,
        set_id: SpatialSetId,
        kinds: &[KindBits],
    ) -> Flag {
        let spans = self.merged_set(set_id, kinds);
        match line_overlaps_spans(line, spans) {
            Flag::Raised => Flag::Lowered,
            Flag::Lowered => Flag::Raised,
        }
    }

    /// Test whether `line` is fully contained inside `set_id` via a single `O(log S)` search.
    #[inline]
    pub(super) fn line_inside(
        &mut self,
        line: ByteSpan,
        set_id: SpatialSetId,
        kinds: &[KindBits],
    ) -> Flag {
        let spans = self.merged_set(set_id, kinds);
        line_inside_merged_spans(line, spans)
    }
}

impl WalkPassScratch {
    /// Clear and capacity-cap `line_starts` once per file.
    #[inline]
    pub(super) fn clear_line_starts(&mut self) {
        self.line_starts.clear();
        if self.line_starts.capacity() > LINE_STARTS_RETAIN_CAP {
            self.line_starts.shrink_to(LINE_STARTS_RETAIN_CAP);
        }
    }

    /// Clear and capacity-cap `candidates` after node dispatch.
    #[inline]
    pub(super) fn clear_candidates(&mut self) {
        self.candidates.clear();
        if self.candidates.capacity() > CANDIDATES_RETAIN_CAP {
            self.candidates.shrink_to(CANDIDATES_RETAIN_CAP);
        }
    }

    /// Clear and capacity-cap `lexical_tokens` before querying file tokens.
    #[inline]
    pub(super) fn clear_lexical_tokens(&mut self) {
        self.lexical_tokens.0.clear();
        if self.lexical_tokens.0.capacity() > LEXICAL_TOKENS_RETAIN_CAP {
            self.lexical_tokens.0.shrink_to(LEXICAL_TOKENS_RETAIN_CAP);
        }
    }

    /// Clear and capacity-cap reusable per-pass scratch buffers before starting a pass.
    pub(super) fn reset_for_pass(&mut self) {
        self.anc_kind_counts.clear();
        if self.anc_kind_counts.capacity() > ANC_KIND_COUNTS_RETAIN_CAP {
            self.anc_kind_counts.shrink_to(ANC_KIND_COUNTS_RETAIN_CAP);
        }
        self.spatial_spans.clear();
        if self.spatial_spans.capacity() > SPATIAL_SPANS_RETAIN_CAP {
            self.spatial_spans.shrink_to(SPATIAL_SPANS_RETAIN_CAP);
        }
        self.active_lines.clear();
        if self.active_lines.capacity() > ACTIVE_LINES_RETAIN_CAP {
            self.active_lines.shrink_to(ACTIVE_LINES_RETAIN_CAP);
        }
        self.line_tokens.clear();
        if self.line_tokens.capacity() > LINE_TOKENS_RETAIN_CAP {
            self.line_tokens.shrink_to(LINE_TOKENS_RETAIN_CAP);
        }
        self.line_live.cur.clear();
        if self.line_live.cur.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live.cur.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.line_live.prev.clear();
        if self.line_live.prev.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live.prev.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.line_live.next.clear();
        if self.line_live.next.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live.next.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.token_hits.0.clear();
        if self.token_hits.0.capacity() > TOKEN_HITS_RETAIN_CAP {
            self.token_hits.0.shrink_to(TOKEN_HITS_RETAIN_CAP);
        }
        self.clear_lexical_tokens();
        self.clear_candidates();
    }

    /// Clear and capacity-cap reusable lexical VM buffers once per lexical pass.
    pub(super) fn reset_for_lexical_pass(&mut self) {
        self.clear_line_starts();
        self.reset_for_pass();
        self.lex_vm.regs.clear();
        if self.lex_vm.regs.capacity() > LEX_REGS_RETAIN_CAP {
            self.lex_vm.regs.shrink_to(LEX_REGS_RETAIN_CAP);
        }
        self.lex_vm.bindings.clear();
        if self.lex_vm.bindings.capacity() > LEX_BINDINGS_RETAIN_CAP {
            self.lex_vm.bindings.shrink_to(LEX_BINDINGS_RETAIN_CAP);
        }
        self.lex_vm.tuple_buf.clear();
        if self.lex_vm.tuple_buf.capacity() > LEX_TUPLE_BUF_RETAIN_CAP {
            self.lex_vm.tuple_buf.shrink_to(LEX_TUPLE_BUF_RETAIN_CAP);
        }
        self.lex_vm.frames.clear();
        if self.lex_vm.frames.capacity() > LEX_FRAMES_RETAIN_CAP {
            self.lex_vm.frames.shrink_to(LEX_FRAMES_RETAIN_CAP);
        }
        self.lex_vm.frame_toks.clear();
        if self.lex_vm.frame_toks.capacity() > LEX_FRAME_TOKS_RETAIN_CAP {
            self.lex_vm.frame_toks.shrink_to(LEX_FRAME_TOKS_RETAIN_CAP);
        }
        self.lex_vm.group_spans.clear();
        if self.lex_vm.group_spans.capacity() > LEX_GROUP_SPANS_RETAIN_CAP {
            self.lex_vm
                .group_spans
                .shrink_to(LEX_GROUP_SPANS_RETAIN_CAP);
        }
        self.lex_vm.sub_hit_ranges.clear();
        if self.lex_vm.sub_hit_ranges.capacity() > LEX_FRAMES_RETAIN_CAP {
            self.lex_vm.sub_hit_ranges.shrink_to(LEX_FRAMES_RETAIN_CAP);
        }
        self.lex_vm.sub_hit_bindings.clear();
        if self.lex_vm.sub_hit_bindings.capacity() > LEX_BINDINGS_RETAIN_CAP {
            self.lex_vm
                .sub_hit_bindings
                .shrink_to(LEX_BINDINGS_RETAIN_CAP);
        }
        self.lex_vm.slot_pos.clear();
        if self.lex_vm.slot_pos.capacity() > LEX_SLOT_POS_RETAIN_CAP {
            self.lex_vm.slot_pos.shrink_to(LEX_SLOT_POS_RETAIN_CAP);
        }
        self.lex_vm.direct_entries.clear();
        if self.lex_vm.direct_entries.capacity() > LEX_DIRECT_ENTRIES_RETAIN_CAP {
            self.lex_vm
                .direct_entries
                .shrink_to(LEX_DIRECT_ENTRIES_RETAIN_CAP);
        }
        self.lex_vm.direct_toks.0.clear();
        if self.lex_vm.direct_toks.0.capacity() > LEX_DIRECT_TOKS_RETAIN_CAP {
            self.lex_vm
                .direct_toks
                .0
                .shrink_to(LEX_DIRECT_TOKS_RETAIN_CAP);
        }
        self.lex_vm.pending.clear();
        if self.lex_vm.pending.capacity() > LEX_PENDING_RETAIN_CAP {
            self.lex_vm.pending.shrink_to(LEX_PENDING_RETAIN_CAP);
        }
        self.lex_vm.pending_cursor = LexStackMark(0);
        self.lex_vm.exec_state = LexExecState::Idle;
        self.lex_vm.fact_or_idx = LexStackMark(0);
        self.lex_vm.stage = LexStage::FlatTokens;
        self.lex_vm.flat_idx = LexStackMark(0);
        self.lex_vm.tok_idx = LexStackMark(0);
        self.lex_vm.ent_idx = LexStackMark(0);
        self.lex_vm.file_idx = LexStackMark(0);
        self.lex_vm.line_idx = LexStackMark(0);
        self.lex_vm.has_lines = Flag::Lowered;
        self.clear_lexical_hits(
            Count(LEX_HIT_HEADERS_RETAIN_CAP),
            Count(LEX_HIT_BINDINGS_RETAIN_CAP),
            Count(LEX_HIT_ANC_RETAIN_CAP),
        );
    }

    /// Increment per-`KindBits` ancestor counter in `anc_kind_counts` in O(1).
    #[inline]
    pub(super) fn inc_anc_kind(&mut self, kind: KindBits) -> Result<(), WalkError> {
        let kidx = usize::from(u16::from(kind));
        if kidx >= self.anc_kind_counts.len() {
            self.anc_kind_counts.resize(kidx + 1, AncKindCount(0));
        }
        let slot = self
            .anc_kind_counts
            .get_mut(kidx)
            .ok_or(WalkError::Library)?;
        slot.0 = slot.0.checked_add(1).ok_or(WalkError::Library)?;
        Ok(())
    }

    /// Decrement per-`KindBits` ancestor counter in `anc_kind_counts` in O(1).
    #[inline]
    pub(super) fn dec_anc_kind(&mut self, kind: KindBits) -> Result<(), WalkError> {
        let kidx = usize::from(u16::from(kind));
        let slot = self
            .anc_kind_counts
            .get_mut(kidx)
            .ok_or(WalkError::Library)?;
        slot.0 = slot.0.checked_sub(1).ok_or(WalkError::Library)?;
        Ok(())
    }

    /// Split `source` into line-span `SyntaxToken`s handling LF and CRLF endings into `self.line_tokens`.
    pub(super) fn collect_line_tokens(&mut self, source: SourceBytes<'_>) -> Result<(), WalkError> {
        let bytes = source.0;
        let (mut line_start, mut cursor) = (0_usize, 0_usize);
        for pos in memchr::memchr2_iter(b'\n', b'\r', bytes) {
            if pos < cursor {
                continue;
            }
            self.line_tokens
                .push(make_line_token(Count(line_start), Count(pos))?);
            cursor = if bytes.get(pos) == Some(&b'\r') && bytes.get(pos + 1) == Some(&b'\n') {
                pos + 2
            } else {
                pos + 1
            };
            line_start = cursor;
        }
        if line_start < bytes.len() || self.line_tokens.is_empty() {
            self.line_tokens
                .push(make_line_token(Count(line_start), Count(bytes.len()))?);
        }
        Ok(())
    }
}

/// Construct one synthetic line-span `SyntaxToken` covering `[lo..hi)`.
#[inline]
fn make_line_token(lo: Count, hi: Count) -> Result<SyntaxToken, WalkError> {
    let start = u32::try_from(lo.0).map_err(|_| WalkError::Library)?;
    let end = u32::try_from(hi.0).map_err(|_| WalkError::Library)?;
    Ok(SyntaxToken {
        kind: KindBits(0),
        field: FieldCode(0),
        significance: TokenSignificance::Significant,
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
    })
}
