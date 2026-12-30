//! O(log B) Euler-tour + O(log^2 B) Merge-Sort Tree output-sensitive cursor over flat CSR buckets.

use super::super::constants::MST_STACK_CAP;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    CachedDescNode, DescBucketKey, DescBucketRef, HashedKey, KeyHash, MstNext, MstOffset,
    MstScanDir, MstStackFrame, NO_MST_OFFSET, PeekDescIdx, PreorderPos, StopRegionId, WorkSteps,
};
use super::super::types::{
    DescBucketCursor, DescBucketPeek, DescBucketRange, DescKeyCache, DescKeyIndex, DescKeyedPlan,
    DescProbeCursor, DescProbeState,
};
use super::{
    DescBucketCursorSteps, DescCursorPop, DescRangeSteps, FlagSteps, MatcherSessionService,
    MstNextSteps, descendant_keyed_euler,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag, Offset};
use std::cmp::Ordering;
use std::slice;

impl DescBucketRange {
    /// Return `Flag::Raised` when no indices remain in this range.
    #[inline]
    pub(super) const fn is_empty(self) -> Flag {
        if self.lo.0 >= self.hi.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Construct an empty exhausted `DescBucketCursor`.
const fn empty_desc_bucket_cursor(hash: KeyHash) -> DescBucketCursor {
    DescBucketCursor {
        hash,
        range: DescBucketRange {
            lo: Count(0),
            hi: Count(0),
        },
        mst_off: NO_MST_OFFSET,
        peek: DescBucketPeek::Exhausted,
    }
}

/// Borrow the grammar-preorder candidate-index slice stored for `bucket` inside `idx_slot`.
#[inline]
fn bucket_preorder_slice<'a, Node>(
    idx_slot: &'a DescKeyIndex<Node>,
    bucket: &'a DescBucketRef,
) -> Result<&'a [Count], WalkError> {
    match bucket {
        DescBucketRef::One(single) => Ok(slice::from_ref(single)),
        DescBucketRef::Span { start, len, .. } => {
            let Ok(lo) = usize::try_from(start.0) else {
                return Err(WalkError::Library);
            };
            let Ok(count) = usize::try_from(len.0) else {
                return Err(WalkError::Library);
            };
            let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
            idx_slot
                .bucket_preorder
                .get(lo..hi)
                .ok_or(WalkError::Library)
        }
    }
}

/// Binary-search `preorder` slice for strict descendants with `enter in [owner_enter + 1, owner_exit)`.
fn euler_range_in_preorder<Node>(
    idxs: &[Count],
    cands: &[CachedDescNode<Node>],
    owner_enter: PreorderPos,
    owner_exit: PreorderPos,
) -> Result<DescRangeSteps, WalkError> {
    let min_enter = PreorderPos(owner_enter.0.checked_add(1).ok_or(WalkError::Library)?);
    if min_enter >= owner_exit || idxs.is_empty() {
        return Ok(DescRangeSteps {
            range: DescBucketRange {
                lo: Count(0),
                hi: Count(0),
            },
            steps: WorkSteps(0),
        });
    }
    let mut steps = 0_u64;
    let mut lo_l = 0_usize;
    let mut lo_r = idxs.len();
    while lo_l < lo_r {
        steps = steps.saturating_add(1);
        let mid = lo_l + (lo_r - lo_l) / 2;
        let cand_idx = idxs.get(mid).ok_or(WalkError::Library)?;
        let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
        if cand.enter < min_enter {
            lo_l = mid + 1;
        } else {
            lo_r = mid;
        }
    }
    let lo = lo_l;
    let mut hi_l = lo;
    let mut hi_r = idxs.len();
    while hi_l < hi_r {
        steps = steps.saturating_add(1);
        let mid = hi_l + (hi_r - hi_l) / 2;
        let cand_idx = idxs.get(mid).ok_or(WalkError::Library)?;
        let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
        if cand.enter < owner_exit {
            hi_l = mid + 1;
        } else {
            hi_r = mid;
        }
    }
    Ok(DescRangeSteps {
        range: DescBucketRange {
            lo: Count(lo),
            hi: Count(hi_l),
        },
        steps: WorkSteps(steps),
    })
}

