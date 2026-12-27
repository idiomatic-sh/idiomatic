//! O(1)/O(log D) per-file comment-directive index preserving exact source-order priority for auditing.

use super::super::types::{
    AuditedDirective, DirectiveScope, DirectiveTarget, MarkedRange, RangeSpanScope,
};
use crate::direct_match::schema::DirectHit;
use rustc_hash::FxHashMap;
use ryo_language::{Flag, Offset};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Maximum inclusive line-span width expanded directly into `by_line` for O(1) lookup.
const INLINE_LINE_RANGE_MAX: usize = 16;

/// Code-list length above which `(dir_idx, code_name) -> code_idx` is hash-indexed for O(1) marking.
pub(super) const INLINE_CODE_SCAN_MAX: usize = 4;

/// Earliest winning directive index in `parsed` covering a finding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EarliestDir {
    /// No directive covers the finding.
    Absent,
    /// Smallest index in `parsed` covering the finding.
    At(Count),
}

/// Direct O(1) lookup outcome for a named code slot inside `AuditedDirective::codes`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeSlotLookup {
    /// Named rule code does not appear in that directive.
    Absent,
    /// Zero-based index of the code entry inside `AuditedDirective::codes`.
    At(Count),
}

impl EarliestDir {
    /// Return the earlier (smaller source-order index) of `self` and `other`.
    #[inline]
    pub(super) const fn min(self, other: Self) -> Self {
        match (self, other) {
            (Self::Absent, candidate) | (candidate, Self::Absent) => candidate,
            (Self::At(lhs), Self::At(rhs)) => {
                if lhs.0 <= rhs.0 {
                    Self::At(lhs)
                } else {
                    Self::At(rhs)
                }
            }
        }
    }
}

/// Half-open `[start, end_excl)` interval tagged with its directive index.
#[derive(Clone, Copy)]
struct RawInterval {
    /// Inclusive start coordinate.
    start: u64,
    /// Exclusive end coordinate.
    end_excl: u64,
    /// Source-order directive index in `parsed`.
    dir_idx: Count,
}

/// Sweep-line endpoint transition kind (`Remove` sorts before `Insert` at equal coordinates).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SweepOp {
    /// Leave an active interval at its exclusive end coordinate.
    Remove,
    /// Enter an active interval at its inclusive start coordinate.
    Insert,
}

/// Sorted sweep-line endpoint event.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SweepEvent {
    /// Event coordinate.
    coord: u64,
    /// Transition kind.
    op: SweepOp,
    /// Source-order directive index in `parsed`.
    dir_idx: usize,
}

/// Disjoint half-open segment `[start, end_excl)` recording the minimum covering directive index.
#[derive(Clone, Copy)]
struct MinSegment {
    /// Inclusive start coordinate.
    start: u64,
    /// Exclusive end coordinate.
    end_excl: u64,
    /// Minimum directive index active throughout `[start, end_excl)`.
    min_dir: Count,
}

/// Disjoint sorted segment table answering 1D point-containment min-index queries in O(log W).
struct PointMinIntervals {
    /// Sorted non-overlapping segments covering every active region.
    segments: Vec<MinSegment>,
}

/// Expand raw half-open intervals into sweep-line endpoint events.
fn build_sweep_events(raw: &[RawInterval]) -> Vec<SweepEvent> {
    let mut events = Vec::with_capacity(raw.len().saturating_mul(2));
    for interval in raw {
        if interval.start < interval.end_excl {
            events.push(SweepEvent {
                coord: interval.start,
                op: SweepOp::Insert,
                dir_idx: interval.dir_idx.0,
            });
            events.push(SweepEvent {
                coord: interval.end_excl,
                op: SweepOp::Remove,
                dir_idx: interval.dir_idx.0,
            });
        }
    }
    events
}

