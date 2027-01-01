//! O(1)/O(log D) per-file comment-directive index preserving exact source-order priority for auditing.

use super::super::schema::{
    CodeSlotLookup, ContainEntry, DirCodeKey, MarkedRange, MinSegment, RangeSpanScope,
    RuleDirectiveTarget, SegmentIndex, SliceRange, StartMinEntry, SweepCoord, SweepEvent, SweepOp,
    TaggedContainEntry, TaggedInterval, TargetLineKey, TargetOrdinal,
};
use super::super::types::{
    AuditDirectiveIndex, AuditedDirective, ContainTable, DirectiveIndexBuilder, DirectiveScope,
    EarliestDir, PointMinTable, StartMinTable,
};
use crate::direct_match::concepts::program_ir::schema::CompiledPolicy;
use crate::direct_match::schema::DirectHit;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Maximum inclusive line-span width expanded directly into `by_line` for O(1) lookup.
const INLINE_LINE_RANGE_MAX: usize = 16;

/// Code-list length above which `(dir_idx, code_name) -> code_idx` is hash-indexed for O(1) marking.
pub(super) const INLINE_CODE_SCAN_MAX: usize = 4;

/// Convert a `Count` into a `SweepCoord`, saturating at `u64::MAX` on wider platforms.
#[inline]
fn count_to_sweep_coord(val: Count) -> SweepCoord {
    match u64::try_from(val.0) {
        Ok(raw) => SweepCoord(raw),
        Err(_) => SweepCoord(u64::MAX),
    }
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

/// Sweep sorted endpoint events into flat CSR disjoint minimum-index segments.
fn sweep_events(events: &[SweepEvent], num_targets: Count) -> PointMinTable {
    let mut segments: Vec<MinSegment> = Vec::with_capacity(events.len());
    let mut ranges = vec![
        SliceRange {
            start: SegmentIndex(0),
            end: SegmentIndex(0),
        };
        num_targets.0
    ];
    let mut active: BTreeSet<Count> = BTreeSet::new();
    let mut cur_target = usize::MAX;
    let mut target_seg_start = 0_usize;
    let mut prev_coord = SweepCoord(0);
    let mut has_prev = Flag::Lowered;
    for event in events {
        if event.target_id.0 != cur_target {
            if cur_target < num_targets.0
                && let Some(slot) = ranges.get_mut(cur_target)
            {
                *slot = SliceRange {
                    start: SegmentIndex(target_seg_start),
                    end: SegmentIndex(segments.len()),
                };
            }
            active.clear();
            cur_target = event.target_id.0;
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
                    .is_some_and(|last| last.end_excl == prev_coord && last.min_dir == min_dir);
            if can_merge && let Some(last) = segments.last_mut() {
                last.end_excl = event.coord;
            } else {
                segments.push(MinSegment {
                    start: prev_coord,
                    end_excl: event.coord,
                    min_dir,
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
    if cur_target < num_targets.0
        && let Some(slot) = ranges.get_mut(cur_target)
    {
        *slot = SliceRange {
            start: SegmentIndex(target_seg_start),
            end: SegmentIndex(segments.len()),
        };
    }
    PointMinTable { segments, ranges }
}

/// Build a flat CSR segment table from arbitrary overlapping tagged intervals in one sweep.
fn build_point_min_table(raw: &[TaggedInterval], num_targets: Count) -> PointMinTable {
    if raw.is_empty() {
        return PointMinTable {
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
                dir_idx: interval.dir_idx,
            });
            events.push(SweepEvent {
                target_id: interval.target_id,
                coord: interval.end_excl,
                op: SweepOp::Remove,
                dir_idx: interval.dir_idx,
            });
        }
    }
    events.sort_unstable();
    sweep_events(&events, num_targets)
}

impl PointMinTable {
    /// Return the minimum directive index covering `coord` for `target_id`.
    #[inline]
    fn query(&self, target_id: TargetOrdinal, coord: SweepCoord) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id.0) else {
            return EarliestDir::Absent;
        };
        let Some(segs) = self.segments.get(range.start.0..range.end.0) else {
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

impl StartMinTable {
    /// Populate one target's sorted starts and bottom-up min segment tree slice.
    fn append_target_run(&mut self, target_id: TargetOrdinal, run: &[StartMinEntry]) {
        let seg_base = self.starts.len();
        let count = run.len();
        for entry in run {
            self.starts.push(entry.start);
        }
        if let Some(tree) = self.tree.get_mut(seg_base * 2..(seg_base + count) * 2) {
            for (idx, entry) in run.iter().enumerate() {
                if let Some(leaf) = tree.get_mut(count + idx) {
                    *leaf = entry.dir_idx;
                }
            }
            for idx in (1..count).rev() {
                let left_val = match tree.get(idx * 2) {
                    Some(&val) => val.0,
                    None => usize::MAX,
                };
                let right_val = match tree.get(idx * 2 + 1) {
                    Some(&val) => val.0,
                    None => usize::MAX,
                };
                if let Some(slot) = tree.get_mut(idx) {
                    *slot = Count(left_val.min(right_val));
                }
            }
        }
        if let Some(slot) = self.ranges.get_mut(target_id.0) {
            *slot = SliceRange {
                start: SegmentIndex(seg_base),
                end: SegmentIndex(seg_base + count),
            };
        }
    }

    /// Return the minimum directive index for `target_id` with `lo_excl < start < hi_excl`.
    #[inline]
    fn query_open(
        &self,
        target_id: TargetOrdinal,
        lo_excl: Offset,
        hi_excl: Offset,
    ) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id.0) else {
            return EarliestDir::Absent;
        };
        let count = range.end.0.saturating_sub(range.start.0);
        if count == 0 || lo_excl >= hi_excl {
            return EarliestDir::Absent;
        }
        let Some(starts) = self.starts.get(range.start.0..range.end.0) else {
            return EarliestDir::Absent;
        };
        let Some(tree) = self.tree.get(range.start.0 * 2..range.end.0 * 2) else {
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
                    Some(&entry) => entry.0,
                    None => usize::MAX,
                };
                best = best.min(val);
                left += 1;
            }
            if (right & 1) == 1 {
                right -= 1;
                let val = match tree.get(right) {
                    Some(&entry) => entry.0,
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

/// Build flat CSR min segment trees from tagged overlap start entries.
fn build_start_min_table(mut entries: Vec<StartMinEntry>, num_targets: Count) -> StartMinTable {
    if entries.is_empty() {
        return StartMinTable {
            starts: Vec::new(),
            tree: Vec::new(),
            ranges: Vec::new(),
        };
    }
    entries.sort_unstable_by_key(|entry| (entry.target_id, entry.start, entry.dir_idx));
    let total = entries.len();
    let mut table = StartMinTable {
        starts: Vec::with_capacity(total),
        tree: vec![Count(usize::MAX); total.saturating_mul(2)],
        ranges: vec![
            SliceRange {
                start: SegmentIndex(0),
                end: SegmentIndex(0),
            };
            num_targets.0
        ],
    };
    let mut run_start = 0_usize;
    while let Some(first) = entries.get(run_start) {
        let target_id = first.target_id;
        let Some(tail) = entries.get(run_start..) else {
            break;
        };
        let run_len = tail.partition_point(|entry| entry.target_id == target_id);
        let run_end = run_start + run_len;
        if let Some(run) = entries.get(run_start..run_end) {
            table.append_target_run(target_id, run);
        }
        run_start = run_end;
    }
    table
}

/// Build a flat CSR dominance-pruned `Contain` table from sorted tagged entries.
fn build_contain_table(raw: &[TaggedContainEntry], num_targets: Count) -> ContainTable {
    if raw.is_empty() {
        return ContainTable {
            entries: Vec::new(),
            ranges: Vec::new(),
        };
    }
    let mut entries: Vec<ContainEntry> = Vec::with_capacity(raw.len());
    let mut ranges = vec![
        SliceRange {
            start: SegmentIndex(0),
            end: SegmentIndex(0),
        };
        num_targets.0
    ];
    let mut cur_target = usize::MAX;
    let mut seg_start = 0_usize;
    for item in raw {
        if item.target_id.0 != cur_target {
            if cur_target < num_targets.0
                && let Some(slot) = ranges.get_mut(cur_target)
            {
                *slot = SliceRange {
                    start: SegmentIndex(seg_start),
                    end: SegmentIndex(entries.len()),
                };
            }
            cur_target = item.target_id.0;
            seg_start = entries.len();
        }
        let dominated = entries.len() > seg_start
            && entries
                .last()
                .is_some_and(|prev| prev.start <= item.entry.start && item.entry.end <= prev.end);
        if !dominated {
            entries.push(item.entry);
        }
    }
    if cur_target < num_targets.0
        && let Some(slot) = ranges.get_mut(cur_target)
    {
        *slot = SliceRange {
            start: SegmentIndex(seg_start),
            end: SegmentIndex(entries.len()),
        };
    }
    ContainTable { entries, ranges }
}

impl ContainTable {
    /// Query the earliest `RangeSpanScope::Contain` directive fully enclosing `hit` for `target_id`.
    #[inline]
    fn query(&self, target_id: TargetOrdinal, hit: DirectHit) -> EarliestDir {
        let Some(range) = self.ranges.get(target_id.0) else {
            return EarliestDir::Absent;
        };
        let Some(slice) = self.entries.get(range.start.0..range.end.0) else {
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

impl<'a> DirectiveIndexBuilder<'a> {
    /// Insert one `(target, dir_idx, scope)` directly into flat builder buffers.
    fn record_target_scope(
        &mut self,
        target: RuleDirectiveTarget<'a>,
        dir_idx: Count,
        scope: DirectiveScope,
    ) {
        let target_id = if let Some(&tid) = self.target_ids.get(&target) {
            tid
        } else {
            let tid = TargetOrdinal(self.first_file.len());
            self.first_file.push(EarliestDir::Absent);
            self.target_ids.extend([(target, tid)]);
            tid
        };
        if self
            .first_file
            .get(target_id.0)
            .is_some_and(|&earliest| !matches!(earliest, EarliestDir::Absent))
        {
            return;
        }
        match scope {
            DirectiveScope::File => {
                if let Some(slot) = self.first_file.get_mut(target_id.0) {
                    *slot = EarliestDir::At(dir_idx);
                }
            }
            DirectiveScope::Lines { start, end } => {
                if start <= end {
                    if end.0.saturating_sub(start.0) <= INLINE_LINE_RANGE_MAX {
                        for line_num in start.0..=end.0 {
                            let key = TargetLineKey {
                                target_id,
                                line: Count(line_num),
                            };
                            if !self.by_line.contains_key(&key) {
                                self.by_line.extend([(key, dir_idx)]);
                            }
                        }
                    } else {
                        let start_coord = count_to_sweep_coord(start);
                        let end_excl = SweepCoord(count_to_sweep_coord(end).0.saturating_add(1));
                        self.wide_raw.push(TaggedInterval {
                            target_id,
                            start: start_coord,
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
                            let scaled_start =
                                SweepCoord(u64::from(span.start.0).saturating_mul(2));
                            let scaled_end_excl = SweepCoord(
                                u64::from(span.end.0).saturating_mul(2).saturating_add(1),
                            );
                            self.overlap_raw.push(TaggedInterval {
                                target_id,
                                start: scaled_start,
                                end_excl: scaled_end_excl,
                                dir_idx,
                            });
                            self.overlap_starts.push(StartMinEntry {
                                target_id,
                                start: span.start,
                                dir_idx,
                            });
                        }
                        RangeSpanScope::Contain => {
                            self.contain_raw.push(TaggedContainEntry {
                                target_id,
                                entry: ContainEntry {
                                    start: span.start,
                                    end: span.end,
                                    dir_idx,
                                },
                            });
                        }
                    }
                }
            }
        }
    }

    /// Insert one parsed directive into its blanket or rule-code targets and code-slot index.
    fn insert_directive(&mut self, dir_idx: Count, dir: &AuditedDirective<'a>) {
        if dir.blanket == Flag::Raised {
            self.record_target_scope(RuleDirectiveTarget(&[]), dir_idx, dir.scope);
            return;
        }
        let index_codes = dir.codes.len() > INLINE_CODE_SCAN_MAX;
        for (code_idx, code) in dir.codes.iter().enumerate() {
            if code.duplicate == Flag::Raised {
                continue;
            }
            if index_codes {
                self.code_slots.extend([(
                    DirCodeKey {
                        dir_idx,
                        code: code.name,
                    },
                    Count(code_idx),
                )]);
            }
            self.record_target_scope(code.name, dir_idx, dir.scope);
        }
    }

    /// Finalize accumulated directives into an immutable O(1)/O(log D) CSR query index.
    fn finish(mut self) -> AuditDirectiveIndex<'a> {
        let num_targets = Count(self.first_file.len());
        let wide_lines = build_point_min_table(&self.wide_raw, num_targets);
        let overlap_point = build_point_min_table(&self.overlap_raw, num_targets);
        let overlap_starts = build_start_min_table(self.overlap_starts, num_targets);
        self.contain_raw
            .sort_unstable_by_key(|item| (item.target_id, item.entry.dir_idx));
        let contain = build_contain_table(&self.contain_raw, num_targets);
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

/// Build an O(1)/O(log D) directive index from `parsed` in ascending source order.
pub(super) fn build_audit_directive_index<'a>(
    parsed: &[AuditedDirective<'a>],
) -> AuditDirectiveIndex<'a> {
    let mut builder = DirectiveIndexBuilder {
        target_ids: FxHashMap::with_hasher(FxBuildHasher),
        first_file: Vec::with_capacity(parsed.len()),
        by_line: FxHashMap::with_hasher(FxBuildHasher),
        wide_raw: Vec::new(),
        overlap_raw: Vec::new(),
        overlap_starts: Vec::new(),
        contain_raw: Vec::new(),
        code_slots: FxHashMap::with_hasher(FxBuildHasher),
    };
    for (idx, dir) in parsed.iter().enumerate() {
        builder.insert_directive(Count(idx), dir);
    }
    builder.finish()
}

impl AuditDirectiveIndex<'_> {
    /// Look up the zero-based index of `code` inside `parsed[dir_idx].codes` in O(1).
    #[inline]
    pub(super) fn code_slot(
        &self,
        dir_idx: Count,
        code: RuleDirectiveTarget<'_>,
    ) -> CodeSlotLookup {
        match self.code_slots.get(&DirCodeKey { dir_idx, code }).copied() {
            Some(slot) => CodeSlotLookup::At(slot),
            None => CodeSlotLookup::Absent,
        }
    }

    /// Query a single target key against `(hit, hit_line, hit_logical)`.
    #[inline]
    fn query_target(
        &self,
        target: RuleDirectiveTarget<'_>,
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> EarliestDir {
        let Some(&target_id) = self.target_ids.get(&target) else {
            return EarliestDir::Absent;
        };
        let mut best = match self.first_file.get(target_id.0) {
            Some(&earliest) => earliest,
            None => EarliestDir::Absent,
        };
        if let Some(&dir_idx) = self.by_line.get(&TargetLineKey {
            target_id,
            line: hit_line,
        }) {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if hit_logical != hit_line
            && let Some(&dir_idx) = self.by_line.get(&TargetLineKey {
                target_id,
                line: hit_logical,
            })
        {
            best = best.min(EarliestDir::At(dir_idx));
        }
        if !self.wide_lines.segments.is_empty() {
            let line_coord = count_to_sweep_coord(hit_line);
            best = best.min(self.wide_lines.query(target_id, line_coord));
            if hit_logical != hit_line {
                let logical_coord = count_to_sweep_coord(hit_logical);
                best = best.min(self.wide_lines.query(target_id, logical_coord));
            }
        }
        if !self.overlap_point.segments.is_empty() || !self.overlap_starts.starts.is_empty() {
            let base = u64::from(hit.start.0).saturating_mul(2);
            let overlap = if hit.start == hit.end {
                self.overlap_point.query(target_id, SweepCoord(base))
            } else {
                let at_start = self
                    .overlap_point
                    .query(target_id, SweepCoord(base.saturating_add(1)));
                let interior = self
                    .overlap_starts
                    .query_open(target_id, hit.start, hit.end);
                at_start.min(interior)
            };
            best = best.min(overlap);
        }
        best.min(self.contain.query(target_id, hit))
    }

    /// Return the earliest directive index in `parsed` suppressing `hit` for `policy`.
    pub(super) fn find_first_match(
        &self,
        policy: &CompiledPolicy,
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> EarliestDir {
        let mut best = self.query_target(RuleDirectiveTarget(&[]), hit, hit_line, hit_logical);
        if let CompiledPolicy::Comments(rules) = policy {
            for rule in rules {
                best = best.min(self.query_target(
                    RuleDirectiveTarget(rule.as_bytes()),
                    hit,
                    hit_line,
                    hit_logical,
                ));
            }
        }
        best
    }
}