/// Binary-search a start-monotonic slice `idxs[range]` for `[min_start, max_start]`.
fn span_range_in_monotonic<Node>(
    idxs: &[Count],
    range: DescBucketRange,
    cands: &[CachedDescNode<Node>],
    min_start: Offset,
    max_start: Offset,
) -> Result<DescRangeSteps, WalkError> {
    if range.is_empty() == Flag::Raised || (min_start.0 == 0 && max_start.0 == u32::MAX) {
        return Ok(DescRangeSteps {
            range,
            steps: WorkSteps(0),
        });
    }
    let mut steps = 0_u64;
    let lo = if min_start.0 > 0 {
        let mut bl = range.lo.0;
        let mut br = range.hi.0;
        while bl < br {
            steps = steps.saturating_add(1);
            let mid = bl + (br - bl) / 2;
            let cand_idx = idxs.get(mid).ok_or(WalkError::Library)?;
            let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
            if cand.start < min_start {
                bl = mid + 1;
            } else {
                br = mid;
            }
        }
        bl
    } else {
        range.lo.0
    };
    let hi = if max_start.0 < u32::MAX {
        let mut bl = lo;
        let mut br = range.hi.0;
        while bl < br {
            steps = steps.saturating_add(1);
            let mid = bl + (br - bl) / 2;
            let cand_idx = idxs.get(mid).ok_or(WalkError::Library)?;
            let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
            if cand.start <= max_start {
                bl = mid + 1;
            } else {
                br = mid;
            }
        }
        bl
    } else {
        range.hi.0
    };
    Ok(DescRangeSteps {
        range: DescBucketRange {
            lo: Count(lo),
            hi: Count(hi),
        },
        steps: WorkSteps(steps),
    })
}

/// Test whether sorted `slice` contains any value in `[min_start, max_start]`.
#[inline]
fn sorted_slice_has_in_range(slice: &[Offset], min_start: Offset, max_start: Offset) -> FlagSteps {
    let Some(&first) = slice.first() else {
        return FlagSteps {
            found: Flag::Lowered,
            steps: WorkSteps(1),
        };
    };
    let Some(&last) = slice.last() else {
        return FlagSteps {
            found: Flag::Lowered,
            steps: WorkSteps(1),
        };
    };
    if last < min_start || first > max_start {
        return FlagSteps {
            found: Flag::Lowered,
            steps: WorkSteps(1),
        };
    }
    if first >= min_start && last <= max_start {
        return FlagSteps {
            found: Flag::Raised,
            steps: WorkSteps(1),
        };
    }
    let idx = slice.partition_point(|&val| val < min_start);
    let steps = u64::from(slice.len().bit_width()).max(1);
    let found = if slice.get(idx).is_some_and(|&val| val <= max_start) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    FlagSteps {
        found,
        steps: WorkSteps(steps),
    }
}