/// Sweep sorted endpoint events into coalesced disjoint minimum-index segments.
fn sweep_segments(events: Vec<SweepEvent>) -> Vec<MinSegment> {
    let mut segments: Vec<MinSegment> = Vec::new();
    let mut active: BTreeSet<usize> = BTreeSet::new();
    let mut prev_coord = 0_u64;
    let mut has_prev = Flag::Lowered;
    for event in events {
        if has_prev == Flag::Raised
            && event.coord > prev_coord
            && let Some(&min_dir) = active.first()
        {
            if let Some(last) = segments.last_mut()
                && last.end_excl == prev_coord
                && last.min_dir.0 == min_dir
            {
                last.end_excl = event.coord;
            } else {
                segments.push(MinSegment {
                    start: prev_coord,
                    end_excl: event.coord,
                    min_dir: Count(min_dir),
                });
            }
        }
        match event.op {
            SweepOp::Insert => {
                active.extend([event.dir_idx]);
            }
            SweepOp::Remove => {
                if active.remove(&event.dir_idx) {
                    // Active interval exited at its exclusive end coordinate.
                }
            }
        }
        prev_coord = event.coord;
        has_prev = Flag::Raised;
    }
    segments
}

impl PointMinIntervals {
    /// Build a disjoint segment index from arbitrary overlapping half-open intervals.
    fn build(raw: &[RawInterval]) -> Self {
        if raw.is_empty() {
            return Self {
                segments: Vec::new(),
            };
        }
        let mut events = build_sweep_events(raw);
        events.sort_unstable();
        Self {
            segments: sweep_segments(events),
        }
    }

    /// Return the minimum directive index covering `coord`, or `EarliestDir::Absent`.
    #[inline]
    fn query(&self, coord: u64) -> EarliestDir {
        let idx = self.segments.partition_point(|seg| seg.start <= coord);
        let Some(pos) = idx.checked_sub(1) else {
            return EarliestDir::Absent;
        };
        match self.segments.get(pos) {
            Some(seg) if coord < seg.end_excl => EarliestDir::At(seg.min_dir),
            _ => EarliestDir::Absent,
        }
    }
}

/// Static bottom-up min segment tree over `Overlap` range start offsets sorted ascending.
struct StartMinTree {
    /// Sorted `start` offsets (`len == n`).
    starts: Vec<Offset>,
    /// Iterative segment tree (`len == 2 * n`, `usize::MAX` denotes absent).
    tree: Vec<usize>,
}

impl StartMinTree {
    /// Build a min segment tree from `(start, dir_idx)` pairs.
    fn build(mut entries: Vec<(Offset, Count)>) -> Self {
        let count = entries.len();
        if count == 0 {
            return Self {
                starts: Vec::new(),
                tree: Vec::new(),
            };
        }
        entries.sort_unstable_by_key(|&(start, dir_idx)| (start, dir_idx.0));
        let mut starts = Vec::with_capacity(count);
        let mut tree = vec![usize::MAX; count.saturating_mul(2)];
        for (idx, &(start, dir_idx)) in entries.iter().enumerate() {
            starts.push(start);
            if let Some(leaf) = tree.get_mut(count + idx) {
                *leaf = dir_idx.0;
            }
        }
        for idx in (1..count).rev() {
            let left_val = tree.get(idx * 2).copied().unwrap_or(usize::MAX);
            let right_val = tree.get(idx * 2 + 1).copied().unwrap_or(usize::MAX);
            if let Some(slot) = tree.get_mut(idx) {
                *slot = left_val.min(right_val);
            }
        }
        Self { starts, tree }
    }

    /// Return the minimum directive index with `lo_excl < start < hi_excl`.
    #[inline]
    fn query_open(&self, lo_excl: Offset, hi_excl: Offset) -> EarliestDir {
        let count = self.starts.len();
        if count == 0 || lo_excl >= hi_excl {
            return EarliestDir::Absent;
        }
        let mut left = self.starts.partition_point(|&start| start <= lo_excl);
        let mut right = self.starts.partition_point(|&start| start < hi_excl);
        if left >= right {
            return EarliestDir::Absent;
        }
        left += count;
        right += count;
        let mut best = usize::MAX;
        while left < right {
            if (left & 1) == 1 {
                best = best.min(self.tree.get(left).copied().unwrap_or(usize::MAX));
                left += 1;
            }
            if (right & 1) == 1 {
                right -= 1;
                best = best.min(self.tree.get(right).copied().unwrap_or(usize::MAX));
            }
            left >>= 1_u32;
            right >>= 1_u32;
        }
        if best == usize::MAX {
            EarliestDir::Absent
        } else {
            EarliestDir::At(Count(best))
        }
    }
}

