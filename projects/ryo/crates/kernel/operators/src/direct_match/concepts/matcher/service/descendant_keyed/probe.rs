//! Lazy zero-copy hash-bucket probing and ancestor restoration for `descendant_keyed.rs`.

use super::super::super::constants::UNRESOLVED_FI;
use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    ActiveKeyFilter, AncDelta, AxisSession, AxisStep, CachedDescNode, Cand, HashedKey, KeyHash,
    MatchFlow, MatchKeyProbe, NO_ANC_PARENT, SiblingBucket, VmRun,
};
use super::super::{MatcherSessionService, cache, keyed_extract, session};
use super::{DescKeyedPlan, DescProbeState};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, DescAncDepth};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::cmp::Ordering;
use std::slice;

/// Half-open index cursor `[lo, hi)` over a single sorted `SiblingBucket`.
#[derive(Clone, Copy)]
struct DescBucketRange {
    /// Inclusive lower bound in the bucket slice.
    lo: usize,
    /// Exclusive upper bound in the bucket slice.
    hi: usize,
}

impl DescBucketRange {
    /// Return `Flag::Raised` when no indices remain in this bucket range.
    #[inline]
    const fn is_empty(self) -> Flag {
        if self.lo >= self.hi {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Next candidate index peeked from a descendant bucket cursor.
#[derive(Clone, Copy)]
enum PeekDescIdx {
    /// Bucket range is exhausted.
    None,
    /// Next candidate index in `DescKeyIndex::cands`.
    Some(Count),
}

/// Static ZST scan-direction adapter eliminating runtime reverse branches during bucket merging.
trait DescBucketOrder {
    /// Return the next slice index to peek inside non-empty `range`.
    fn peek_pos(range: DescBucketRange) -> usize;

    /// Advance `range` by one element in this scan direction.
    fn advance(range: &mut DescBucketRange);

    /// Compare two `(span.start, cand_idx)` keys in priority order for this scan direction.
    fn cmp_priority(lhs: (u32, Count), rhs: (u32, Count)) -> Ordering;
}

/// Ascending `(span.start, cand_idx)` scan over sorted bucket indices.
struct ForwardDescScan;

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
    fn cmp_priority(lhs: (u32, Count), rhs: (u32, Count)) -> Ordering {
        (lhs.0, lhs.1.0).cmp(&(rhs.0, rhs.1.0))
    }
}

/// Descending `(span.start, cand_idx)` scan over sorted bucket indices (`CollectLast`).
struct ReverseDescScan;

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
    fn cmp_priority(lhs: (u32, Count), rhs: (u32, Count)) -> Ordering {
        (rhs.0, rhs.1.0).cmp(&(lhs.0, lhs.1.0))
    }
}

/// Borrow the sorted ascending candidate-index slice stored in `bucket`.
#[inline]
fn bucket_slice(bucket: &SiblingBucket) -> &[Count] {
    match bucket {
        SiblingBucket::One(single) => slice::from_ref(single),
        SiblingBucket::Many(list) => list.as_slice(),
    }
}

/// Compute the O(log B) span-bounded `[lo, hi)` range of a descendant hash bucket in `dslot`.
#[inline]
fn desc_bucket_range<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    hash_val: KeyHash,
    min_start_req: u32,
    max_start_allowed: u32,
) -> DescBucketRange
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Some(idx_slot) = session_svc.state.desc_index.slots.get(dslot) else {
        return DescBucketRange { lo: 0, hi: 0 };
    };
    let Some(bucket) = idx_slot.buckets.get(&hash_val) else {
        return DescBucketRange { lo: 0, hi: 0 };
    };
    let idxs = bucket_slice(bucket);
    if min_start_req == 0 && max_start_allowed == u32::MAX {
        return DescBucketRange {
            lo: 0,
            hi: idxs.len(),
        };
    }
    let cands = idx_slot.cands.as_slice();
    let lo = if min_start_req > 0 {
        idxs.partition_point(|cand_idx| {
            cands
                .get(cand_idx.0)
                .is_some_and(|cand| cand.facts.span.start.0 < min_start_req)
        })
    } else {
        0
    };
    let hi = if max_start_allowed < u32::MAX {
        match idxs.get(lo..) {
            Some(tail) => {
                lo + tail.partition_point(|cand_idx| {
                    cands
                        .get(cand_idx.0)
                        .is_some_and(|cand| cand.facts.span.start.0 <= max_start_allowed)
                })
            }
            None => lo,
        }
    } else {
        idxs.len()
    };
    DescBucketRange { lo, hi }
}