/// Output-sensitive O(log^2 B) query finding the exact next qualifying candidate in a non-monotonic bucket.
fn find_next_in_mst<Node>(
    idx_slot: &DescKeyIndex<Node>,
    preorder: &[Count],
    mst_off: MstOffset,
    range: DescBucketRange,
    min_start: Offset,
    max_start: Offset,
    dir: MstScanDir,
) -> Result<MstNextSteps, WalkError> {
    let len = preorder.len();
    if range.is_empty() == Flag::Raised || len == 0 {
        return Ok(MstNextSteps {
            next: MstNext::None,
            steps: WorkSteps(0),
        });
    }
    let levels = descendant_keyed_euler::mst_levels(Count(len)).0;
    let Ok(mst_base) = usize::try_from(mst_off.0) else {
        return Err(WalkError::Library);
    };
    let root_lvl = Count(levels.saturating_sub(1));
    let mut stack = [MstStackFrame {
        lvl: Count(0),
        left: Count(0),
    }; MST_STACK_CAP];
    let first_slot = stack.first_mut().ok_or(WalkError::Library)?;
    *first_slot = MstStackFrame {
        lvl: root_lvl,
        left: Count(0),
    };
    let mut sp = 1_usize;
    let mut steps = 0_u64;
    while sp > 0 {
        sp -= 1;
        let frame = *stack.get(sp).ok_or(WalkError::Library)?;
        let lvl = frame.lvl.0;
        let left = frame.left.0;
        let width = 1_usize << lvl;
        let right = left.saturating_add(width).min(len);
        if right <= range.lo.0 || left >= range.hi.0 {
            continue;
        }
        if lvl == 0 {
            steps = steps.saturating_add(1);
            let cand_idx = *preorder.get(left).ok_or(WalkError::Library)?;
            let start = idx_slot
                .cands
                .get(cand_idx.0)
                .ok_or(WalkError::Library)?
                .start;
            if start >= min_start && start <= max_start {
                return Ok(MstNextSteps {
                    next: MstNext::Found {
                        pos: Count(left),
                        cand_idx,
                    },
                    steps: WorkSteps(steps),
                });
            }
            continue;
        }
        let lvl_off = mst_base
            .checked_add((lvl - 1).checked_mul(len).ok_or(WalkError::Library)?)
            .ok_or(WalkError::Library)?;
        let slice_lo = lvl_off.checked_add(left).ok_or(WalkError::Library)?;
        let slice_hi = lvl_off.checked_add(right).ok_or(WalkError::Library)?;
        let sorted_block = idx_slot
            .bucket_mst_starts
            .get(slice_lo..slice_hi)
            .ok_or(WalkError::Library)?;
        let check = sorted_slice_has_in_range(sorted_block, min_start, max_start);
        steps = steps.saturating_add(check.steps.0);
        if check.found == Flag::Lowered {
            continue;
        }
        let half = 1_usize << (lvl - 1);
        let mid = left.saturating_add(half);
        let has_left = range.lo.0 < mid;
        let has_right = mid < len && mid < range.hi.0;
        let child_lvl = Count(lvl - 1);
        match dir {
            MstScanDir::Forward => {
                if has_right {
                    let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                    *slot = MstStackFrame {
                        lvl: child_lvl,
                        left: Count(mid),
                    };
                    sp += 1;
                }
                if has_left {
                    let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                    *slot = MstStackFrame {
                        lvl: child_lvl,
                        left: Count(left),
                    };
                    sp += 1;
                }
            }
            MstScanDir::Reverse => {
                if has_left {
                    let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                    *slot = MstStackFrame {
                        lvl: child_lvl,
                        left: Count(left),
                    };
                    sp += 1;
                }
                if has_right {
                    let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                    *slot = MstStackFrame {
                        lvl: child_lvl,
                        left: Count(mid),
                    };
                    sp += 1;
                }
            }
        }
    }
    Ok(MstNextSteps {
        next: MstNext::None,
        steps: WorkSteps(steps),
    })
}

