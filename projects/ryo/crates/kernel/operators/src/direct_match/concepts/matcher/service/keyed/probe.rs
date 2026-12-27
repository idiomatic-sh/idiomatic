//! Lazy zero-copy hash-bucket probing and O(log N) directional short-circuiting for `keyed.rs`.

use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    ActiveKeyFilter, AxisSession, AxisStep, CachedDirectItem, CandFound, HashedKey, KeyHash,
    MatchFlow, MatchKeyProbe, SiblingBucket, SiblingIndexTag, VmRun,
};
use super::super::{MatcherSessionService, keyed_extract, local, session, sibling};
use super::{KeyedPlan, KeyedProbeState};
use crate::direct_match::concepts::vm_ir::ops::SibAxisData;
use crate::direct_match::concepts::vm_ir::schema::KeyOrderGuard;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Navigation;
use std::cmp::Ordering;
use std::slice;

/// Half-open cursor `[lo, hi)` over a single sorted `SiblingBucket`.
#[derive(Clone, Copy)]
struct BucketRange {
    /// Inclusive lower bound inside the bucket slice.
    lo: usize,
    /// Exclusive upper bound inside the bucket slice.
    hi: usize,
}

impl BucketRange {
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

/// Optional candidate index peeked from one bucket cursor.
#[derive(Clone, Copy)]
enum PeekIdx {
    /// Cursor is exhausted.
    None,
    /// Next candidate direct-item index.
    Some(Count),
}

/// Borrow the sorted ascending candidate-index slice stored in `bucket`.
#[inline]
fn bucket_slice(bucket: &SiblingBucket) -> &[Count] {
    match bucket {
        SiblingBucket::One(single) => slice::from_ref(single),
        SiblingBucket::Many(list) => list.as_slice(),
    }
}

/// Compute the O(log N) directional sub-range of a sorted `SiblingBucket` slice.
fn compute_bucket_range<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    kslot: usize,
    hash_val: KeyHash,
    spec: &SibAxisData,
    plan: &KeyedPlan<T::Node>,
) -> BucketRange
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Some(bucket) = session_svc
        .state
        .sibling_index
        .slots
        .get(kslot)
        .and_then(|idx_slot| idx_slot.buckets.get(&hash_val))
    else {
        return BucketRange { lo: 0, hi: 0 };
    };
    let idxs = bucket_slice(bucket);
    match spec.nav {
        Navigation::After => BucketRange {
            lo: 0,
            hi: idxs.partition_point(|cand_idx| cand_idx.0 < plan.opos.0),
        },
        Navigation::Before => BucketRange {
            lo: idxs.partition_point(|cand_idx| cand_idx.0 <= plan.opos.0),
            hi: idxs.len(),
        },
        Navigation::Field(_)
        | Navigation::Child
        | Navigation::Descendant
        | Navigation::Nearest
        | Navigation::Parent
        | Navigation::Ancestor
        | Navigation::Prev
        | Navigation::Prior
        | Navigation::Leading
        | Navigation::Next
        | Navigation::Declaration
        | Navigation::Shadowed => {
            if spec.order_guard == KeyOrderGuard::AfterOwnerStart
                && plan.saved_sorted == Flag::Raised
                && plan.key_is_root == Flag::Raised
                && let Some(dir_slot) = session_svc.state.direct_items.slots.get(plan.sidx.0)
            {
                let lo = idxs.partition_point(|cand_idx| {
                    dir_slot
                        .items
                        .get(cand_idx.0)
                        .is_some_and(|item| item.start_offset() <= plan.owner_bound.start)
                });
                BucketRange { lo, hi: idxs.len() }
            } else {
                BucketRange {
                    lo: 0,
                    hi: idxs.len(),
                }
            }
        }
    }
}

