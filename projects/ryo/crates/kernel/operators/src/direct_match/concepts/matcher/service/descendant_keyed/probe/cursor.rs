//! O(log B) Euler-tour and span-bounded flat CSR bucket range planning and cursor iteration.

use super::super::super::super::interface::MatcherServicePort;
use super::super::super::super::types::{
    CachedDescNode, DescBucketRef, DescKeyCache, DescKeyIndex, HashedKey, KeyHash, NO_BY_START,
};
use super::super::super::MatcherSessionService;
use super::super::{DescKeyedPlan, DescProbeState};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::cmp::Ordering;
use std::slice;

/// Half-open index cursor `[lo, hi)` over one bucket slice (`preorder`, `by_start`, or `probe_scratch`).
#[derive(Clone, Copy)]
pub(in super::super) struct DescBucketRange {
    /// Inclusive lower bound in the slice.
    pub(super) lo: usize,
    /// Exclusive upper bound in the slice.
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

    /// Return the number of indices covered by this half-open range.
    #[inline]
    pub(super) const fn len(self) -> usize {
        self.hi.saturating_sub(self.lo)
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

/// Static ZST scan-direction adapter preserving exact grammar preorder forward or reverse (`CollectLast`).
pub(in super::super) trait DescBucketOrder {
    /// Return the next slice index to peek inside non-empty `range`.
    fn peek_pos(range: DescBucketRange) -> usize;

    /// Advance `range` by one element in this scan direction.
    fn advance(range: &mut DescBucketRange);

    /// Compare two `cand_idx` ordinals (strictly monotone with grammar-preorder `enter`).
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering;
}

/// Ascending grammar-preorder scan (`Exists`, `First`, `Count`, `MoreThan`).
pub(in super::super) struct ForwardDescScan;

impl DescBucketOrder for ForwardDescScan {
    #[inline]
    fn peek_pos(range: DescBucketRange) -> usize {
        range.lo
    }

    #[inline]
    fn advance(range: &mut DescBucketRange) {
        range.lo = range.lo.saturating_add(1);
    }

    #[inline]
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering {
        lhs.0.cmp(&rhs.0)
    }
}

/// Descending grammar-preorder scan (`CollectLast`).
pub(in super::super) struct ReverseDescScan;

impl DescBucketOrder for ReverseDescScan {
    #[inline]
    fn peek_pos(range: DescBucketRange) -> usize {
        range.hi - 1
    }

    #[inline]
    fn advance(range: &mut DescBucketRange) {
        range.hi = range.hi.saturating_sub(1);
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

/// Borrow the secondary `by_start` slice of `bucket` (empty when `preorder` is already monotonic).
#[inline]
fn bucket_by_start_slice<'a, Node>(
    idx_slot: &'a DescKeyIndex<Node>,
    bucket: &'a DescBucketRef,
) -> Result<&'a [Count], WalkError> {
    match *bucket {
        DescBucketRef::One(_) => Ok(&[]),
        DescBucketRef::Span { by_start_off, .. } if by_start_off == NO_BY_START => Ok(&[]),
        DescBucketRef::Span {
            len, by_start_off, ..
        } => {
            let lo = usize::try_from(by_start_off)
                .ok()
                .ok_or(WalkError::Library)?;
            let count = usize::try_from(len).ok().ok_or(WalkError::Library)?;
            let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
            idx_slot
                .bucket_by_start
                .get(lo..hi)
                .ok_or(WalkError::Library)
        }
    }
}

/// Binary-search `preorder` slice for strict descendants with `enter in [owner_enter + 1, owner_exit)`.
fn euler_range_in_preorder<Node>(
    idxs: &[Count],
    cands: &[CachedDescNode<Node>],
    owner_enter: u32,
    owner_exit: u32,
) -> Result<DescBucketRange, WalkError> {
    let min_enter = owner_enter.checked_add(1).ok_or(WalkError::Library)?;
    if min_enter >= owner_exit || idxs.is_empty() {
        return Ok(DescBucketRange { lo: 0, hi: 0 });
    }
    let mut err_seen = Flag::Lowered;
    let lo = idxs.partition_point(|cand_idx| {
        if let Some(cand) = cands.get(cand_idx.0) {
            cand.enter < min_enter
        } else {
            err_seen = Flag::Raised;
            false
        }
    });
    if err_seen == Flag::Raised {
        return Err(WalkError::Library);
    }
    let tail = idxs.get(lo..).ok_or(WalkError::Library)?;
    let hi = lo
        + tail.partition_point(|cand_idx| {
            if let Some(cand) = cands.get(cand_idx.0) {
                cand.enter < owner_exit
            } else {
                err_seen = Flag::Raised;
                false
            }
        });
    if err_seen == Flag::Raised {
        return Err(WalkError::Library);
    }
    Ok(DescBucketRange { lo, hi })
}

/// Binary-search a start-monotonic candidate index slice `idxs[range]` for `[min_start, max_start]`.
fn span_range_in_monotonic<Node>(
    idxs: &[Count],
    range: DescBucketRange,
    cands: &[CachedDescNode<Node>],
    min_start: u32,
    max_start: u32,
) -> Result<DescBucketRange, WalkError> {
    if range.is_empty() == Flag::Raised || (min_start == 0 && max_start == u32::MAX) {
        return Ok(range);
    }
    let sub = idxs.get(range.lo..range.hi).ok_or(WalkError::Library)?;
    let mut err_seen = Flag::Lowered;
    let rel_lo = if min_start > 0 {
        sub.partition_point(|cand_idx| {
            if let Some(cand) = cands.get(cand_idx.0) {
                cand.start < min_start
            } else {
                err_seen = Flag::Raised;
                false
            }
        })
    } else {
        0
    };
    if err_seen == Flag::Raised {
        return Err(WalkError::Library);
    }
    let lo = range.lo + rel_lo;
    let hi = if max_start < u32::MAX {
        let tail = idxs.get(lo..range.hi).ok_or(WalkError::Library)?;
        lo + tail.partition_point(|cand_idx| {
            if let Some(cand) = cands.get(cand_idx.0) {
                cand.start <= max_start
            } else {
                err_seen = Flag::Raised;
                false
            }
        })
    } else {
        range.hi
    };
    if err_seen == Flag::Raised {
        return Err(WalkError::Library);
    }
    Ok(DescBucketRange { lo, hi })
}

/// Classification of one bucket's Euler-tour and span-range windows for a probe query.
#[derive(Clone, Copy)]
struct BucketProbePlan {
    /// Range in `preorder` covering `[owner_enter + 1, owner_exit)` (and span bounds if monotonic).
    preorder_range: DescBucketRange,
    /// Non-empty range in `by_start` when the bucket is non-monotonic AND span bounds are active.
    by_start_range: DescBucketRange,
    /// Raised when `by_start` is present and span bounds are active.
    use_by_start: Flag,
}

/// Compute the O(log B) Euler-tour (and optional span-bounded) ranges for one `(hash_val, region)` bucket.
fn plan_one_bucket<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    probe: DescProbeState,
    hash_val: KeyHash,
    min_start: u32,
    max_start: u32,
) -> Result<BucketProbePlan, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get(probe.dslot)
        .ok_or(WalkError::Library)?;
    let Some(bucket) = idx_slot.buckets.get(&(hash_val, probe.owner_region)) else {
        return Ok(BucketProbePlan {
            preorder_range: DescBucketRange { lo: 0, hi: 0 },
            by_start_range: DescBucketRange { lo: 0, hi: 0 },
            use_by_start: Flag::Lowered,
        });
    };
    let cands = idx_slot.cands.as_slice();
    let preorder = bucket_preorder_slice(idx_slot, bucket)?;
    let euler_range =
        euler_range_in_preorder(preorder, cands, probe.owner_enter, probe.owner_exit)?;
    if euler_range.is_empty() == Flag::Raised {
        return Ok(BucketProbePlan {
            preorder_range: DescBucketRange { lo: 0, hi: 0 },
            by_start_range: DescBucketRange { lo: 0, hi: 0 },
            use_by_start: Flag::Lowered,
        });
    }
    let has_span_bounds = min_start > 0 || max_start < u32::MAX;
    let by_start = bucket_by_start_slice(idx_slot, bucket)?;
    if by_start.is_empty() {
        let narrowed = if has_span_bounds {
            span_range_in_monotonic(preorder, euler_range, cands, min_start, max_start)?
        } else {
            euler_range
        };
        return Ok(BucketProbePlan {
            preorder_range: narrowed,
            by_start_range: DescBucketRange { lo: 0, hi: 0 },
            use_by_start: Flag::Lowered,
        });
    }
    if !has_span_bounds {
        return Ok(BucketProbePlan {
            preorder_range: euler_range,
            by_start_range: DescBucketRange { lo: 0, hi: 0 },
            use_by_start: Flag::Lowered,
        });
    }
    let full_span = DescBucketRange {
        lo: 0,
        hi: by_start.len(),
    };
    let by_start_range = span_range_in_monotonic(by_start, full_span, cands, min_start, max_start)?;
    if by_start_range.is_empty() == Flag::Raised {
        return Ok(BucketProbePlan {
            preorder_range: DescBucketRange { lo: 0, hi: 0 },
            by_start_range: DescBucketRange { lo: 0, hi: 0 },
            use_by_start: Flag::Lowered,
        });
    }
    Ok(BucketProbePlan {
        preorder_range: euler_range,
        by_start_range,
        use_by_start: Flag::Raised,
    })
}

