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

/// Half-open `[start, end_excl)` interval tagged with its target slot and directive index.
#[derive(Clone, Copy)]
struct TaggedInterval {
    /// Dense target ordinal in `AuditDirectiveIndex`.
    target_id: usize,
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

/// Sorted sweep-line endpoint event partitioned by `target_id`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SweepEvent {
    /// Dense target ordinal.
    target_id: usize,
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

/// Half-open `[start, end)` range inside a flat CSR array.
#[derive(Clone, Copy)]
struct SliceRange {
    /// Inclusive start index.
    start: usize,
    /// Exclusive end index.
    end: usize,
}

/// Flat CSR table of disjoint sorted segment slices answering 1D point-min queries in O(log W).
struct PointMinTable {
    /// Concatenated disjoint segments across all targets.
    segments: Vec<MinSegment>,
    /// Per-target `[start, end)` slice bounds into `segments` (empty when no intervals exist).
    ranges: Vec<SliceRange>,
}

/// Sweep sorted endpoint events into flat CSR disjoint minimum-index segments.
fn sweep_events(events: &[SweepEvent], num_targets: usize) -> PointMinTable {
    let mut segments: Vec<MinSegment> = Vec::with_capacity(events.len());
    let mut ranges = vec![SliceRange { start: 0, end: 0 }; num_targets];
    let mut active: BTreeSet<usize> = BTreeSet::new();
    let mut cur_target = usize::MAX;
    let mut target_seg_start = 0_usize;
    let mut prev_coord = 0_u64;
    let mut has_prev = Flag::Lowered;
    for event in events {
        if event.target_id != cur_target {
            if cur_target < num_targets
                && let Some(slot) = ranges.get_mut(cur_target)
            {
                *slot = SliceRange {
                    start: target_seg_start,
                    end: segments.len(),
                };
            }
            active.clear();
            cur_target = event.target_id;
            target_seg_start = segments.len();
            has_prev = Flag::Lowered;
        }
        if has_prev == Flag::Raised
            && event.coord > prev_coord
            && let Some(&min_dir) = active.first()
        {
            let can_merge = segments.len() > target_seg_start
                && segments
                    .last()
                    .is_some_and(|last| last.end_excl == prev_coord && last.min_dir.0 == min_dir);
            if can_merge && let Some(last) = segments.last_mut() {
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
    if cur_target < num_targets
        && let Some(slot) = ranges.get_mut(cur_target)
    {
        *slot = SliceRange {
            start: target_seg_start,
            end: segments.len(),
        };
    }
    PointMinTable { segments, ranges }
}

impl PointMinTable {
    /// Build a flat CSR segment table from arbitrary overlapping tagged intervals in one sweep.
    fn build(raw: &[TaggedInterval], num_targets: usize) -> Self {
        if raw.is_empty() {
            return Self {
                segments: Vec::new(),
                ranges: Vec::new(),
            };
        }
        let mut events = Vec::with_capacity(raw.len().saturating_mul(2));
        for interval in raw {
            if interval.start < interval.end_excl {
                events.push(SweepEvent {
                    target_id: interval.target_id,
                    coord: interval.start,
                    op: SweepOp::Insert,
                    dir_idx: interval.dir_idx.0,
                });
                events.push(SweepEvent {
                    target_id: interval.target_id,
                    coord: interval.end_excl,
                    op: SweepOp::Remove,
                    dir_idx: interval.dir_idx.0,
                });
            }
        }
        events.sort_unstable();
        sweep_events(&events, num_targets)
    }

    /// Return the minimum directive index covering `coord` for `target_id`.
    #[inline]
    fn query(&self, target_id: usize, coord: u64) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id) else {
            return EarliestDir::Absent;
        };
        let Some(segs) = self.segments.get(range.start..range.end) else {
            return EarliestDir::Absent;
        };
        if segs.is_empty() {
            return EarliestDir::Absent;
        }
        let idx = segs.partition_point(|seg| seg.start <= coord);
        let Some(pos) = idx.checked_sub(1) else {
            return EarliestDir::Absent;
        };
        match segs.get(pos) {
            Some(seg) if coord < seg.end_excl => EarliestDir::At(seg.min_dir),
            _ => EarliestDir::Absent,
        }
    }
}

/// Flat CSR storage of bottom-up min segment trees over `Overlap` range start offsets.
struct StartMinTable {
    /// Concatenated sorted `start` offsets across all targets.
    starts: Vec<Offset>,
    /// Concatenated iterative segment trees (`len == 2 * starts.len()`).
    tree: Vec<usize>,
    /// Per-target `[start, end)` bounds into `starts` (tree slice is `[2*start .. 2*end)`).
    ranges: Vec<SliceRange>,
}

impl StartMinTable {
    /// Populate one target's sorted starts and bottom-up min segment tree slice.
    fn append_target_run(&mut self, target_id: usize, run: &[(usize, Offset, Count)]) {
        let seg_base = self.starts.len();
        let count = run.len();
        for &(_, start, _) in run {
            self.starts.push(start);
        }
        if let Some(tree) = self.tree.get_mut(seg_base * 2..(seg_base + count) * 2) {
            for (idx, &(_, _, dir_idx)) in run.iter().enumerate() {
                if let Some(leaf) = tree.get_mut(count + idx) {
                    *leaf = dir_idx.0;
                }
            }
            for idx in (1..count).rev() {
                let left_val = match tree.get(idx * 2) {
                    Some(&val) => val,
                    None => usize::MAX,
                };
                let right_val = match tree.get(idx * 2 + 1) {
                    Some(&val) => val,
                    None => usize::MAX,
                };
                if let Some(slot) = tree.get_mut(idx) {
                    *slot = left_val.min(right_val);
                }
            }
        }
        if let Some(slot) = self.ranges.get_mut(target_id) {
            *slot = SliceRange {
                start: seg_base,
                end: seg_base + count,
            };
        }
    }

    /// Build flat CSR min segment trees from `(target_id, start, dir_idx)` tuples.
    fn build(entries: &mut [(usize, Offset, Count)], num_targets: usize) -> Self {
        if entries.is_empty() {
            return Self {
                starts: Vec::new(),
                tree: Vec::new(),
                ranges: Vec::new(),
            };
        }
        entries.sort_unstable_by_key(|&(target_id, start, dir_idx)| (target_id, start, dir_idx.0));
        let total = entries.len();
        let mut table = Self {
            starts: Vec::with_capacity(total),
            tree: vec![usize::MAX; total.saturating_mul(2)],
            ranges: vec![SliceRange { start: 0, end: 0 }; num_targets],
        };
        let mut run_start = 0_usize;
        while let Some(&(target_id, _, _)) = entries.get(run_start) {
            let Some(tail) = entries.get(run_start..) else {
                break;
            };
            let run_len = tail.partition_point(|&(tid, _, _)| tid == target_id);
            let run_end = run_start + run_len;
            if let Some(run) = entries.get(run_start..run_end) {
                table.append_target_run(target_id, run);
            }
            run_start = run_end;
        }
        table
    }

    /// Return the minimum directive index for `target_id` with `lo_excl < start < hi_excl`.
    #[inline]
    fn query_open(&self, target_id: usize, lo_excl: Offset, hi_excl: Offset) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id) else {
            return EarliestDir::Absent;
        };
        let count = range.end.saturating_sub(range.start);
        if count == 0 || lo_excl >= hi_excl {
            return EarliestDir::Absent;
        }
        let Some(starts) = self.starts.get(range.start..range.end) else {
            return EarliestDir::Absent;
        };
        let Some(tree) = self.tree.get(range.start * 2..range.end * 2) else {
            return EarliestDir::Absent;
        };
        let mut left = starts.partition_point(|&start| start <= lo_excl);
        let mut right = starts.partition_point(|&start| start < hi_excl);
        if left >= right {
            return EarliestDir::Absent;
        }
        left += count;
        right += count;
        let mut best = usize::MAX;
        while left < right {
            if (left & 1) == 1 {
                let val = match tree.get(left) {
                    Some(&entry) => entry,
                    None => usize::MAX,
                };
                best = best.min(val);
                left += 1;
            }
            if (right & 1) == 1 {
                right -= 1;
                let val = match tree.get(right) {
                    Some(&entry) => entry,
                    None => usize::MAX,
                };
                best = best.min(val);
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

/// Flat CSR storage of dominance-pruned `Contain` intervals per target.
struct ContainTable {
    /// Concatenated non-dominated `Contain` intervals across all targets.
    entries: Vec<ContainEntry>,
    /// Per-target `[start, end)` bounds into `entries`.
    ranges: Vec<SliceRange>,
}

impl ContainTable {
    /// Build a flat CSR dominance-pruned `Contain` table from `(target_id, ContainEntry)` pairs.
    fn build(raw: &mut [(usize, ContainEntry)], num_targets: usize) -> Self {
        if raw.is_empty() {
            return Self {
                entries: Vec::new(),
                ranges: Vec::new(),
            };
        }
        raw.sort_unstable_by_key(|&(target_id, entry)| (target_id, entry.dir_idx.0));
        let mut entries: Vec<ContainEntry> = Vec::with_capacity(raw.len());
        let mut ranges = vec![SliceRange { start: 0, end: 0 }; num_targets];
        let mut cur_target = usize::MAX;
        let mut seg_start = 0_usize;
        for &(target_id, entry) in raw.iter() {
            if target_id != cur_target {
                if cur_target < num_targets
                    && let Some(slot) = ranges.get_mut(cur_target)
                {
                    *slot = SliceRange {
                        start: seg_start,
                        end: entries.len(),
                    };
                }
                cur_target = target_id;
                seg_start = entries.len();
            }
            let dominated = entries.len() > seg_start
                && entries
                    .last()
                    .is_some_and(|prev| prev.start <= entry.start && entry.end <= prev.end);
            if !dominated {
                entries.push(entry);
            }
        }
        if cur_target < num_targets
            && let Some(slot) = ranges.get_mut(cur_target)
        {
            *slot = SliceRange {
                start: seg_start,
                end: entries.len(),
            };
        }
        Self { entries, ranges }
    }

    /// Query the earliest `RangeSpanScope::Contain` directive fully enclosing `hit` for `target_id`.
    #[inline]
    fn query(&self, target_id: usize, hit: DirectHit) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id) else {
            return EarliestDir::Absent;
        };
        let Some(slice) = self.entries.get(range.start..range.end) else {
            return EarliestDir::Absent;
        };
        if slice.is_empty() {
            return EarliestDir::Absent;
        }
        let idx = slice.partition_point(|entry| entry.end < hit.end);
        match slice.get(idx) {
            Some(entry) if entry.start <= hit.start => EarliestDir::At(entry.dir_idx),
            _ => EarliestDir::Absent,
        }
    }
}

/// Flat accumulator collecting all directive targets and scopes in one pass before CSR finalization.
struct DirectiveIndexBuilder<'a> {
    /// Mapping from target bytes to dense target ordinal.
    target_ids: FxHashMap<DirectiveTarget<'a>, usize>,
    /// Earliest file-scoped directive index per target ordinal.
    first_file: Vec<EarliestDir>,
    /// Earliest inline line-scoped directive per `(target_id, line)`.
    by_line: FxHashMap<(usize, Count), Count>,
    /// Tagged wide multi-line intervals awaiting CSR sweep.
    wide_raw: Vec<TaggedInterval>,
    /// Tagged scaled `Overlap` intervals awaiting CSR sweep.
    overlap_raw: Vec<TaggedInterval>,
    /// Tagged `Overlap` start offsets awaiting CSR segment-tree build.
    overlap_starts: Vec<(usize, Offset, Count)>,
    /// Tagged `Contain` intervals awaiting CSR dominance pruning.
    contain_raw: Vec<(usize, ContainEntry)>,
    /// Direct O(1) lookup from `(dir_idx, code_name)` to code entry index.
    code_slots: FxHashMap<(Count, DirectiveTarget<'a>), Count>,
}

impl<'a> DirectiveIndexBuilder<'a> {
    /// Create an empty flat builder with pre-reserved target capacity.
    fn with_capacity(dir_count: usize) -> Self {
        Self {
            target_ids: FxHashMap::default(),
            first_file: Vec::with_capacity(dir_count),
            by_line: FxHashMap::default(),
            wide_raw: Vec::new(),
            overlap_raw: Vec::new(),
            overlap_starts: Vec::new(),
            contain_raw: Vec::new(),
            code_slots: FxHashMap::default(),
        }
    }

    /// Insert one `(target, dir_idx, scope)` directly into flat builder buffers.
    fn record_target_scope(
        &mut self,
        target: DirectiveTarget<'a>,
        dir_idx: Count,
        scope: DirectiveScope,
    ) {
        let target_id = if let Some(&tid) = self.target_ids.get(&target) {
            tid
        } else {
            let tid = self.first_file.len();
            self.first_file.push(EarliestDir::Absent);
            self.target_ids.extend([(target, tid)]);
            tid
        };
        if self
            .first_file
            .get(target_id)
            .is_some_and(|&earliest| !matches!(earliest, EarliestDir::Absent))
        {
            return;
        }
        match scope {
            DirectiveScope::File => {
                if let Some(slot) = self.first_file.get_mut(target_id) {
                    *slot = EarliestDir::At(dir_idx);
                }
            }
            DirectiveScope::Lines { start, end } => {
                if start <= end {
                    if end.0.saturating_sub(start.0) <= INLINE_LINE_RANGE_MAX {
                        for line_num in start.0..=end.0 {
                            let key = (target_id, Count(line_num));
                            if !self.by_line.contains_key(&key) {
                                self.by_line.extend([(key, dir_idx)]);
                            }
                        }
                    } else {
                        let start_u64 = u64::try_from(start.0).unwrap_or(u64::MAX);
                        let end_excl = u64::try_from(end.0).unwrap_or(u64::MAX).saturating_add(1);
                        self.wide_raw.push(TaggedInterval {
                            target_id,
                            start: start_u64,
                            end_excl,
                            dir_idx,
                        });
                    }
                }
            }
            DirectiveScope::Range(MarkedRange { span, scope }) => {
                if span.start <= span.end {
                    match scope {
                        RangeSpanScope::Overlap => {
                            let scaled_start = u64::from(span.start.0).saturating_mul(2);
                            let scaled_end_excl =
                                u64::from(span.end.0).saturating_mul(2).saturating_add(1);
                            self.overlap_raw.push(TaggedInterval {
                                target_id,
                                start: scaled_start,
                                end_excl: scaled_end_excl,
                                dir_idx,
                            });
                            self.overlap_starts.push((target_id, span.start, dir_idx));
                        }
                        RangeSpanScope::Contain => {
                            self.contain_raw.push((
                                target_id,
                                ContainEntry {
                                    start: span.start,
                                    end: span.end,
                                    dir_idx,
                                },
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Insert one parsed directive into its blanket or rule-code targets and code-slot index.
    fn insert_directive(&mut self, dir_idx: Count, dir: &AuditedDirective<'a>) {
        if dir.blanket == Flag::Raised {
            self.record_target_scope(DirectiveTarget(&[]), dir_idx, dir.scope);
            return;
        }
        let index_codes = dir.codes.len() > INLINE_CODE_SCAN_MAX;
        for (code_idx, code) in dir.codes.iter().enumerate() {
            if code.duplicate == Flag::Raised {
                continue;
            }
            if index_codes {
                self.code_slots
                    .extend([((dir_idx, code.name), Count(code_idx))]);
            }
            self.record_target_scope(code.name, dir_idx, dir.scope);
        }
    }

    /// Finalize accumulated directives into an immutable O(1)/O(log D) CSR query index.
    fn finish(mut self) -> AuditDirectiveIndex<'a> {
        let num_targets = self.first_file.len();
        let wide_lines = PointMinTable::build(&self.wide_raw, num_targets);
        let overlap_point = PointMinTable::build(&self.overlap_raw, num_targets);
        let overlap_starts = StartMinTable::build(&mut self.overlap_starts, num_targets);
        let contain = ContainTable::build(&mut self.contain_raw, num_targets);
        AuditDirectiveIndex {
            target_ids: self.target_ids,
            first_file: self.first_file,
            by_line: self.by_line,
            wide_lines,
            overlap_point,
            overlap_starts,
            contain,
            code_slots: self.code_slots,
        }
    }
}

/// Per-file indexed directive lookup table preserving exact source-order priority.
pub(super) struct AuditDirectiveIndex<'a> {
    /// Dense ordinal per target (`DirectiveTarget(&[])` for blanket, rule name bytes for named).
    target_ids: FxHashMap<DirectiveTarget<'a>, usize>,
    /// Earliest file-scoped directive per target ordinal.
    first_file: Vec<EarliestDir>,
    /// Earliest inline line-scoped directive per `(target_id, line)`.
    by_line: FxHashMap<(usize, Count), Count>,
    /// Flat CSR table for wide multi-line scopes.
    wide_lines: PointMinTable,
    /// Flat CSR table answering `Overlap` queries at `hit.start`.
    overlap_point: PointMinTable,
    /// Flat CSR min segment trees answering `Overlap` queries for `hit.start < r.start < hit.end`.
    overlap_starts: StartMinTable,
    /// Flat CSR dominance-pruned `Contain` intervals.
    contain: ContainTable,
    /// Direct O(1) lookup from `(dir_idx, code_name)` to the entry index in `parsed[dir_idx].codes`.
    code_slots: FxHashMap<(Count, DirectiveTarget<'a>), Count>,
}

impl<'a> AuditDirectiveIndex<'a> {
    /// Build an O(1)/O(log D) directive index from `parsed` in ascending source order.
    pub(super) fn build(parsed: &[AuditedDirective<'a>]) -> Self {
        let mut builder = DirectiveIndexBuilder::with_capacity(parsed.len());
        for (idx, dir) in parsed.iter().enumerate() {
            builder.insert_directive(Count(idx), dir);
        }
        builder.finish()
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
        let Some(&target_id) = self.target_ids.get(&target) else {
            return EarliestDir::Absent;
        };
        let mut best = match self.first_file.get(target_id) {
            Some(&earliest) => earliest,
            None => EarliestDir::Absent,
        };
        if let Some(&dir_idx) = self.by_line.get(&(target_id, hit_line)) {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if hit_logical != hit_line
            && let Some(&dir_idx) = self.by_line.get(&(target_id, hit_logical))
        {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if !self.wide_lines.segments.is_empty() {
            let line_u64 = u64::try_from(hit_line.0).unwrap_or(u64::MAX);
            best = best.min(self.wide_lines.query(target_id, line_u64));
            if hit_logical != hit_line {
                let logical_u64 = u64::try_from(hit_logical.0).unwrap_or(u64::MAX);
                best = best.min(self.wide_lines.query(target_id, logical_u64));
            }
        }
        if !self.overlap_point.segments.is_empty() || !self.overlap_starts.starts.is_empty() {
            let base = u64::from(hit.start.0).saturating_mul(2);
            let overlap = if hit.start == hit.end {
                self.overlap_point.query(target_id, base)
            } else {
                let at_start = self.overlap_point.query(target_id, base.saturating_add(1));
                let interior = self
                    .overlap_starts
                    .query_open(target_id, hit.start, hit.end);
                at_start.min(interior)
            };
            best = best.min(overlap);
        }
        best.min(self.contain.query(target_id, hit))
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
