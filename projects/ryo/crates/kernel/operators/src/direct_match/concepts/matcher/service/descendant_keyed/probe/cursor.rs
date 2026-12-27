//! O(log B) Euler-tour + O(log^2 B) Merge-Sort Tree output-sensitive cursor over flat CSR buckets.

use super::super::super::super::interface::MatcherServicePort;
use super::super::super::super::types::{
    CachedDescNode, DescBucketRef, DescKeyIndex, HashedKey, KeyHash, NO_MST_OFFSET,
};
use super::super::super::MatcherSessionService;
use super::super::euler::mst_levels;
use super::super::{DescKeyedPlan, DescProbeState};
use crate::direct_match::schema::MatcherObserver;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::cmp::Ordering;
use std::slice;

/// Half-open index cursor `[lo, hi)` over one bucket's grammar-preorder slice.
#[derive(Clone, Copy)]
pub(in super::super) struct DescBucketRange {
    /// Inclusive lower bound in the bucket slice.
    pub(super) lo: usize,
    /// Exclusive upper bound in the bucket slice.
    pub(super) hi: usize,
}

impl DescBucketRange {
    /// Return `Flag::Raised` when no indices remain in this range.
    #[inline]
    pub(super) const fn is_empty(self) -> Flag {
        if self.lo >= self.hi {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Next candidate index peeked from a descendant bucket cursor.
#[derive(Clone, Copy)]
pub(super) enum PeekDescIdx {
    /// Cursor is exhausted.
    None,
    /// Next candidate index in `DescKeyIndex::cands`.
    Some(Count),
}

/// Cached peek slot for one bucket inside `DescProbeCursor`.
#[derive(Clone, Copy)]
enum BucketPeek {
    /// Next qualifying position has not yet been fetched.
    Pending,
    /// Bucket has a ready qualifying candidate at local index `pos`.
    Ready {
        /// Local index inside the bucket's preorder slice.
        pos: usize,
        /// Candidate index inside `DescKeyIndex::cands`.
        cand_idx: Count,
    },
    /// No further qualifying candidates exist in this bucket.
    Exhausted,
}

/// Static ZST scan-direction adapter preserving exact grammar preorder forward or reverse (`CollectLast`).
pub(in super::super) trait DescBucketOrder {
    /// Raised for descending (`CollectLast`) order, lowered for ascending grammar preorder.
    const IS_REVERSE: Flag;

    /// Return the next slice index to peek inside non-empty `range`.
    fn peek_pos(range: DescBucketRange) -> usize;

    /// Advance `range` past matched position `pos` in this scan direction.
    fn advance_past(range: &mut DescBucketRange, pos: usize);

    /// Compare two `cand_idx` ordinals (strictly monotone with grammar-preorder `enter`).
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering;
}

/// Ascending grammar-preorder scan (`Exists`, `First`, `Count`, `MoreThan`).
pub(in super::super) struct ForwardDescScan;

impl DescBucketOrder for ForwardDescScan {
    const IS_REVERSE: Flag = Flag::Lowered;

    #[inline]
    fn peek_pos(range: DescBucketRange) -> usize {
        range.lo
    }

    #[inline]
    fn advance_past(range: &mut DescBucketRange, pos: usize) {
        range.lo = pos.saturating_add(1);
    }

    #[inline]
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering {
        lhs.0.cmp(&rhs.0)
    }
}

/// Descending grammar-preorder scan (`CollectLast`).
pub(in super::super) struct ReverseDescScan;

impl DescBucketOrder for ReverseDescScan {
    const IS_REVERSE: Flag = Flag::Raised;

    #[inline]
    fn peek_pos(range: DescBucketRange) -> usize {
        range.hi - 1
    }

    #[inline]
    fn advance_past(range: &mut DescBucketRange, pos: usize) {
        range.hi = pos;
    }

    #[inline]
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering {
        rhs.0.cmp(&lhs.0)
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
            let lo = usize::try_from(*start).ok().ok_or(WalkError::Library)?;
            let count = usize::try_from(*len).ok().ok_or(WalkError::Library)?;
            let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
            idx_slot
                .bucket_preorder
                .get(lo..hi)
                .ok_or(WalkError::Library)
        }
    }
}

/// Binary-search `preorder` slice for strict descendants with `enter in [owner_enter + 1, owner_exit)`,
/// returning `(range, comparisons)`.
fn euler_range_in_preorder<Node>(
    idxs: &[Count],
    cands: &[CachedDescNode<Node>],
    owner_enter: u32,
    owner_exit: u32,
) -> Result<(DescBucketRange, u64), WalkError> {
    let min_enter = owner_enter.checked_add(1).ok_or(WalkError::Library)?;
    if min_enter >= owner_exit || idxs.is_empty() {
        return Ok((DescBucketRange { lo: 0, hi: 0 }, 0_u64));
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
    Ok((DescBucketRange { lo, hi: hi_l }, steps))
}

/// Binary-search a start-monotonic slice `idxs[range]` for `[min_start, max_start]`, returning `(range, steps)`.
fn span_range_in_monotonic<Node>(
    idxs: &[Count],
    range: DescBucketRange,
    cands: &[CachedDescNode<Node>],
    min_start: u32,
    max_start: u32,
) -> Result<(DescBucketRange, u64), WalkError> {
    if range.is_empty() == Flag::Raised || (min_start == 0 && max_start == u32::MAX) {
        return Ok((range, 0_u64));
    }
    let mut steps = 0_u64;
    let lo = if min_start > 0 {
        let mut bl = range.lo;
        let mut br = range.hi;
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
        range.lo
    };
    let hi = if max_start < u32::MAX {
        let mut bl = lo;
        let mut br = range.hi;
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
        range.hi
    };
    Ok((DescBucketRange { lo, hi }, steps))
}

/// Test whether sorted `slice` contains any value in `[min_start, max_start]`, returning `(Flag, steps)`.
#[inline]
fn sorted_slice_has_in_range(slice: &[u32], min_start: u32, max_start: u32) -> (Flag, u64) {
    let Some(&first) = slice.first() else {
        return (Flag::Lowered, 1_u64);
    };
    let Some(&last) = slice.last() else {
        return (Flag::Lowered, 1_u64);
    };
    if last < min_start || first > max_start {
        return (Flag::Lowered, 1_u64);
    }
    if first >= min_start && last <= max_start {
        return (Flag::Raised, 1_u64);
    }
    let idx = slice.partition_point(|&val| val < min_start);
    let steps = u64::from(slice.len().bit_width()).max(1);
    let found = if slice.get(idx).is_some_and(|&val| val <= max_start) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (found, steps)
}

/// Outcome of querying the Merge-Sort Tree for the next qualifying candidate in `range`.
#[derive(Clone, Copy)]
enum MstNext {
    /// No qualifying candidate remains in `range`.
    None,
    /// Exact first (or last) qualifying candidate at bucket-local index `pos`.
    Found {
        /// Bucket-local index in `preorder`.
        pos: usize,
        /// Candidate index in `DescKeyIndex::cands`.
        cand_idx: Count,
    },
}

/// Output-sensitive O(log^2 B) query finding the exact next qualifying candidate in a non-monotonic bucket.
fn find_next_in_mst<O, Node>(
    idx_slot: &DescKeyIndex<Node>,
    preorder: &[Count],
    mst_off: u32,
    range: DescBucketRange,
    min_start: u32,
    max_start: u32,
) -> Result<(MstNext, u64), WalkError>
where
    O: DescBucketOrder,
{
    let len = preorder.len();
    if range.is_empty() == Flag::Raised || len == 0 {
        return Ok((MstNext::None, 0_u64));
    }
    let levels = mst_levels(len);
    let mst_base = usize::try_from(mst_off).ok().ok_or(WalkError::Library)?;
    let root_lvl = u8::try_from(levels.saturating_sub(1))
        .ok()
        .ok_or(WalkError::Library)?;
    let mut stack = [(0_u8, 0_usize); 64];
    stack[0] = (root_lvl, 0_usize);
    let mut sp = 1_usize;
    let mut steps = 0_u64;
    while sp > 0 {
        sp -= 1;
        let (lvl_u8, left) = *stack.get(sp).ok_or(WalkError::Library)?;
        let lvl = usize::from(lvl_u8);
        let width = 1_usize << lvl;
        let right = left.saturating_add(width).min(len);
        if right <= range.lo || left >= range.hi {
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
                return Ok((
                    MstNext::Found {
                        pos: left,
                        cand_idx,
                    },
                    steps,
                ));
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
        let (has_match, check_steps) =
            sorted_slice_has_in_range(sorted_block, min_start, max_start);
        steps = steps.saturating_add(check_steps);
        if has_match == Flag::Lowered {
            continue;
        }
        let half = 1_usize << (lvl - 1);
        let mid = left.saturating_add(half);
        let has_left = range.lo < mid;
        let has_right = mid < len && mid < range.hi;
        let child_lvl = lvl_u8 - 1;
        if O::IS_REVERSE == Flag::Lowered {
            if has_right {
                let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                *slot = (child_lvl, mid);
                sp += 1;
            }
            if has_left {
                let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                *slot = (child_lvl, left);
                sp += 1;
            }
        } else {
            if has_left {
                let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                *slot = (child_lvl, left);
                sp += 1;
            }
            if has_right {
                let slot = stack.get_mut(sp).ok_or(WalkError::Library)?;
                *slot = (child_lvl, mid);
                sp += 1;
            }
        }
    }
    Ok((MstNext::None, steps))
}

/// State of one bucket stream inside `DescProbeCursor`.
#[derive(Clone, Copy)]
struct BucketCursor {
    /// Bucket key hash.
    hash: KeyHash,
    /// Remaining unconsumed grammar-preorder range inside this bucket.
    range: DescBucketRange,
    /// Merge-Sort Tree offset in `bucket_mst_starts`, or `NO_MST_OFFSET` if monotonic / unbounded.
    mst_off: u32,
    /// Cached next qualifying candidate in this bucket.
    peek: BucketPeek,
}

impl BucketCursor {
    /// Construct an empty exhausted bucket cursor.
    const fn empty(hash: KeyHash) -> Self {
        Self {
            hash,
            range: DescBucketRange { lo: 0, hi: 0 },
            mst_off: NO_MST_OFFSET,
            peek: BucketPeek::Exhausted,
        }
    }

    /// Return `Flag::Raised` if no further candidates can come from this bucket.
    #[inline]
    const fn is_exhausted(&self) -> Flag {
        if matches!(self.peek, BucketPeek::Exhausted)
            || (matches!(self.peek, BucketPeek::Pending) && self.range.lo >= self.range.hi)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Ensure `self.peek` holds the next qualifying candidate (or `Exhausted`), returning work steps.
    fn ensure_peek<O, Node>(
        &mut self,
        idx_slot: &DescKeyIndex<Node>,
        region: u32,
        min_start: u32,
        max_start: u32,
    ) -> Result<u64, WalkError>
    where
        O: DescBucketOrder,
    {
        if !matches!(self.peek, BucketPeek::Pending) {
            return Ok(0_u64);
        }
        if self.range.is_empty() == Flag::Raised {
            self.peek = BucketPeek::Exhausted;
            return Ok(0_u64);
        }
        let bucket = idx_slot
            .buckets
            .get(&(self.hash, region))
            .ok_or(WalkError::Library)?;
        let preorder = bucket_preorder_slice(idx_slot, bucket)?;
        if self.mst_off == NO_MST_OFFSET {
            let pos = O::peek_pos(self.range);
            let cand_idx = *preorder.get(pos).ok_or(WalkError::Library)?;
            self.peek = BucketPeek::Ready { pos, cand_idx };
            return Ok(0_u64);
        }
        let (found, steps) = find_next_in_mst::<O, _>(
            idx_slot,
            preorder,
            self.mst_off,
            self.range,
            min_start,
            max_start,
        )?;
        match found {
            MstNext::Found { pos, cand_idx } => {
                self.peek = BucketPeek::Ready { pos, cand_idx };
            }
            MstNext::None => {
                self.range.lo = self.range.hi;
                self.peek = BucketPeek::Exhausted;
            }
        }
        Ok(steps)
    }

    /// Consume the currently peeked candidate under scan direction `O`.
    #[inline]
    fn consume_with<O>(&mut self)
    where
        O: DescBucketOrder,
    {
        if let BucketPeek::Ready { pos, .. } = self.peek {
            O::advance_past(&mut self.range, pos);
        }
        self.peek = if self.range.is_empty() == Flag::Raised {
            BucketPeek::Exhausted
        } else {
            BucketPeek::Pending
        };
    }
}

/// Zero-allocation exact grammar-preorder cursor merging 1 or 2 CSR buckets with output-sensitive MST selection.
pub(super) struct DescProbeCursor {
    /// Primary bucket cursor.
    bucket_a: BucketCursor,
    /// Raised when a distinct secondary bucket (inferred float) is also merged.
    use_second: Flag,
    /// Secondary bucket cursor.
    bucket_b: BucketCursor,
    /// Minimum allowed `span.start` byte offset for span-bounded probes.
    min_start: u32,
    /// Maximum allowed `span.start` byte offset for span-bounded probes.
    max_start: u32,
}

impl DescProbeCursor {
    /// Return `Flag::Raised` when no candidates remain in either bucket.
    #[inline]
    pub(super) const fn is_empty(&self) -> Flag {
        if matches!(self.bucket_a.is_exhausted(), Flag::Raised)
            && (matches!(self.use_second, Flag::Lowered)
                || matches!(self.bucket_b.is_exhausted(), Flag::Raised))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pop the next deduplicated qualifying candidate index in exact grammar preorder (forward or reverse),
    /// returning `(PeekDescIdx, work_steps)`.
    pub(super) fn pop_next<O, Owner, T, MO>(
        &mut self,
        session_svc: &MatcherSessionService<'_, Owner, T, MO>,
        dslot: usize,
        region: u32,
    ) -> Result<(PeekDescIdx, u64), WalkError>
    where
        O: DescBucketOrder,
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
        MO: MatcherObserver,
    {
        let idx_slot = session_svc
            .state
            .desc_index
            .slots
            .get(dslot)
            .ok_or(WalkError::Library)?;
        let steps_a =
            self.bucket_a
                .ensure_peek::<O, _>(idx_slot, region, self.min_start, self.max_start)?;
        let steps_b = if self.use_second == Flag::Raised {
            self.bucket_b
                .ensure_peek::<O, _>(idx_slot, region, self.min_start, self.max_start)?
        } else {
            0_u64
        };
        let steps = steps_a.saturating_add(steps_b);
        let peek_a = match self.bucket_a.peek {
            BucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
            BucketPeek::Pending | BucketPeek::Exhausted => PeekDescIdx::None,
        };
        let peek_b = if self.use_second == Flag::Raised {
            match self.bucket_b.peek {
                BucketPeek::Ready { cand_idx, .. } => PeekDescIdx::Some(cand_idx),
                BucketPeek::Pending | BucketPeek::Exhausted => PeekDescIdx::None,
            }
        } else {
            PeekDescIdx::None
        };
        match (peek_a, peek_b) {
            (PeekDescIdx::None, PeekDescIdx::None) => Ok((PeekDescIdx::None, steps)),
            (PeekDescIdx::Some(idx_a), PeekDescIdx::None) => {
                self.bucket_a.consume_with::<O>();
                Ok((PeekDescIdx::Some(idx_a), steps))
            }
            (PeekDescIdx::None, PeekDescIdx::Some(idx_b)) => {
                self.bucket_b.consume_with::<O>();
                Ok((PeekDescIdx::Some(idx_b), steps))
            }
            (PeekDescIdx::Some(idx_a), PeekDescIdx::Some(idx_b)) => {
                match O::cmp_priority(idx_a, idx_b) {
                    Ordering::Less => {
                        self.bucket_a.consume_with::<O>();
                        Ok((PeekDescIdx::Some(idx_a), steps))
                    }
                    Ordering::Greater => {
                        self.bucket_b.consume_with::<O>();
                        Ok((PeekDescIdx::Some(idx_b), steps))
                    }
                    Ordering::Equal => {
                        self.bucket_a.consume_with::<O>();
                        self.bucket_b.consume_with::<O>();
                        Ok((PeekDescIdx::Some(idx_a), steps))
                    }
                }
            }
        }
    }
}

/// Plan one bucket's Euler-tour range and optional monotonic span range, returning `(BucketCursor, steps)`.
fn plan_bucket_cursor<Node>(
    idx_slot: &DescKeyIndex<Node>,
    probe: DescProbeState,
    hash: KeyHash,
    min_start: u32,
    max_start: u32,
) -> Result<(BucketCursor, u64), WalkError> {
    let Some(bucket) = idx_slot.buckets.get(&(hash, probe.owner_region)) else {
        return Ok((BucketCursor::empty(hash), 1_u64));
    };
    let cands = idx_slot.cands.as_slice();
    let preorder = bucket_preorder_slice(idx_slot, bucket)?;
    let (euler_range, euler_steps) =
        euler_range_in_preorder(preorder, cands, probe.owner_enter, probe.owner_exit)?;
    if euler_range.is_empty() == Flag::Raised {
        return Ok((BucketCursor::empty(hash), euler_steps));
    }
    let has_span_bounds = min_start > 0 || max_start < u32::MAX;
    let bucket_mst_off = match *bucket {
        DescBucketRef::One(_) => NO_MST_OFFSET,
        DescBucketRef::Span { mst_off, .. } => mst_off,
    };
    if bucket_mst_off == NO_MST_OFFSET {
        let (narrowed, span_steps) = if has_span_bounds {
            span_range_in_monotonic(preorder, euler_range, cands, min_start, max_start)?
        } else {
            (euler_range, 0_u64)
        };
        let peek = if narrowed.is_empty() == Flag::Raised {
            BucketPeek::Exhausted
        } else {
            BucketPeek::Pending
        };
        return Ok((
            BucketCursor {
                hash,
                range: narrowed,
                mst_off: NO_MST_OFFSET,
                peek,
            },
            euler_steps.saturating_add(span_steps),
        ));
    }
    let effective_mst = if has_span_bounds {
        bucket_mst_off
    } else {
        NO_MST_OFFSET
    };
    Ok((
        BucketCursor {
            hash,
            range: euler_range,
            mst_off: effective_mst,
            peek: BucketPeek::Pending,
        },
        euler_steps,
    ))
}

/// Borrowed execution stage for `descendant_keyed/probe/cursor.rs`.
pub(super) struct DescCursorStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, MO> DescCursorStage<'_, MatcherSessionService<'_, Owner, T, MO>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    MO: MatcherObserver,
{
    /// Build the zero-alloc output-sensitive `DescProbeCursor` for `probe` and `plan`, accounting all work in `probe_visits`.
    pub(super) fn init_desc_cursor(
        &mut self,
        probe: DescProbeState,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<DescProbeCursor, WalkError> {
        let (hash_a, use_second, hash_b) = match probe.wanted_hash {
            HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
            HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
        };
        let (bucket_a, steps_a, bucket_b, steps_b) = {
            let idx_slot = self
                .svc
                .state
                .desc_index
                .slots
                .get(probe.dslot)
                .ok_or(WalkError::Library)?;
            let (ba, sa) = plan_bucket_cursor(
                idx_slot,
                probe,
                hash_a,
                plan.min_end_req,
                plan.max_start_allowed,
            )?;
            let (bb, sb) = if use_second == Flag::Raised {
                plan_bucket_cursor(
                    idx_slot,
                    probe,
                    hash_b,
                    plan.min_end_req,
                    plan.max_start_allowed,
                )?
            } else {
                (BucketCursor::empty(hash_b), 0_u64)
            };
            (ba, sa, bb, sb)
        };
        self.svc.state.desc_index.probe_work_steps = self
            .svc
            .state
            .desc_index
            .probe_work_steps
            .saturating_add(steps_a.saturating_add(steps_b));
        Ok(DescProbeCursor {
            bucket_a,
            use_second,
            bucket_b,
            min_start: plan.min_end_req,
            max_start: plan.max_start_allowed,
        })
    }
}