/// Peek the next candidate index from `preorder` of `(hash_val, region)` at `range`.
#[inline]
fn peek_desc_bucket<O, Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    hash_val: KeyHash,
    region: u32,
    range: DescBucketRange,
) -> Result<PeekDescIdx, WalkError>
where
    O: DescBucketOrder,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if range.is_empty() == Flag::Raised {
        return Ok(PeekDescIdx::None);
    }
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get(dslot)
        .ok_or(WalkError::Library)?;
    let bucket = idx_slot
        .buckets
        .get(&(hash_val, region))
        .ok_or(WalkError::Library)?;
    let idx = bucket_preorder_slice(idx_slot, bucket)?
        .get(O::peek_pos(range))
        .copied()
        .ok_or(WalkError::Library)?;
    Ok(PeekDescIdx::Some(idx))
}

/// Active candidate iteration source: zero-alloc direct merge over 1-2 `preorder` slices,
/// or a bounded re-entrant slice in `DescKeyCache::probe_scratch` for non-monotonic span pruning.
pub(super) enum DescProbeCursor {
    /// Zero-allocation exact grammar-preorder merge over 1 or 2 `preorder` bucket slices.
    Direct {
        /// Primary bucket hash key.
        hash_a: KeyHash,
        /// Remaining half-open slice in bucket A's `preorder`.
        range_a: DescBucketRange,
        /// Raised when a distinct secondary bucket (inferred float) is also merged.
        use_second: Flag,
        /// Secondary bucket hash key.
        hash_b: KeyHash,
        /// Remaining half-open slice in bucket B's `preorder`.
        range_b: DescBucketRange,
    },
    /// Bounded re-entrant slice inside `DescKeyCache::probe_scratch` (truncated on exit).
    Scratch {
        /// Saved `probe_scratch.len()` watermark to restore on exit.
        base: usize,
        /// Active remaining half-open cursor `[lo, hi)` within `probe_scratch`.
        range: DescBucketRange,
    },
}