/// Non-dominated `RangeSpanScope::Contain` interval in strictly increasing `(end, dir_idx)` order.
#[derive(Clone, Copy)]
struct ContainEntry {
    /// Inclusive range start offset (non-decreasing across entries).
    start: Offset,
    /// Exclusive range end offset (strictly increasing across entries).
    end: Offset,
    /// Source-order directive index in `parsed` (strictly increasing across entries).
    dir_idx: Count,
}

/// Mutable accumulator building one `TargetDirectiveIndex`.
struct TargetIndexBuilder {
    /// First `DirectiveScope::File` index observed for this target.
    first_file: EarliestDir,
    /// Earliest directive index covering each inline line number.
    by_line: FxHashMap<Count, Count>,
    /// Multi-line ranges wider than `INLINE_LINE_RANGE_MAX`.
    wide_raw: Vec<RawInterval>,
    /// Scaled `Overlap` ranges `[2 * start, 2 * end + 1)` for point queries at `hit.start`.
    overlap_raw: Vec<RawInterval>,
    /// `(start, dir_idx)` pairs for `Overlap` interior-start RMQ (`hit.start < r.start < hit.end`).
    overlap_starts: Vec<(Offset, Count)>,
    /// Dominance-pruned `Contain` entries in monotone `(start, end, dir_idx)` order.
    contain: Vec<ContainEntry>,
}

impl TargetIndexBuilder {
    /// Create an empty target index builder.
    fn new() -> Self {
        Self {
            first_file: EarliestDir::Absent,
            by_line: FxHashMap::default(),
            wide_raw: Vec::new(),
            overlap_raw: Vec::new(),
            overlap_starts: Vec::new(),
            contain: Vec::new(),
        }
    }

    /// Insert inline lines `[start..=end]` keeping only the earliest directive index per line.
    #[inline]
    fn insert_inline_lines(&mut self, start: Count, end: Count, dir_idx: Count) {
        for line_num in start.0..=end.0 {
            let line_key = Count(line_num);
            if !self.by_line.contains_key(&line_key) {
                self.by_line.extend([(line_key, dir_idx)]);
            }
        }
    }

    /// Record one `MarkedRange` scope for this target.
    #[inline]
    fn insert_range(&mut self, range: MarkedRange, dir_idx: Count) {
        match range.scope {
            RangeSpanScope::Overlap => {
                if range.span.start <= range.span.end {
                    let scaled_start = u64::from(range.span.start.0).saturating_mul(2);
                    let scaled_end_excl = u64::from(range.span.end.0)
                        .saturating_mul(2)
                        .saturating_add(1);
                    self.overlap_raw.push(RawInterval {
                        start: scaled_start,
                        end_excl: scaled_end_excl,
                        dir_idx,
                    });
                    self.overlap_starts.push((range.span.start, dir_idx));
                }
            }
            RangeSpanScope::Contain => {
                if range.span.start <= range.span.end {
                    let dominated = self.contain.last().is_some_and(|prev| {
                        prev.start <= range.span.start && range.span.end <= prev.end
                    });
                    if !dominated {
                        self.contain.push(ContainEntry {
                            start: range.span.start,
                            end: range.span.end,
                            dir_idx,
                        });
                    }
                }
            }
        }
    }

    /// Record one directive scope in ascending `dir_idx` order.
    fn insert(&mut self, dir_idx: Count, scope: DirectiveScope) {
        if !matches!(self.first_file, EarliestDir::Absent) {
            return;
        }
        match scope {
            DirectiveScope::File => {
                self.first_file = EarliestDir::At(dir_idx);
            }
            DirectiveScope::Lines { start, end } => {
                if start <= end {
                    if end.0.saturating_sub(start.0) <= INLINE_LINE_RANGE_MAX {
                        self.insert_inline_lines(start, end, dir_idx);
                    } else {
                        let start_u64 = u64::try_from(start.0).unwrap_or(u64::MAX);
                        let end_excl = u64::try_from(end.0).unwrap_or(u64::MAX).saturating_add(1);
                        self.wide_raw.push(RawInterval {
                            start: start_u64,
                            end_excl,
                            dir_idx,
                        });
                    }
                }
            }
            DirectiveScope::Range(range) => self.insert_range(range, dir_idx),
        }
    }