/// Peek the next candidate index from `desc_index.slots[dslot].buckets[hash_val]` at `range`.
#[inline]
fn peek_desc_bucket<O, Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    hash_val: KeyHash,
    range: DescBucketRange,
) -> PeekDescIdx
where
    O: DescBucketOrder,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if range.is_empty() == Flag::Raised {
        return PeekDescIdx::None;
    }
    let Some(bucket) = session_svc
        .state
        .desc_index
        .slots
        .get(dslot)
        .and_then(|idx_slot| idx_slot.buckets.get(&hash_val))
    else {
        return PeekDescIdx::None;
    };
    match bucket_slice(bucket).get(O::peek_pos(range)).copied() {
        Some(idx) => PeekDescIdx::Some(idx),
        None => PeekDescIdx::None,
    }
}

/// Zero-allocation sorted merge cursor over 1 or 2 `DescKeyIndex` hash buckets.
struct DescBucketCursor {
    /// Primary bucket hash key.
    hash_a: KeyHash,
    /// Remaining half-open slice in bucket A.
    range_a: DescBucketRange,
    /// Raised when a distinct secondary bucket (inferred float) is also merged.
    use_second: Flag,
    /// Secondary bucket hash key (used only when `use_second == Flag::Raised`).
    hash_b: KeyHash,
    /// Remaining half-open slice in bucket B.
    range_b: DescBucketRange,
}

