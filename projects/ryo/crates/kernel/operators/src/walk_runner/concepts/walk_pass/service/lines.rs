//! Source line tokenization and O(S log S) AST spatial containment filtering for `line` roots.
//!
//! Spans are partitioned and merged ONCE per `KindBits` (`O(S)` base storage). Whenever an active
//! `SpatialSetId` is actually probed by a candidate line, its constituent per-kind sorted interval
//! lists are k-way merged ONCE into a single sorted non-overlapping union and cached for the file,
//! reducing every candidate line containment check (`Outside` or `Inside`) to a single `O(log S)`
//! binary search regardless of alternating abutting span fragments.

use super::super::types::{SpatialMask, SpatialSpan};
use crate::direct_match::schema::internal::{ClauseSpatialRef, SpatialSetId};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Closed lazy cache slot for one `SpatialSetId`'s active AST byte spans.
enum CachedSpatialSet {
    /// Active kind projection has not been requested by any candidate line yet.
    Unbuilt,
    /// None of the set's kinds appear in this file (zero allocation).
    Empty,
    /// Exactly one kind from the set is present in this file; borrow `&by_kind[kind]` zero-copy.
    SingleKind(KindBits),
    /// Two or more distinct kinds are present; index into deduplicated `merged_unions`.
    Merged(usize),
}

/// Per-file spatial containment cache combining per-kind merged spans with zero-copy single-kind
/// projections and canonical-subset-deduplicated k-way merged interval unions.
pub(super) struct SpatialSetCache {
    /// Per-kind sorted non-overlapping AST spans (`O(S)` total storage).
    by_kind: BTreeMap<KindBits, Vec<ByteSpan>>,
    /// Lazily resolved projections indexed by `SpatialSetId`.
    sets: Vec<CachedSpatialSet>,
    /// Canonical sorted present-kind subset (`len >= 2`) -> index into `merged_unions`.
    merged_index: BTreeMap<Box<[KindBits]>, usize>,
    /// Deduplicated k-way merged interval unions for active subsets of `>= 2` kinds.
    merged_unions: Vec<Vec<ByteSpan>>,
}

/// Split `source` into line-span `SyntaxToken`s handling LF and CRLF endings.
pub(super) fn collect_line_tokens(source: SourceBytes<'_>) -> Vec<SyntaxToken> {
    let mut out = Vec::new();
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
        push_line(&mut out, Count(line_start), Count(pos));
        cursor = if bytes.get(pos) == Some(&b'\r') && bytes.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
        line_start = cursor;
    }
    if line_start < bytes.len() || out.is_empty() {
        push_line(&mut out, Count(line_start), Count(bytes.len()));
    }
    out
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

/// Sort and merge overlapping or abutting byte spans in place.
fn sort_and_merge_spans(spans: &mut Vec<ByteSpan>) {
    if spans.len() <= 1 {
        return;
    }
    spans.sort_unstable_by_key(|span| (span.start, span.end));
    let mut write = 0_usize;
    for read in 1..spans.len() {
        let Some(&next) = spans.get(read) else {
            break;
        };
        if let Some(last) = spans.get_mut(write) {
            if next.start <= last.end {
                if next.end > last.end {
                    last.end = next.end;
                }
            } else {
                write += 1;
                if let Some(dst) = spans.get_mut(write) {
                    *dst = next;
                }
            }
        }
    }
    spans.truncate(write + 1);
}

/// Partition and merge collected AST spatial spans ONCE per `KindBits` in `O(S log S)` time
/// and `O(S)` total storage.
fn build_merged_spatial_by_kind(collected: &[SpatialSpan]) -> BTreeMap<KindBits, Vec<ByteSpan>> {
    if collected.is_empty() {
        return BTreeMap::new();
    }
    let mut by_kind: BTreeMap<KindBits, Vec<ByteSpan>> = BTreeMap::new();
    for entry in collected {
        by_kind.entry(entry.kind).or_default().push(entry.span);
    }
    for spans in by_kind.values_mut() {
        sort_and_merge_spans(spans);
    }
    by_kind
}

/// K-way merge pre-sorted non-overlapping per-kind interval lists for `>= 2` present kinds.
fn kway_merge_kind_spans(
    present_kinds: &[KindBits],
    by_kind: &BTreeMap<KindBits, Vec<ByteSpan>>,
) -> Vec<ByteSpan> {
    let mut lists: Vec<&[ByteSpan]> = Vec::with_capacity(present_kinds.len());
    for kind in present_kinds {
        if let Some(spans) = by_kind.get(kind)
            && !spans.is_empty()
        {
            lists.push(spans.as_slice());
        }
    }
    let mut heap: BinaryHeap<Reverse<(Offset, Offset, usize, usize)>> =
        BinaryHeap::with_capacity(lists.len());
    for (list_idx, list) in lists.iter().enumerate() {
        if let Some(&first) = list.first() {
            heap.push(Reverse((first.start, first.end, list_idx, 0_usize)));
        }
    }
    let mut merged: Vec<ByteSpan> = Vec::new();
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
    /// Construct a per-file spatial containment cache from collected spans and total `SpatialSetId` count.
    pub(super) fn new(collected: &[SpatialSpan], spatial_set_count: usize) -> Self {
        let mut sets = Vec::with_capacity(spatial_set_count);
        for _ in 0..spatial_set_count {
            sets.push(CachedSpatialSet::Unbuilt);
        }
        Self {
            by_kind: build_merged_spatial_by_kind(collected),
            sets,
            merged_index: BTreeMap::new(),
            merged_unions: Vec::new(),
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
            let mut present: Vec<KindBits> = Vec::new();
            for &kind in kinds {
                if self
                    .by_kind
                    .get(&kind)
                    .is_some_and(|spans| !spans.is_empty())
                {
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
            Some(CachedSpatialSet::SingleKind(kind)) => {
                self.by_kind.get(kind).map_or(&[], Vec::as_slice)
            }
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