/// Test whether a child/field candidate item passes `KeyOrderGuard::AfterOwnerStart`.
#[inline]
fn child_order_ok<Node>(
    item: CachedDirectItem<Node>,
    spec: &SibAxisData,
    plan: &KeyedPlan<Node>,
) -> Flag
where
    Node: Copy,
{
    if plan.is_child_nav == Flag::Lowered || spec.order_guard != KeyOrderGuard::AfterOwnerStart {
        return Flag::Raised;
    }
    let ok = if plan.key_is_root == Flag::Raised {
        item.start_offset() > plan.owner_bound.start
    } else {
        item.end_offset() > plan.owner_bound.start
    };
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Static ZST scan-direction adapter eliminating runtime reverse branches during bucket merging.
trait BucketScanOrder {
    /// Return the next slice index to peek inside non-empty `range`.
    fn peek_pos(range: BucketRange) -> usize;

    /// Advance `range` by one element in this scan direction.
    fn advance(range: &mut BucketRange);

    /// Compare two candidate indices in priority order for this scan direction.
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering;
}

/// Ascending scan order over sorted bucket indices.
struct ForwardBucketScan;

impl BucketScanOrder for ForwardBucketScan {
    #[inline]
    fn peek_pos(range: BucketRange) -> usize {
        range.lo
    }

    #[inline]
    fn advance(range: &mut BucketRange) {
        range.lo = range.lo.saturating_add(1);
    }

    #[inline]
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering {
        lhs.0.cmp(&rhs.0)
    }
}

/// Descending scan order over sorted bucket indices (`CollectLast`).
struct ReverseBucketScan;

impl BucketScanOrder for ReverseBucketScan {
    #[inline]
    fn peek_pos(range: BucketRange) -> usize {
        range.hi - 1
    }

    #[inline]
    fn advance(range: &mut BucketRange) {
        range.hi = range.hi.saturating_sub(1);
    }

    #[inline]
    fn cmp_priority(lhs: Count, rhs: Count) -> Ordering {
        rhs.0.cmp(&lhs.0)
    }
}

/// Peek the next candidate index from `bucket[hash_val]` at `range` without copying.
#[inline]
fn peek_bucket<O, Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    kslot: usize,
    hash_val: KeyHash,
    range: BucketRange,
) -> PeekIdx
where
    O: BucketScanOrder,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if range.is_empty() == Flag::Raised {
        return PeekIdx::None;
    }
    let Some(bucket) = session_svc
        .state
        .sibling_index
        .slots
        .get(kslot)
        .and_then(|idx_slot| idx_slot.buckets.get(&hash_val))
    else {
        return PeekIdx::None;
    };
    let idxs = bucket_slice(bucket);
    match idxs.get(O::peek_pos(range)).copied() {
        Some(idx) => PeekIdx::Some(idx),
        None => PeekIdx::None,
    }
}

/// Zero-allocation sorted merge cursor over 1 or 2 `SiblingBucket` slices.
struct BucketCursor {
    /// Primary bucket hash key.
    hash_a: KeyHash,
    /// Remaining half-open directional slice in bucket A.
    range_a: BucketRange,
    /// Raised when a distinct secondary bucket (inferred float) is also merged.
    use_second: Flag,
    /// Secondary bucket hash key (used only when `use_second == Flag::Raised`).
    hash_b: KeyHash,
    /// Remaining half-open directional slice in bucket B.
    range_b: BucketRange,
}

impl BucketCursor {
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
        kslot: usize,
    ) -> PeekIdx
    where
        O: BucketScanOrder,
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        let next_a = peek_bucket::<O, _, _>(session_svc, kslot, self.hash_a, self.range_a);
        let next_b = if self.use_second == Flag::Raised {
            peek_bucket::<O, _, _>(session_svc, kslot, self.hash_b, self.range_b)
        } else {
            PeekIdx::None
        };
        match (next_a, next_b) {
            (PeekIdx::None, PeekIdx::None) => PeekIdx::None,
            (PeekIdx::Some(idx_a), PeekIdx::None) => {
                O::advance(&mut self.range_a);
                PeekIdx::Some(idx_a)
            }
            (PeekIdx::None, PeekIdx::Some(idx_b)) => {
                O::advance(&mut self.range_b);
                PeekIdx::Some(idx_b)
            }
            (PeekIdx::Some(idx_a), PeekIdx::Some(idx_b)) => match O::cmp_priority(idx_a, idx_b) {
                Ordering::Less => {
                    O::advance(&mut self.range_a);
                    PeekIdx::Some(idx_a)
                }
                Ordering::Greater => {
                    O::advance(&mut self.range_b);
                    PeekIdx::Some(idx_b)
                }
                Ordering::Equal => {
                    O::advance(&mut self.range_a);
                    O::advance(&mut self.range_b);
                    PeekIdx::Some(idx_a)
                }
            },
        }
    }
}