impl DescBucketCursor {
    /// Return `Flag::Raised` if no further candidates can come from this bucket.
    #[inline]
    const fn is_exhausted(&self) -> Flag {
        if matches!(self.peek, DescBucketPeek::Exhausted)
            || (matches!(self.peek, DescBucketPeek::Pending) && self.range.lo.0 >= self.range.hi.0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Ensure `self.peek` holds the next qualifying candidate (or `Exhausted`) in `dir` order.
    fn ensure_peek<Node>(
        &mut self,
        idx_slot: &DescKeyIndex<Node>,
        region: StopRegionId,
        min_start: Offset,
        max_start: Offset,
        dir: MstScanDir,
    ) -> Result<WorkSteps, WalkError> {
        if !matches!(self.peek, DescBucketPeek::Pending) {
            return Ok(WorkSteps(0));
        }
        if self.range.is_empty() == Flag::Raised {
            self.peek = DescBucketPeek::Exhausted;
            return Ok(WorkSteps(0));
        }
        let bucket = idx_slot
            .buckets
            .get(&DescBucketKey {
                hash: self.hash,
                stop_region: region,
            })
            .ok_or(WalkError::Library)?;
        let preorder = bucket_preorder_slice(idx_slot, bucket)?;
        if self.mst_off == NO_MST_OFFSET {
            let pos = match dir {
                MstScanDir::Forward => self.range.lo,
                MstScanDir::Reverse => Count(self.range.hi.0 - 1),
            };
            let cand_idx = *preorder.get(pos.0).ok_or(WalkError::Library)?;
            self.peek = DescBucketPeek::Ready { pos, cand_idx };
            return Ok(WorkSteps(0));
        }
        let res = find_next_in_mst(
            idx_slot,
            preorder,
            self.mst_off,
            self.range,
            min_start,
            max_start,
            dir,
        )?;
        match res.next {
            MstNext::Found { pos, cand_idx } => {
                self.peek = DescBucketPeek::Ready { pos, cand_idx };
            }
            MstNext::None => {
                self.range.lo = self.range.hi;
                self.peek = DescBucketPeek::Exhausted;
            }
        }
        Ok(res.steps)
    }

    /// Consume the currently peeked candidate in ascending order.
    #[inline]
    fn consume_fwd(&mut self) {
        if let DescBucketPeek::Ready { pos, .. } = self.peek {
            self.range.lo = Count(pos.0.saturating_add(1));
        }
        self.peek = if self.range.is_empty() == Flag::Raised {
            DescBucketPeek::Exhausted
        } else {
            DescBucketPeek::Pending
        };
    }

    /// Consume the currently peeked candidate in descending (`CollectLast`) order.
    #[inline]
    fn consume_rev(&mut self) {
        if let DescBucketPeek::Ready { pos, .. } = self.peek {
            self.range.hi = pos;
        }
        self.peek = if self.range.is_empty() == Flag::Raised {
            DescBucketPeek::Exhausted
        } else {
            DescBucketPeek::Pending
        };
    }
}

impl DescProbeCursor {
    /// Return `Flag::Raised` when no candidates remain in either bucket.
    #[inline]
    pub(super) const fn is_empty(&self) -> Flag {
        if matches!(self.first.is_exhausted(), Flag::Raised)
            && (matches!(self.use_second, Flag::Lowered)
                || matches!(self.second.is_exhausted(), Flag::Raised))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Mark both bucket cursors exhausted immediately.
    #[inline]
    pub(super) fn mark_empty(&mut self) {
        self.first.peek = DescBucketPeek::Exhausted;
        self.second.peek = DescBucketPeek::Exhausted;
        self.use_second = Flag::Lowered;
    }

    /// Pop the next deduplicated qualifying candidate index in ascending grammar preorder.
    pub(super) fn pop_next_fwd<Node>(
        &mut self,
        cache: &DescKeyCache<Node>,
    ) -> Result<DescCursorPop, WalkError> {
        let idx_slot = cache.slots.get(self.dslot.0).ok_or(WalkError::Library)?;
        let steps_a = self.first.ensure_peek(
            idx_slot,
            self.stop_region,
            self.min_end_req,
            self.max_start_allowed,
            MstScanDir::Forward,
        )?;
        let steps_b = if self.use_second == Flag::Raised {
            self.second.ensure_peek(
                idx_slot,
                self.stop_region,
                self.min_end_req,
                self.max_start_allowed,
                MstScanDir::Forward,
            )?
        } else {
            WorkSteps(0)
        };
        let steps = WorkSteps(steps_a.0.saturating_add(steps_b.0));
        let peek_a = match self.first.peek {
            DescBucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
            DescBucketPeek::Pending | DescBucketPeek::Exhausted => PeekDescIdx::None,
        };
        let peek_b = if self.use_second == Flag::Raised {
            match self.second.peek {
                DescBucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
                DescBucketPeek::Pending | DescBucketPeek::Exhausted => PeekDescIdx::None,
            }
        } else {
            PeekDescIdx::None
        };
        let popped = match (peek_a, peek_b) {
            (PeekDescIdx::None, PeekDescIdx::None) => PeekDescIdx::None,
            (PeekDescIdx::Some(idx_a), PeekDescIdx::None) => {
                self.first.consume_fwd();
                PeekDescIdx::Some(idx_a)
            }
            (PeekDescIdx::None, PeekDescIdx::Some(idx_b)) => {
                self.second.consume_fwd();
                PeekDescIdx::Some(idx_b)
            }
            (PeekDescIdx::Some(idx_a), PeekDescIdx::Some(idx_b)) => match idx_a.0.cmp(&idx_b.0) {
                Ordering::Less => {
                    self.first.consume_fwd();
                    PeekDescIdx::Some(idx_a)
                }
                Ordering::Greater => {
                    self.second.consume_fwd();
                    PeekDescIdx::Some(idx_b)
                }
                Ordering::Equal => {
                    self.first.consume_fwd();
                    self.second.consume_fwd();
                    PeekDescIdx::Some(idx_a)
                }
            },
        };
        Ok(DescCursorPop { popped, steps })
    }

    /// Pop the next deduplicated qualifying candidate index in descending (`CollectLast`) preorder.
    pub(super) fn pop_next_rev<Node>(
        &mut self,
        cache: &DescKeyCache<Node>,
    ) -> Result<DescCursorPop, WalkError> {
        let idx_slot = cache.slots.get(self.dslot.0).ok_or(WalkError::Library)?;
        let steps_a = self.first.ensure_peek(
            idx_slot,
            self.stop_region,
            self.min_end_req,
            self.max_start_allowed,
            MstScanDir::Reverse,
        )?;
        let steps_b = if self.use_second == Flag::Raised {
            self.second.ensure_peek(
                idx_slot,
                self.stop_region,
                self.min_end_req,
                self.max_start_allowed,
                MstScanDir::Reverse,
            )?
        } else {
            WorkSteps(0)
        };
        let steps = WorkSteps(steps_a.0.saturating_add(steps_b.0));
        let peek_a = match self.first.peek {
            DescBucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
            DescBucketPeek::Pending | DescBucketPeek::Exhausted => PeekDescIdx::None,
        };
        let peek_b = if self.use_second == Flag::Raised {
            match self.second.peek {
                DescBucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
                DescBucketPeek::Pending | DescBucketPeek::Exhausted => PeekDescIdx::None,
            }
        } else {
            PeekDescIdx::None
        };
        let popped = match (peek_a, peek_b) {
            (PeekDescIdx::None, PeekDescIdx::None) => PeekDescIdx::None,
            (PeekDescIdx::Some(idx_a), PeekDescIdx::None) => {
                self.first.consume_rev();
                PeekDescIdx::Some(idx_a)
            }
            (PeekDescIdx::None, PeekDescIdx::Some(idx_b)) => {
                self.second.consume_rev();
                PeekDescIdx::Some(idx_b)
            }
            (PeekDescIdx::Some(idx_a), PeekDescIdx::Some(idx_b)) => match idx_b.0.cmp(&idx_a.0) {
                Ordering::Less => {
                    self.first.consume_rev();
                    PeekDescIdx::Some(idx_a)
                }
                Ordering::Greater => {
                    self.second.consume_rev();
                    PeekDescIdx::Some(idx_b)
                }
                Ordering::Equal => {
                    self.first.consume_rev();
                    self.second.consume_rev();
                    PeekDescIdx::Some(idx_a)
                }
            },
        };
        Ok(DescCursorPop { popped, steps })
    }
}

/// Plan one bucket's Euler-tour range and optional monotonic span range.
fn plan_bucket_cursor<Node>(
    idx_slot: &DescKeyIndex<Node>,
    probe: DescProbeState,
    hash: KeyHash,
    min_start: Offset,
    max_start: Offset,
) -> Result<DescBucketCursorSteps, WalkError> {
    let Some(bucket) = idx_slot.buckets.get(&DescBucketKey {
        hash,
        stop_region: probe.owner_region,
    }) else {
        return Ok(DescBucketCursorSteps {
            cursor: empty_desc_bucket_cursor(hash),
            steps: WorkSteps(1),
        });
    };
    let cands = idx_slot.cands.as_slice();
    let preorder = bucket_preorder_slice(idx_slot, bucket)?;
    let euler = euler_range_in_preorder(preorder, cands, probe.owner_enter, probe.owner_exit)?;
    if euler.range.is_empty() == Flag::Raised {
        return Ok(DescBucketCursorSteps {
            cursor: empty_desc_bucket_cursor(hash),
            steps: euler.steps,
        });
    }
    let has_span_bounds = min_start.0 > 0 || max_start.0 < u32::MAX;
    let bucket_mst_off = match *bucket {
        DescBucketRef::One(_) => NO_MST_OFFSET,
        DescBucketRef::Span { mst_off, .. } => mst_off,
    };
    if bucket_mst_off == NO_MST_OFFSET {
        let span = if has_span_bounds {
            span_range_in_monotonic(preorder, euler.range, cands, min_start, max_start)?
        } else {
            DescRangeSteps {
                range: euler.range,
                steps: WorkSteps(0),
            }
        };
        let peek = if span.range.is_empty() == Flag::Raised {
            DescBucketPeek::Exhausted
        } else {
            DescBucketPeek::Pending
        };
        return Ok(DescBucketCursorSteps {
            cursor: DescBucketCursor {
                hash,
                range: span.range,
                mst_off: NO_MST_OFFSET,
                peek,
            },
            steps: WorkSteps(euler.steps.0.saturating_add(span.steps.0)),
        });
    }
    let effective_mst = if has_span_bounds {
        bucket_mst_off
    } else {
        NO_MST_OFFSET
    };
    Ok(DescBucketCursorSteps {
        cursor: DescBucketCursor {
            hash,
            range: euler.range,
            mst_off: effective_mst,
            peek: DescBucketPeek::Pending,
        },
        steps: euler.steps,
    })
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Build the zero-alloc output-sensitive `DescProbeCursor` for `probe` and `plan`, accounting all work in `probe_work_steps`.
    pub(super) fn init_desc_cursor(
        &mut self,
        probe: DescProbeState,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<DescProbeCursor, WalkError> {
        let (hash_a, use_second, hash_b) = match probe.wanted_hash {
            HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
            HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
        };
        let (first, second) = {
            let idx_slot = self
                .state
                .desc_index
                .slots
                .get(probe.dslot.0)
                .ok_or(WalkError::Library)?;
            let first = plan_bucket_cursor(
                idx_slot,
                probe,
                hash_a,
                plan.min_end_req,
                plan.max_start_allowed,
            )?;
            let second = if use_second == Flag::Raised {
                plan_bucket_cursor(
                    idx_slot,
                    probe,
                    hash_b,
                    plan.min_end_req,
                    plan.max_start_allowed,
                )?
            } else {
                DescBucketCursorSteps {
                    cursor: empty_desc_bucket_cursor(hash_b),
                    steps: WorkSteps(0),
                }
            };
            (first, second)
        };
        self.state.desc_index.probe_work_steps = WorkSteps(
            self.state
                .desc_index
                .probe_work_steps
                .0
                .saturating_add(first.steps.0.saturating_add(second.steps.0)),
        );
        Ok(DescProbeCursor {
            first: first.cursor,
            use_second,
            second: second.cursor,
            min_end_req: plan.min_end_req,
            max_start_allowed: plan.max_start_allowed,
            dslot: probe.dslot,
            stop_region: probe.owner_region,
        })
    }
}
