//! Source line tokenization, line fast-gating, and O(S log S) AST spatial containment filtering
//! for `line` roots.
//!
//! Spans are sorted once globally and stored in a flat contiguous CSR arena indexed by `KindBits`
//! (`O(S)` storage, zero per-kind heap vectors). Whenever an active `SpatialSetId` is probed by a
//! candidate line, its constituent per-kind sorted interval slices are k-way merged ONCE into a
//! single sorted non-overlapping union and cached for the file, reducing every candidate line
//! containment check (`Outside` or `Inside`) to a single `O(log S)` binary search.

use super::super::types::{SpatialMask, SpatialSpan};
use super::ascii_mask_contains;
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDLE_TWICE,
    SpatialSetId,
};
use crate::direct_match::schema::{ClauseId, DirectProgram, RuleOrdinal, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Test whether `node_span` encloses any Phase-1 hit belonging to `rule`.
#[inline]
pub(super) fn span_contains_any_rule_hit(
    node_span: ByteSpan,
    rule: RuleOrdinal,
    rule_hits: &[(RuleOrdinal, ByteSpan)],
) -> Flag {
    let idx = rule_hits.partition_point(|&(hit_rule, span)| {
        hit_rule.0 < rule.0 || (hit_rule.0 == rule.0 && span.start < node_span.start)
    });
    let tail = match rule_hits.get(idx..) {
        Some(slice) => slice,
        None => &[],
    };
    for &(hit_rule, span) in tail {
        if hit_rule.0 != rule.0 || span.start > node_span.end {
            break;
        }
        if span.end <= node_span.end {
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

/// Test whether any compiled literal pattern in a disjunction appears in `hay`.
#[inline]
fn any_line_needle_in(patterns: &[CompiledNeedle], hay: &[u8]) -> Flag {
    for pattern in patterns {
        let hit = match pattern {
            CompiledNeedle::Empty => true,
            CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay).is_some(),
            CompiledNeedle::NonAscii => !hay.is_ascii(),
            CompiledNeedle::Finder(_, finder) => finder.is_match(hay) == Flag::Raised,
        };
        if hit {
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
    bytes: &[u8],
) -> Flag {
    let Some(&gate) = program.body.fast_gates.get(cid.0) else {
        return Flag::Lowered;
    };
    if bytes.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, bytes).is_some()
        } else if (gate.flags & FG_NEEDLE_TWICE) != 0 {
            memchr::memchr(gate.needle_a, bytes).is_some_and(|pos| {
                bytes
                    .get(pos + 1..)
                    .is_some_and(|rest| memchr::memchr(gate.needle_a, rest).is_some())
            })
        } else {
            memchr::memchr(gate.needle_a, bytes).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = bytes.first()
        && byte < 128
        && ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0 {
        for RequiredNeedle::AnyOf(patterns) in &clause.root_needles {
            if any_line_needle_in(patterns, bytes) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Flat contiguous range `(start, len)` indexing into `KindSpanCsr::spans`.
#[derive(Clone, Copy)]
struct SpanRange {
    /// Inclusive start offset into `KindSpanCsr::spans`.
    start: u32,
    /// Number of merged spans for this kind.
    len: u32,
}

/// Maximum retained capacity for reusable CSR spatial span buffers across files.
const SPATIAL_CSR_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for reusable `SpatialSetCache` slots across files.
const SPATIAL_SETS_RETAIN_CAP: usize = 128;

/// Flat CSR storage of per-kind sorted, non-overlapping AST byte spans (`O(S)` contiguous memory).
struct KindSpanCsr {
    /// Reusable sorting scratch avoiding per-file `Vec` allocation.
    sorted_scratch: Vec<(KindBits, ByteSpan)>,
    /// Map from present `KindBits` to its contiguous slice range inside `spans`.
    ranges: BTreeMap<KindBits, SpanRange>,
    /// Flat contiguous arena storing all merged per-kind spans back-to-back.
    spans: Vec<ByteSpan>,
}

impl KindSpanCsr {
    /// Construct an empty reusable CSR with zero eager heap allocations.
    const fn empty() -> Self {
        Self {
            sorted_scratch: Vec::new(),
            ranges: BTreeMap::new(),
            spans: Vec::new(),
        }
    }

    /// Reset and rebuild flat CSR storage from `collected` reusing internal scratch capacities.
    fn reset_from_collected(&mut self, collected: &[SpatialSpan]) {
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
        self.sorted_scratch
            .extend(collected.iter().map(|entry| (entry.kind, entry.span)));
        self.sorted_scratch
            .sort_unstable_by_key(|&(kind, span)| (kind, span.start, span.end));
        let mut iter = self.sorted_scratch.drain(..);
        if let Some((mut cur_kind, first_span)) = iter.next() {
            let mut run_start = 0_usize;
            self.spans.push(first_span);
            for (kind, span) in iter {
                if kind == cur_kind {
                    if let Some(last) = self.spans.last_mut()
                        && span.start <= last.end
                    {
                        if span.end > last.end {
                            last.end = span.end;
                        }
                    } else {
                        self.spans.push(span);
                    }
                } else {
                    let run_len = self.spans.len().saturating_sub(run_start);
                    self.ranges.extend([(
                        cur_kind,
                        SpanRange {
                            start: u32::try_from(run_start).unwrap_or(u32::MAX),
                            len: u32::try_from(run_len).unwrap_or(u32::MAX),
                        },
                    )]);
                    cur_kind = kind;
                    run_start = self.spans.len();
                    self.spans.push(span);
                }
            }
            let run_len = self.spans.len().saturating_sub(run_start);
            self.ranges.extend([(
                cur_kind,
                SpanRange {
                    start: u32::try_from(run_start).unwrap_or(u32::MAX),
                    len: u32::try_from(run_len).unwrap_or(u32::MAX),
                },
            )]);
        }
    }

    /// Return whether `kind` has at least one span recorded in this CSR.
    #[inline]
    fn contains_kind(&self, kind: KindBits) -> Flag {
        if self.ranges.contains_key(&kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Borrow the sorted non-overlapping span slice for `kind`.
    #[inline]
    fn spans_for(&self, kind: KindBits) -> &[ByteSpan] {
        let Some(&range) = self.ranges.get(&kind) else {
            return &[];
        };
        let lo = usize::try_from(range.start).unwrap_or(0);
        let hi = lo.saturating_add(usize::try_from(range.len).unwrap_or(0));
        match self.spans.get(lo..hi) {
            Some(slice) => slice,
            None => &[],
        }
    }
}

/// Closed lazy cache slot for one `SpatialSetId`'s active AST byte spans.
enum CachedSpatialSet {
    /// Active kind projection has not been requested by any candidate line yet.
    Unbuilt,
    /// None of the set's kinds appear in this file (zero allocation).
    Empty,
    /// Exactly one kind from the set is present in this file; borrow from `by_kind` zero-copy.
    SingleKind(KindBits),
    /// Two or more distinct kinds are present; index into deduplicated `merged_unions`.
    Merged(usize),
}

/// Per-file spatial containment cache combining flat CSR per-kind spans with zero-copy
/// single-kind projections and canonical-subset-deduplicated k-way merged interval unions.
pub(in super::super) struct SpatialSetCache {
    /// Flat CSR per-kind sorted non-overlapping AST spans (`O(S)` contiguous storage).
    by_kind: KindSpanCsr,
    /// Lazily resolved projections indexed by `SpatialSetId`.
    sets: Vec<CachedSpatialSet>,
    /// Canonical sorted present-kind subset (`len >= 2`) -> index into `merged_unions`.
    merged_index: BTreeMap<Box<[KindBits]>, usize>,
    /// Deduplicated k-way merged interval unions for active subsets of `>= 2` kinds.
    merged_unions: Vec<Vec<ByteSpan>>,
}

/// Split `source` into line-span `SyntaxToken`s handling LF and CRLF endings, appending into `out`.
pub(super) fn collect_line_tokens_into(source: SourceBytes<'_>, out: &mut Vec<SyntaxToken>) {
    let bytes = source.0;
    let push_line = |tokens: &mut Vec<SyntaxToken>, lo: Count, hi: Count| {
        tokens.push(SyntaxToken {
            kind: KindBits(0),
            field: FieldCode(0),
            significance: TokenSignificance::Significant,
            span: ByteSpan {
                start: Offset(u32::try_from(lo.0).unwrap_or(u32::MAX)),
                end: Offset(u32::try_from(hi.0).unwrap_or(u32::MAX)),
            },
        });
    };
    let (mut line_start, mut cursor) = (0_usize, 0_usize);
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes) {
        if pos < cursor {
            continue;
        }
        push_line(out, Count(line_start), Count(pos));
        cursor = if bytes.get(pos) == Some(&b'\r') && bytes.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
        line_start = cursor;
    }
    if line_start < bytes.len() || out.is_empty() {
        push_line(out, Count(line_start), Count(bytes.len()));
    }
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

impl SpatialSetCache {
    /// Construct an empty reusable per-worker spatial containment cache with zero eager allocations.
    pub(in super::super) const fn empty() -> Self {
        Self {
            by_kind: KindSpanCsr::empty(),
            sets: Vec::new(),
            merged_index: BTreeMap::new(),
            merged_unions: Vec::new(),
        }
    }

    /// Construct a per-file spatial containment cache from collected spans and total `SpatialSetId` count.
    #[cfg(test)]
    pub(super) fn new(collected: &[SpatialSpan], spatial_set_count: usize) -> Self {
        let mut cache = Self::empty();
        cache.reset_from_collected(collected, spatial_set_count);
        cache
    }

    /// Reset all cached projections and rebuild CSR storage from `collected` reusing capacities.
    pub(super) fn reset_from_collected(
        &mut self,
        collected: &[SpatialSpan],
        spatial_set_count: usize,
    ) {
        self.by_kind.reset_from_collected(collected);
        self.sets.clear();
        if self.sets.capacity() > SPATIAL_SETS_RETAIN_CAP {
            self.sets.shrink_to(SPATIAL_SETS_RETAIN_CAP);
        }
        self.sets.reserve(spatial_set_count);
        for _ in 0..spatial_set_count {
            self.sets.push(CachedSpatialSet::Unbuilt);
        }
        self.merged_index = BTreeMap::new();
        self.merged_unions.clear();
        if self.merged_unions.capacity() > SPATIAL_SETS_RETAIN_CAP {
            self.merged_unions.shrink_to(SPATIAL_SETS_RETAIN_CAP);
        }
    }

    /// Return the lazily resolved non-overlapping spans for `set_id` with zero cloning for 0/1 present kinds.
    fn merged_set(&mut self, set_id: SpatialSetId, kinds: &[KindBits]) -> &[ByteSpan] {
        let idx = usize::from(set_id.0);
        if idx >= self.sets.len() {
            return &[];
        }
        let needs_build = matches!(self.sets.get(idx), Some(CachedSpatialSet::Unbuilt));
        if needs_build {
            let mut present: Vec<KindBits> = Vec::with_capacity(kinds.len());
            for &kind in kinds {
                if self.by_kind.contains_kind(kind) == Flag::Raised {
                    present.push(kind);
                }
            }
            present.sort_unstable();
            present.dedup();
            let resolved = match present.as_slice() {
                [] => CachedSpatialSet::Empty,
                [only] => CachedSpatialSet::SingleKind(*only),
                _ => {
                    let key: Box<[KindBits]> = present.into_boxed_slice();
                    let union_idx = if let Some(&existing) = self.merged_index.get(&key) {
                        existing
                    } else {
                        let built = kway_merge_kind_spans(&key, &self.by_kind);
                        let new_idx = self.merged_unions.len();
                        self.merged_unions.push(built);
                        self.merged_index.extend([(key, new_idx)]);
                        new_idx
                    };
                    CachedSpatialSet::Merged(union_idx)
                }
            };
            if let Some(slot) = self.sets.get_mut(idx) {
                *slot = resolved;
            }
        }
        match self.sets.get(idx) {
            Some(CachedSpatialSet::SingleKind(kind)) => self.by_kind.spans_for(*kind),
            Some(CachedSpatialSet::Merged(union_idx)) => self
                .merged_unions
                .get(*union_idx)
                .map_or(&[], Vec::as_slice),
            Some(CachedSpatialSet::Empty | CachedSpatialSet::Unbuilt) | None => &[],
        }
    }

    /// Return the number of materialized multi-kind merged span vectors (test inspection).
    #[cfg(test)]
    pub(super) const fn merged_union_count(&self) -> usize {
        self.merged_unions.len()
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

#[cfg(test)]
mod tests {
    use super::SpatialSetCache;
    use crate::direct_match::schema::internal::SpatialSetId;
    use crate::walk_runner::concepts::walk_pass::types::SpatialSpan;
    use ryo_language::{ByteSpan, Flag, KindBits, Offset};

    /// R6: 50 distinct sets `[A, B_i]` with absent `B_i` borrow `&by_kind[A]` zero-copy (0 merged vecs),
    /// and 20 distinct sets `[A, C, B_i]` with both `A` and `C` present share ONE canonical merged vec.
    #[test]
    fn spatial_set_cache_borrows_single_present_kind_zero_copy_and_dedups_active_subsets() {
        let mut collected = Vec::new();
        for idx in 0_u32..100_u32 {
            let start = idx * 10;
            collected.push(SpatialSpan {
                kind: KindBits(10),
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(start + 4),
                },
            });
        }
        let mut single_cache = SpatialSetCache::new(&collected, 50);
        let inside_line = ByteSpan {
            start: Offset(20),
            end: Offset(24),
        };
        let outside_line = ByteSpan {
            start: Offset(25),
            end: Offset(28),
        };
        for idx in 0_u16..50_u16 {
            let kinds = [KindBits(10), KindBits(100 + idx)];
            assert_eq!(
                single_cache.line_inside(inside_line, SpatialSetId(idx), &kinds),
                Flag::Raised
            );
            assert_eq!(
                single_cache.line_outside(outside_line, SpatialSetId(idx), &kinds),
                Flag::Raised
            );
        }
        assert_eq!(
            single_cache.merged_union_count(),
            0,
            "50 distinct [A, B_i] sets with absent B_i must allocate 0 cloned/merged span vecs"
        );

        // Add kind C = 11 abutting kind A spans [start+4..start+8], then query 20 sets [A, C, B_i].
        for idx in 0_u32..100_u32 {
            let start = idx * 10 + 4;
            collected.push(SpatialSpan {
                kind: KindBits(11),
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(start + 4),
                },
            });
        }
        let mut multi_cache = SpatialSetCache::new(&collected, 20);
        let bridged_line = ByteSpan {
            start: Offset(20),
            end: Offset(28),
        };
        for idx in 0_u16..20_u16 {
            let kinds = [KindBits(10), KindBits(11), KindBits(200 + idx)];
            assert_eq!(
                multi_cache.line_inside(bridged_line, SpatialSetId(idx), &kinds),
                Flag::Raised
            );
        }
        assert_eq!(
            multi_cache.merged_union_count(),
            1,
            "20 distinct [A, C, B_i] sets with the same active present subset [A, C] must share 1 merged vec"
        );
    }
}