/// Lazily iterate matching hash-bucket candidates under static scan direction `O`.
fn eval_keyed_lazy_with<O, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    probe: KeyedProbeState,
    tag: SiblingIndexTag<T::Node>,
    spec: &SibAxisData,
    plan: &KeyedPlan<T::Node>,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    O: BucketScanOrder,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let (hash_a, use_second, hash_b) = match probe.wanted_hash {
        HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
        HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
    };
    let range_a = compute_bucket_range(session_svc, probe.kslot, hash_a, spec, plan);
    let range_b = if use_second == Flag::Raised {
        compute_bucket_range(session_svc, probe.kslot, hash_b, spec, plan)
    } else {
        BucketRange { lo: 0, hi: 0 }
    };
    let mut cursor = BucketCursor {
        hash_a,
        range_a,
        use_second,
        hash_b,
        range_b,
    };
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
    let mut cur_sidx = plan.sidx;
    let mut cur_kslot = probe.kslot;
    let mut expected_gen = probe.expected_gen;
    let mut step_res = AxisStep::More;
    while cursor.is_empty() == Flag::Lowered {
        let slot_stale = session_svc
            .state
            .sibling_index
            .slots
            .get(cur_kslot)
            .is_none_or(|slot| slot.build_gen != expected_gen);
        if slot_stale {
            let (rebuilt_slot, rebuilt_gen) = super::rebuild_evicted_index(
                session_svc,
                run,
                &mut cur_sidx,
                tag,
                spec,
                plan,
                &sess,
            )?;
            cur_kslot = rebuilt_slot;
            expected_gen = rebuilt_gen;
        }
        let PeekIdx::Some(cand_idx) = cursor.pop_next::<O, _, _>(session_svc, cur_kslot) else {
            break;
        };
        let sibling::DirectItemLookup::Found(item) = sibling::fetch_direct_item(
            session_svc,
            run.step,
            plan.parent.node,
            plan.saved_granularity,
            &mut cur_sidx,
            cand_idx.0,
        ) else {
            continue;
        };
        if child_order_ok(item, spec, plan) == Flag::Lowered {
            continue;
        }
        if let CandFound::Found(cand) = item.into_cand(plan.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            step_res = session::step_cand(session_svc, run, &mut sess, cand)?;
            if step_res != AxisStep::More
                || (plan.reverse_last == Flag::Raised && sess.has_hit() == Flag::Raised)
            {
                break;
            }
        }
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}

/// Lazily iterate matching hash-bucket candidates in O(log N) + O(witnesses) with zero copies,
/// short-circuiting immediately on the first witness for `First`, `Last`, `Exists`, and `Absent`.
pub(super) fn eval_keyed_lazy<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    probe: KeyedProbeState,
    tag: SiblingIndexTag<T::Node>,
    spec: &SibAxisData,
    plan: &KeyedPlan<T::Node>,
    sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if plan.reverse_last == Flag::Raised {
        eval_keyed_lazy_with::<ReverseBucketScan, _, _>(
            session_svc,
            run,
            probe,
            tag,
            spec,
            plan,
            sess,
        )
    } else {
        eval_keyed_lazy_with::<ForwardBucketScan, _, _>(
            session_svc,
            run,
            probe,
            tag,
            spec,
            plan,
            sess,
        )
    }
}