impl DescBucketCursor {
    /// Return `Flag::Raised` when no indices remain in either bucket range.
    #[inline]
    const fn is_empty(&self) -> Flag {
        if self.range_a.lo >= self.range_a.hi && self.range_b.lo >= self.range_b.hi {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pop the next deduplicated candidate index from the 1- or 2-bucket merge cursor in O(1).
    fn pop_next<O, Owner, T>(
        &mut self,
        session_svc: &MatcherSessionService<'_, Owner, T>,
        dslot: usize,
    ) -> PeekDescIdx
    where
        O: DescBucketOrder,
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        let next_a = peek_desc_bucket::<O, _, _>(session_svc, dslot, self.hash_a, self.range_a);
        let next_b = if self.use_second == Flag::Raised {
            peek_desc_bucket::<O, _, _>(session_svc, dslot, self.hash_b, self.range_b)
        } else {
            PeekDescIdx::None
        };
        match (next_a, next_b) {
            (PeekDescIdx::None, PeekDescIdx::None) => PeekDescIdx::None,
            (PeekDescIdx::Some(idx_a), PeekDescIdx::None) => {
                O::advance(&mut self.range_a);
                PeekDescIdx::Some(idx_a)
            }
            (PeekDescIdx::None, PeekDescIdx::Some(idx_b)) => {
                O::advance(&mut self.range_b);
                PeekDescIdx::Some(idx_b)
            }
            (PeekDescIdx::Some(idx_a), PeekDescIdx::Some(idx_b)) => {
                let cands = session_svc
                    .state
                    .desc_index
                    .slots
                    .get(dslot)
                    .map_or(&[][..], |slot| slot.cands.as_slice());
                let start_a = cands
                    .get(idx_a.0)
                    .map_or(u32::MAX, |cand| cand.facts.span.start.0);
                let start_b = cands
                    .get(idx_b.0)
                    .map_or(u32::MAX, |cand| cand.facts.span.start.0);
                match O::cmp_priority((start_a, idx_a), (start_b, idx_b)) {
                    Ordering::Less => {
                        O::advance(&mut self.range_a);
                        PeekDescIdx::Some(idx_a)
                    }
                    Ordering::Greater => {
                        O::advance(&mut self.range_b);
                        PeekDescIdx::Some(idx_b)
                    }
                    Ordering::Equal => {
                        O::advance(&mut self.range_a);
                        O::advance(&mut self.range_b);
                        PeekDescIdx::Some(idx_a)
                    }
                }
            }
        }
    }
}

/// Reconstruct up to `anc_depth` parent-linked relative ancestor frames of `cand_node`
/// into `run.step.extra_ancestors` (O(1) when bounded by query depth, zero walk when `None`).
fn push_cand_ancestors<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    cur_dslot: usize,
    cand_node: CachedDescNode<T::Node>,
    anc_depth: DescAncDepth,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let remaining_limit = match anc_depth {
        DescAncDepth::None => return Ok(()),
        DescAncDepth::Bounded(limit) => usize::from(limit),
        DescAncDepth::Full => usize::MAX,
    };
    if cand_node.anc_head == NO_ANC_PARENT || remaining_limit == 0 {
        return Ok(());
    }
    let start_len = run.step.extra_ancestors.len();
    let mut head = cand_node.anc_head;
    let mut pushed_count = 0_usize;
    while head != NO_ANC_PARENT && pushed_count < remaining_limit {
        let Ok(idx) = usize::try_from(head) else {
            return Err(WalkError::Library);
        };
        let entry = session_svc
            .state
            .desc_index
            .slots
            .get(cur_dslot)
            .and_then(|slot| slot.anc_pool.get(idx))
            .copied()
            .ok_or(WalkError::Library)?;
        run.step.extra_ancestors.push(entry.frame);
        session_svc.state.desc_index.anc_walk_steps = session_svc
            .state
            .desc_index
            .anc_walk_steps
            .saturating_add(1);
        pushed_count += 1;
        head = entry.parent;
    }
    if let Some(pushed) = run.step.extra_ancestors.get_mut(start_len..) {
        pushed.reverse();
    }
    Ok(())
}

/// Apply precomputed O(1) relative `AncCountQuery` counts for `cand_idx` onto `anc_query_counts`.
fn apply_cand_anc_counts<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    cur_dslot: usize,
    cand_idx: Count,
    query_len: usize,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if query_len == 0 {
        return Ok(());
    }
    let lo = cand_idx
        .0
        .checked_mul(query_len)
        .ok_or(WalkError::Library)?;
    let hi = lo.checked_add(query_len).ok_or(WalkError::Library)?;
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get(cur_dslot)
        .ok_or(WalkError::Library)?;
    let delta = idx_slot
        .cand_anc_counts
        .get(lo..hi)
        .ok_or(WalkError::Library)?;
    cache::anc_counts_add_delta(&mut session_svc.state.anc_query_counts, delta)
}

/// Build the O(log B) span-bounded `DescBucketCursor` for `probe` and `plan`.
fn init_desc_cursor<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    probe: DescProbeState,
    plan: &DescKeyedPlan<T::Node>,
) -> DescBucketCursor
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let (hash_a, use_second, hash_b) = match probe.wanted_hash {
        HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
        HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
    };
    let range_a = desc_bucket_range(
        session_svc,
        probe.dslot,
        hash_a,
        plan.min_end_req,
        plan.max_start_allowed,
    );
    let range_b = if use_second == Flag::Raised {
        desc_bucket_range(
            session_svc,
            probe.dslot,
            hash_b,
            plan.min_end_req,
            plan.max_start_allowed,
        )
    } else {
        DescBucketRange { lo: 0, hi: 0 }
    };
    DescBucketCursor {
        hash_a,
        range_a,
        use_second,
        hash_b,
        range_b,
    }
}