    /// Finalize accumulated ranges into an immutable O(1)/O(log D) query structure.
    fn finish(self) -> TargetDirectiveIndex {
        let wide_lines = PointMinIntervals::build(&self.wide_raw);
        let overlap_point = PointMinIntervals::build(&self.overlap_raw);
        let overlap_starts = StartMinTree::build(self.overlap_starts);
        TargetDirectiveIndex {
            first_file: self.first_file,
            by_line: self.by_line,
            wide_lines,
            overlap_point,
            overlap_starts,
            contain: self.contain,
        }
    }
}

/// Finalized O(1)/O(log D) index for a single `DirectiveTarget` (blanket or specific rule code).
struct TargetDirectiveIndex {
    /// Earliest file-scoped directive for this target.
    first_file: EarliestDir,
    /// Earliest inline line-scoped directive per zero-based physical line.
    by_line: FxHashMap<Count, Count>,
    /// Disjoint segment table for wide multi-line scopes.
    wide_lines: PointMinIntervals,
    /// Disjoint segment table answering `Overlap` queries at `hit.start`.
    overlap_point: PointMinIntervals,
    /// Min segment tree answering `Overlap` queries for `hit.start < r.start < hit.end`.
    overlap_starts: StartMinTree,
    /// Monotone dominance-pruned `Contain` intervals.
    contain: Vec<ContainEntry>,
}

impl TargetDirectiveIndex {
    /// Query the earliest `RangeSpanScope::Overlap` directive matching `hit`.
    #[inline]
    fn query_overlap(&self, hit: DirectHit) -> EarliestDir {
        if self.overlap_point.segments.is_empty() && self.overlap_starts.starts.is_empty() {
            return EarliestDir::Absent;
        }
        let base = u64::from(hit.start.0).saturating_mul(2);
        if hit.start == hit.end {
            self.overlap_point.query(base)
        } else {
            let at_start = self.overlap_point.query(base.saturating_add(1));
            let interior = self.overlap_starts.query_open(hit.start, hit.end);
            at_start.min(interior)
        }
    }

    /// Query the earliest `RangeSpanScope::Contain` directive fully enclosing `hit`.
    #[inline]
    fn query_contain(&self, hit: DirectHit) -> EarliestDir {
        if self.contain.is_empty() {
            return EarliestDir::Absent;
        }
        let idx = self.contain.partition_point(|entry| entry.end < hit.end);
        match self.contain.get(idx) {
            Some(entry) if entry.start <= hit.start => EarliestDir::At(entry.dir_idx),
            _ => EarliestDir::Absent,
        }
    }