impl DescProbeCursor {
    /// Return `Flag::Raised` when no indices remain in this cursor.
    #[inline]
    pub(super) const fn is_empty(&self) -> Flag {
        match *self {
            Self::Direct {
                range_a, range_b, ..
            } => {
                if range_a.lo >= range_a.hi && range_b.lo >= range_b.hi {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            Self::Scratch { range, .. } => range.is_empty(),
        }
    }

    /// Pop the next deduplicated candidate index in exact grammar preorder (forward or reverse).
    pub(super) fn pop_next<O, Owner, T>(
        &mut self,
        session_svc: &MatcherSessionService<'_, Owner, T>,
        dslot: usize,
        region: u32,
    ) -> Result<PeekDescIdx, WalkError>
    where
        O: DescBucketOrder,
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        match self {
            Self::Scratch { range, .. } => {
                if range.is_empty() == Flag::Raised {
                    return Ok(PeekDescIdx::None);
                }
                let pos = O::peek_pos(*range);
                let idx = session_svc
                    .state
                    .desc_index
                    .probe_scratch
                    .get(pos)
                    .copied()
                    .ok_or(WalkError::Library)?;
                O::advance(range);
                Ok(PeekDescIdx::Some(idx))
            }
            Self::Direct {
                hash_a,
                range_a,
                use_second,
                hash_b,
                range_b,
            } => {
                let next_a =
                    peek_desc_bucket::<O, _, _>(session_svc, dslot, *hash_a, region, *range_a)?;
                let next_b = if *use_second == Flag::Raised {
                    peek_desc_bucket::<O, _, _>(session_svc, dslot, *hash_b, region, *range_b)?
                } else {
                    PeekDescIdx::None
                };
                match (next_a, next_b) {
                    (PeekDescIdx::None, PeekDescIdx::None) => Ok(PeekDescIdx::None),
                    (PeekDescIdx::Some(idx_a), PeekDescIdx::None) => {
                        O::advance(range_a);
                        Ok(PeekDescIdx::Some(idx_a))
                    }
                    (PeekDescIdx::None, PeekDescIdx::Some(idx_b)) => {
                        O::advance(range_b);
                        Ok(PeekDescIdx::Some(idx_b))
                    }
                    (PeekDescIdx::Some(idx_a), PeekDescIdx::Some(idx_b)) => {
                        match O::cmp_priority(idx_a, idx_b) {
                            Ordering::Less => {
                                O::advance(range_a);
                                Ok(PeekDescIdx::Some(idx_a))
                            }
                            Ordering::Greater => {
                                O::advance(range_b);
                                Ok(PeekDescIdx::Some(idx_b))
                            }
                            Ordering::Equal => {
                                O::advance(range_a);
                                O::advance(range_b);
                                Ok(PeekDescIdx::Some(idx_a))
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Borrowed scratch-slice collector operating on `DescKeyCache::probe_scratch`.
struct DescScratchCollector<'a, Node> {
    /// Target descendant key cache whose `probe_scratch` buffer receives bucket candidates.
    cache: &'a mut DescKeyCache<Node>,
}

impl<Node> DescScratchCollector<'_, Node> {
    /// Append matching candidates from `bucket` (preferring `by_start` when smaller) into `probe_scratch`.
    fn collect_bucket_into_scratch(
        &mut self,
        hash_val: KeyHash,
        bplan: BucketProbePlan,
        probe: DescProbeState,
        min_end_req: u32,
        max_start_allowed: u32,
    ) -> Result<(), WalkError> {
        if bplan.preorder_range.is_empty() == Flag::Raised {
            return Ok(());
        }
        let idx_slot = self
            .cache
            .slots
            .get(probe.dslot)
            .ok_or(WalkError::Library)?;
        let bucket = idx_slot
            .buckets
            .get(&(hash_val, probe.owner_region))
            .ok_or(WalkError::Library)?;
        let cands = idx_slot.cands.as_slice();
        let min_enter = probe.owner_enter.checked_add(1).ok_or(WalkError::Library)?;
        if bplan.use_by_start == Flag::Raised
            && bplan.by_start_range.len() <= bplan.preorder_range.len()
        {
            let slice = bucket_by_start_slice(idx_slot, bucket)?
                .get(bplan.by_start_range.lo..bplan.by_start_range.hi)
                .ok_or(WalkError::Library)?;
            for &cand_idx in slice {
                let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
                if cand.enter >= min_enter && cand.enter < probe.owner_exit {
                    self.cache.probe_scratch.push(cand_idx);
                }
            }
        } else {
            let slice = bucket_preorder_slice(idx_slot, bucket)?
                .get(bplan.preorder_range.lo..bplan.preorder_range.hi)
                .ok_or(WalkError::Library)?;
            for &cand_idx in slice {
                let cand = cands.get(cand_idx.0).ok_or(WalkError::Library)?;
                if cand.start >= min_end_req && cand.start <= max_start_allowed {
                    self.cache.probe_scratch.push(cand_idx);
                }
            }
        }
        Ok(())
    }

    /// Restore grammar preorder on `probe_scratch[base..]` by sorting on ascending candidate ordinal.
    fn sort_scratch_preorder(&mut self, base: usize) {
        if let Some(tail) = self.cache.probe_scratch.get_mut(base..)
            && tail.len() > 1
        {
            tail.sort_unstable_by_key(|cand_idx| cand_idx.0);
        }
    }

    /// Deduplicate an already-sorted `probe_scratch[base..]` slice in place.
    fn dedup_sorted_scratch(&mut self, base: usize) {
        if let Some(tail) = self.cache.probe_scratch.get_mut(base..)
            && tail.len() > 1
        {
            let mut write = 1_usize;
            for read in 1..tail.len() {
                if tail.get(read) != tail.get(write - 1) {
                    if let Some(&val) = tail.get(read)
                        && let Some(dst) = tail.get_mut(write)
                    {
                        *dst = val;
                    }
                    write += 1;
                }
            }
            self.cache.truncate_probe_scratch(base + write);
        }
    }
}

/// Borrowed execution stage for `descendant_keyed/probe/cursor.rs`.
pub(super) struct DescCursorStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T> DescCursorStage<'_, MatcherSessionService<'_, Owner, T>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Build the O(log B) Euler-tour + span-bounded `DescProbeCursor` for `probe` and `plan`.
    pub(super) fn init_desc_cursor(
        &mut self,
        probe: DescProbeState,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<DescProbeCursor, WalkError> {
        let (hash_a, use_second, hash_b) = match probe.wanted_hash {
            HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
            HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
        };
        let plan_a = plan_one_bucket(
            self.svc,
            probe,
            hash_a,
            plan.min_end_req,
            plan.max_start_allowed,
        )?;
        let plan_b = if use_second == Flag::Raised {
            plan_one_bucket(
                self.svc,
                probe,
                hash_b,
                plan.min_end_req,
                plan.max_start_allowed,
            )?
        } else {
            BucketProbePlan {
                preorder_range: DescBucketRange { lo: 0, hi: 0 },
                by_start_range: DescBucketRange { lo: 0, hi: 0 },
                use_by_start: Flag::Lowered,
            }
        };
        let prefer_scratch = (plan_a.use_by_start == Flag::Raised
            && plan_a.by_start_range.len() <= plan_a.preorder_range.len())
            || (plan_b.use_by_start == Flag::Raised
                && plan_b.by_start_range.len() <= plan_b.preorder_range.len());
        if !prefer_scratch {
            return Ok(DescProbeCursor::Direct {
                hash_a,
                range_a: plan_a.preorder_range,
                use_second,
                hash_b,
                range_b: plan_b.preorder_range,
            });
        }
        let base = self.svc.state.desc_index.probe_scratch.len();
        let collect_res = (|| -> Result<(), WalkError> {
            let mut collector = DescScratchCollector {
                cache: &mut self.svc.state.desc_index,
            };
            collector.collect_bucket_into_scratch(
                hash_a,
                plan_a,
                probe,
                plan.min_end_req,
                plan.max_start_allowed,
            )?;
            if use_second == Flag::Raised {
                collector.collect_bucket_into_scratch(
                    hash_b,
                    plan_b,
                    probe,
                    plan.min_end_req,
                    plan.max_start_allowed,
                )?;
            }
            Ok(())
        })();
        if let Err(err) = collect_res {
            self.svc.state.desc_index.truncate_probe_scratch(base);
            return Err(err);
        }
        if plan.order_sensitive == Flag::Raised || use_second == Flag::Raised {
            let mut collector = DescScratchCollector {
                cache: &mut self.svc.state.desc_index,
            };
            collector.sort_scratch_preorder(base);
            if use_second == Flag::Raised {
                collector.dedup_sorted_scratch(base);
            }
        }
        let end = self.svc.state.desc_index.probe_scratch.len();
        Ok(DescProbeCursor::Scratch {
            base,
            range: DescBucketRange { lo: base, hi: end },
        })
    }

    /// Release any `probe_scratch` slice borrowed by `cursor`.
    #[inline]
    pub(super) fn release_cursor_scratch(&mut self, cursor: &DescProbeCursor) {
        if let DescProbeCursor::Scratch { base, .. } = *cursor {
            self.svc.state.desc_index.truncate_probe_scratch(base);
        }
    }
}