/// Lazily iterate matching hash-bucket descendant candidates under static scan order `O`.
fn eval_desc_keyed_lazy_with<O, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    probe: DescProbeState,
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    O: DescBucketOrder,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let mut cursor = init_desc_cursor(session_svc, probe, plan);
    if cursor.is_empty() == Flag::Raised {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    let MatchKeyProbe::Present(wanted) = keyed_extract::eval_key(
        session_svc,
        run.step.source,
        plan.owner_bound,
        plan.property,
    )?
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    session_svc.state.key_stack.push(ActiveKeyFilter {
        depth: session_svc.state.cont_depth,
        sibling: plan.sibling,
        property: plan.property,
        wanted,
    });
    sess.key_pushed = Flag::Raised;
    let saved_extra_len = run.step.extra_ancestors.len();
    if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: Count(saved_extra_len),
        };
    }
    let cur_dslot = probe.dslot;
    let expected_gen = probe.expected_gen;
    let query_len = run.anc_count_queries.len();
    let mut step_res = AxisStep::More;
    while cursor.is_empty() == Flag::Lowered {
        let slot_stale = session_svc
            .state
            .desc_index
            .slots
            .get(cur_dslot)
            .is_none_or(|slot| slot.build_gen != expected_gen);
        if slot_stale {
            return Err(WalkError::Library);
        }
        let PeekDescIdx::Some(cand_idx) = cursor.pop_next::<O, _, _>(session_svc, cur_dslot) else {
            break;
        };
        let Some(cand_node) = session_svc
            .state
            .desc_index
            .slots
            .get(cur_dslot)
            .and_then(|slot| slot.cands.get(cand_idx.0))
            .copied()
        else {
            continue;
        };
        session_svc.state.desc_index.probe_visits =
            session_svc.state.desc_index.probe_visits.saturating_add(1);
        if cand_node.facts.span.start.0 < plan.min_end_req
            || cand_node.facts.span.start.0 > plan.max_start_allowed
        {
            continue;
        }
        if spec.anc == AncScope::Track {
            push_cand_ancestors(session_svc, run, cur_dslot, cand_node, spec.anc_depth)?;
        }
        let cand_counts_pos = cache::anc_counts_save(
            &session_svc.state.anc_query_counts,
            &mut session_svc.state.anc_query_save,
        );
        let apply_res = apply_cand_anc_counts(session_svc, cur_dslot, cand_idx, query_len);
        let cand_res = match apply_res {
            Ok(()) => session::step_cand(
                session_svc,
                run,
                &mut sess,
                Cand::Node {
                    node: cand_node.node,
                    facts: cand_node.facts,
                    fi: UNRESOLVED_FI,
                },
            ),
            Err(err) => Err(err),
        };
        cache::anc_counts_restore(
            &mut session_svc.state.anc_query_counts,
            &mut session_svc.state.anc_query_save,
            cand_counts_pos,
        );
        if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
            run.step.extra_ancestors.truncate(saved_extra_len);
        }
        step_res = cand_res?;
        if step_res != AxisStep::More
            || (plan.reverse_last == Flag::Raised && sess.has_hit() == Flag::Raised)
        {
            break;
        }
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}

/// Dispatch lazy descendant bucket probing in forward or reverse (`CollectLast`) order.
pub(super) fn eval_desc_keyed_lazy<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    probe: DescProbeState,
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
    sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if plan.reverse_last == Flag::Raised {
        eval_desc_keyed_lazy_with::<ReverseDescScan, _, _>(
            session_svc,
            run,
            probe,
            spec,
            plan,
            sess,
        )
    } else {
        eval_desc_keyed_lazy_with::<ForwardDescScan, _, _>(
            session_svc,
            run,
            probe,
            spec,
            plan,
            sess,
        )
    }
}