    /// Query the earliest directive index for this target covering `(hit, hit_line, hit_logical)`.
    #[inline]
    fn query(&self, hit: DirectHit, hit_line: Count, hit_logical: Count) -> EarliestDir {
        let mut best = self.first_file;
        if let Some(&dir_idx) = self.by_line.get(&hit_line) {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if hit_logical != hit_line
            && let Some(&dir_idx) = self.by_line.get(&hit_logical)
        {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if !self.wide_lines.segments.is_empty() {
            let line_u64 = u64::try_from(hit_line.0).unwrap_or(u64::MAX);
            best = best.min(self.wide_lines.query(line_u64));
            if hit_logical != hit_line {
                let logical_u64 = u64::try_from(hit_logical.0).unwrap_or(u64::MAX);
                best = best.min(self.wide_lines.query(logical_u64));
            }
        }
        best = best.min(self.query_overlap(hit));
        best.min(self.query_contain(hit))
    }
}

/// Insert one `(target, dir_idx, scope)` into the insertion-ordered builder table.
fn push_target_directive<'a>(
    target_slots: &mut FxHashMap<DirectiveTarget<'a>, usize>,
    builders: &mut Vec<(DirectiveTarget<'a>, TargetIndexBuilder)>,
    target: DirectiveTarget<'a>,
    dir_idx: Count,
    scope: DirectiveScope,
) {
    if let Some(&slot) = target_slots.get(&target) {
        if let Some((_, builder)) = builders.get_mut(slot) {
            builder.insert(dir_idx, scope);
        }
        return;
    }
    let slot = builders.len();
    let mut builder = TargetIndexBuilder::new();
    builder.insert(dir_idx, scope);
    builders.push((target, builder));
    target_slots.extend([(target, slot)]);
}

/// Insert one parsed directive into its blanket or rule-code target builders and code-slot index.
fn insert_directive<'a>(
    target_slots: &mut FxHashMap<DirectiveTarget<'a>, usize>,
    builders: &mut Vec<(DirectiveTarget<'a>, TargetIndexBuilder)>,
    code_slots: &mut FxHashMap<(Count, DirectiveTarget<'a>), Count>,
    dir_idx: Count,
    dir: &AuditedDirective<'a>,
) {
    if dir.blanket == Flag::Raised {
        push_target_directive(
            target_slots,
            builders,
            DirectiveTarget(&[]),
            dir_idx,
            dir.scope,
        );
        return;
    }
    let index_codes = dir.codes.len() > INLINE_CODE_SCAN_MAX;
    for (code_idx, code) in dir.codes.iter().enumerate() {
        if code.duplicate == Flag::Raised {
            continue;
        }
        if index_codes {
            code_slots.extend([((dir_idx, code.name), Count(code_idx))]);
        }
        push_target_directive(target_slots, builders, code.name, dir_idx, dir.scope);
    }
}

/// Per-file indexed directive lookup table preserving exact source-order priority.
pub(super) struct AuditDirectiveIndex<'a> {
    /// Per-target (`DirectiveTarget(&[])` for blanket, rule name bytes for named) indices.
    targets: FxHashMap<DirectiveTarget<'a>, TargetDirectiveIndex>,
    /// Direct O(1) lookup from `(dir_idx, code_name)` to the entry index in `parsed[dir_idx].codes`.
    code_slots: FxHashMap<(Count, DirectiveTarget<'a>), Count>,
}

impl<'a> AuditDirectiveIndex<'a> {
    /// Build an O(1)/O(log D) directive index from `parsed` in ascending source order.
    pub(super) fn build(parsed: &[AuditedDirective<'a>]) -> Self {
        let mut target_slots: FxHashMap<DirectiveTarget<'a>, usize> = FxHashMap::default();
        let mut builders: Vec<(DirectiveTarget<'a>, TargetIndexBuilder)> = Vec::new();
        let mut code_slots: FxHashMap<(Count, DirectiveTarget<'a>), Count> = FxHashMap::default();
        for (idx, dir) in parsed.iter().enumerate() {
            insert_directive(
                &mut target_slots,
                &mut builders,
                &mut code_slots,
                Count(idx),
                dir,
            );
        }
        let mut targets: FxHashMap<DirectiveTarget<'a>, TargetDirectiveIndex> =
            FxHashMap::default();
        targets.reserve(builders.len());
        for (target, builder) in builders {
            targets.extend([(target, builder.finish())]);
        }
        Self {
            targets,
            code_slots,
        }
    }

    /// Look up the zero-based index of `code` inside `parsed[dir_idx].codes` in O(1).
    #[inline]
    pub(super) fn code_slot(&self, dir_idx: Count, code: DirectiveTarget<'_>) -> CodeSlotLookup {
        match self.code_slots.get(&(dir_idx, code)).copied() {
            Some(slot) => CodeSlotLookup::At(slot),
            None => CodeSlotLookup::Absent,
        }
    }

    /// Query a single target key against `(hit, hit_line, hit_logical)`.
    #[inline]
    fn query_target(
        &self,
        target: DirectiveTarget<'_>,
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> EarliestDir {
        match self.targets.get(&target) {
            Some(index) => index.query(hit, hit_line, hit_logical),
            None => EarliestDir::Absent,
        }
    }

    /// Return the earliest directive index in `parsed` suppressing `hit` for `rules`.
    pub(super) fn find_first_match(
        &self,
        rules: &[Box<str>],
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> EarliestDir {
        let mut best = self.query_target(DirectiveTarget(&[]), hit, hit_line, hit_logical);
        for rule in rules {
            best = best.min(self.query_target(
                DirectiveTarget(rule.as_bytes()),
                hit,
                hit_line,
                hit_logical,
            ));
        }
        best
    }
}
