//! Lazy zero-copy hash-bucket probing and O(log N) directional short-circuiting for `keyed.rs`.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    ActiveKeyFilter, AxisStep, HashedKey, KeyHash, MatchFlow, MatchKeyProbe, PeekIdx,
    SiblingIndexTag,
};
use super::super::types::{
    AxisEval, BucketRange, CachedDirectItem, CandFound, KeyedPlan, KeyedProbeState,
    RebuiltSiblingSlot, SibBucketCursor, SiblingKeyCache,
};
use super::{DirectItemFetch, DirectItemLookup, KeyedCandStep, MatcherSessionService, local};
use crate::direct_match::concepts::vm_ir::schema::KeyOrderGuard;
use crate::direct_match::concepts::vm_ops::schema::SibAxisData;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Navigation;
use std::cmp::Ordering;

impl BucketRange {
    /// Return `Flag::Raised` when no indices remain in this bucket range.
    #[inline]
    const fn is_empty(self) -> Flag {
        if self.lo.0 >= self.hi.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Peek the next candidate index from `bucket[hash_val]` in ascending order without copying.
    #[inline]
    fn peek_asc<Node>(
        self,
        cache: &SiblingKeyCache<Node>,
        kslot: Count,
        hash_val: KeyHash,
    ) -> Result<PeekIdx, WalkError> {
        if self.is_empty() == Flag::Raised {
            return Ok(PeekIdx::None);
        }
        let Some(idx_slot) = cache.slots.get(kslot.0) else {
            return Ok(PeekIdx::None);
        };
        let Some(bucket) = idx_slot.buckets.get(&hash_val) else {
            return Ok(PeekIdx::None);
        };
        let idxs = idx_slot.bucket_slice(bucket)?;
        Ok(match idxs.get(self.lo.0).copied() {
            Some(idx) => PeekIdx::Some(idx),
            None => PeekIdx::None,
        })
    }

    /// Peek the next candidate index from `bucket[hash_val]` in descending order without copying.
    #[inline]
    fn peek_desc<Node>(
        self,
        cache: &SiblingKeyCache<Node>,
        kslot: Count,
        hash_val: KeyHash,
    ) -> Result<PeekIdx, WalkError> {
        if self.is_empty() == Flag::Raised {
            return Ok(PeekIdx::None);
        }
        let Some(idx_slot) = cache.slots.get(kslot.0) else {
            return Ok(PeekIdx::None);
        };
        let Some(bucket) = idx_slot.buckets.get(&hash_val) else {
            return Ok(PeekIdx::None);
        };
        let idxs = idx_slot.bucket_slice(bucket)?;
        Ok(match idxs.get(self.hi.0 - 1).copied() {
            Some(idx) => PeekIdx::Some(idx),
            None => PeekIdx::None,
        })
    }
}

impl SibBucketCursor {
    /// Return `Flag::Raised` when no indices remain in either bucket range.
    #[inline]
    const fn is_empty(&self) -> Flag {
        if self.r1.lo.0 >= self.r1.hi.0 && self.r2.lo.0 >= self.r2.hi.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pop the next deduplicated candidate index in ascending order in O(1).
    #[inline]
    fn pop_next_asc<Node>(
        &mut self,
        cache: &SiblingKeyCache<Node>,
        kslot: Count,
    ) -> Result<PeekIdx, WalkError> {
        let next_a = self.r1.peek_asc(cache, kslot, self.h1)?;
        let next_b = if self.r2.is_empty() == Flag::Lowered {
            self.r2.peek_asc(cache, kslot, self.h2)?
        } else {
            PeekIdx::None
        };
        Ok(match (next_a, next_b) {
            (PeekIdx::None, PeekIdx::None) => PeekIdx::None,
            (PeekIdx::Some(idx_a), PeekIdx::None) => {
                self.r1.lo = Count(self.r1.lo.0.saturating_add(1));
                PeekIdx::Some(idx_a)
            }
            (PeekIdx::None, PeekIdx::Some(idx_b)) => {
                self.r2.lo = Count(self.r2.lo.0.saturating_add(1));
                PeekIdx::Some(idx_b)
            }
            (PeekIdx::Some(idx_a), PeekIdx::Some(idx_b)) => match idx_a.0.cmp(&idx_b.0) {
                Ordering::Less => {
                    self.r1.lo = Count(self.r1.lo.0.saturating_add(1));
                    PeekIdx::Some(idx_a)
                }
                Ordering::Greater => {
                    self.r2.lo = Count(self.r2.lo.0.saturating_add(1));
                    PeekIdx::Some(idx_b)
                }
                Ordering::Equal => {
                    self.r1.lo = Count(self.r1.lo.0.saturating_add(1));
                    self.r2.lo = Count(self.r2.lo.0.saturating_add(1));
                    PeekIdx::Some(idx_a)
                }
            },
        })
    }

    /// Pop the next deduplicated candidate index in descending (`CollectLast`) order in O(1).
    #[inline]
    fn pop_next_desc<Node>(
        &mut self,
        cache: &SiblingKeyCache<Node>,
        kslot: Count,
    ) -> Result<PeekIdx, WalkError> {
        let next_a = self.r1.peek_desc(cache, kslot, self.h1)?;
        let next_b = if self.r2.is_empty() == Flag::Lowered {
            self.r2.peek_desc(cache, kslot, self.h2)?
        } else {
            PeekIdx::None
        };
        Ok(match (next_a, next_b) {
            (PeekIdx::None, PeekIdx::None) => PeekIdx::None,
            (PeekIdx::Some(idx_a), PeekIdx::None) => {
                self.r1.hi = Count(self.r1.hi.0.saturating_sub(1));
                PeekIdx::Some(idx_a)
            }
            (PeekIdx::None, PeekIdx::Some(idx_b)) => {
                self.r2.hi = Count(self.r2.hi.0.saturating_sub(1));
                PeekIdx::Some(idx_b)
            }
            (PeekIdx::Some(idx_a), PeekIdx::Some(idx_b)) => match idx_b.0.cmp(&idx_a.0) {
                Ordering::Less => {
                    self.r1.hi = Count(self.r1.hi.0.saturating_sub(1));
                    PeekIdx::Some(idx_a)
                }
                Ordering::Greater => {
                    self.r2.hi = Count(self.r2.hi.0.saturating_sub(1));
                    PeekIdx::Some(idx_b)
                }
                Ordering::Equal => {
                    self.r1.hi = Count(self.r1.hi.0.saturating_sub(1));
                    self.r2.hi = Count(self.r2.hi.0.saturating_sub(1));
                    PeekIdx::Some(idx_a)
                }
            },
        })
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

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Compute the O(log N) directional sub-range of a sorted `SiblingBucket` slice.
    fn compute_bucket_range(
        &self,
        kslot: Count,
        hash_val: KeyHash,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<BucketRange, WalkError> {
        let Some(idx_slot) = self.state.sibling_index.slots.get(kslot.0) else {
            return Ok(BucketRange {
                lo: Count(0),
                hi: Count(0),
            });
        };
        let Some(bucket) = idx_slot.buckets.get(&hash_val) else {
            return Ok(BucketRange {
                lo: Count(0),
                hi: Count(0),
            });
        };
        let idxs = idx_slot.bucket_slice(bucket)?;
        Ok(match spec.nav {
            Navigation::After => BucketRange {
                lo: Count(0),
                hi: Count(idxs.partition_point(|cand_idx| cand_idx.0 < plan.opos.0)),
            },
            Navigation::Before => BucketRange {
                lo: Count(idxs.partition_point(|cand_idx| cand_idx.0 <= plan.opos.0)),
                hi: Count(idxs.len()),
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
                    && let Some(dir_slot) = self.state.direct_items.slots.get(plan.sidx.0)
                {
                    let lo = idxs.partition_point(|cand_idx| {
                        dir_slot
                            .active
                            .items
                            .get(cand_idx.0)
                            .is_some_and(|item| item.start_offset() <= plan.owner_bound.start)
                    });
                    BucketRange {
                        lo: Count(lo),
                        hi: Count(idxs.len()),
                    }
                } else {
                    BucketRange {
                        lo: Count(0),
                        hi: Count(idxs.len()),
                    }
                }
            }
        })
    }

    /// Initialize the 1- or 2-bucket merge cursor for `probe` and push the exact key filter.
    fn init_keyed_probe_cursor(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: KeyedProbeState,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<SibBucketCursor, WalkError> {
        let (h1, has_second, h2) = match probe.wanted_hash {
            HashedKey::Two(first, second) if second != first => (first, Flag::Raised, second),
            HashedKey::One(first) | HashedKey::Two(first, _) => (first, Flag::Lowered, first),
        };
        let r1 = self.compute_bucket_range(probe.kslot, h1, spec, plan)?;
        let r2 = if has_second == Flag::Raised {
            self.compute_bucket_range(probe.kslot, h2, spec, plan)?
        } else {
            BucketRange {
                lo: Count(0),
                hi: Count(0),
            }
        };
        let cursor = SibBucketCursor { h1, r1, h2, r2 };
        if cursor.is_empty() == Flag::Raised {
            return Ok(cursor);
        }
        let MatchKeyProbe::Present(wanted) =
            self.eval_key(axis.run.step.source, plan.owner_bound, plan.property)?
        else {
            return Ok(SibBucketCursor {
                h1,
                r1: BucketRange {
                    lo: Count(0),
                    hi: Count(0),
                },
                h2,
                r2: BucketRange {
                    lo: Count(0),
                    hi: Count(0),
                },
            });
        };
        self.state.key_stack.push(ActiveKeyFilter {
            depth: self.state.cont_depth,
            sibling: plan.sibling,
            property: plan.property,
            wanted,
        });
        axis.sess.key_pushed = Flag::Raised;
        Ok(cursor)
    }

    /// Evaluate one popped sibling candidate index, returning the step and validated cache slot.
    #[inline]
    fn step_keyed_bucket_cand(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cur_sidx: Count,
        cand_idx: Count,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<KeyedCandStep, WalkError> {
        let DirectItemFetch { lookup, valid_sidx } = self.fetch_direct_item(
            axis.run.step,
            plan.parent.node,
            plan.saved_granularity,
            cur_sidx,
            cand_idx,
        );
        let DirectItemLookup::Found(item) = lookup else {
            return Ok(KeyedCandStep {
                step: AxisStep::More,
                valid_sidx,
            });
        };
        if child_order_ok(item, spec, plan) == Flag::Lowered {
            return Ok(KeyedCandStep {
                step: AxisStep::More,
                valid_sidx,
            });
        }
        if let CandFound::Found(cand) = item.into_cand(plan.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            let step = self.step_cand(axis, cand)?;
            return Ok(KeyedCandStep { step, valid_sidx });
        }
        Ok(KeyedCandStep {
            step: AxisStep::More,
            valid_sidx,
        })
    }

    /// Lazily iterate matching hash-bucket candidates in ascending order.
    pub(super) fn eval_keyed_lazy_fwd(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: KeyedProbeState,
        tag: SiblingIndexTag<T::Node>,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let mut cursor = self.init_keyed_probe_cursor(axis, probe, spec, plan)?;
        let mut cur_sidx = plan.sidx;
        let mut cur_kslot = probe.kslot;
        let mut expected_gen = probe.expected_gen;
        let mut step_res = AxisStep::More;
        while cursor.is_empty() == Flag::Lowered {
            let slot_stale = self
                .state
                .sibling_index
                .slots
                .get(cur_kslot.0)
                .is_none_or(|slot| slot.build_gen != expected_gen);
            if slot_stale {
                let RebuiltSiblingSlot {
                    kslot,
                    build_gen,
                    sidx,
                } = self.rebuild_evicted_index(axis, tag, spec, plan)?;
                cur_kslot = kslot;
                expected_gen = build_gen;
                cur_sidx = sidx;
            }
            let PeekIdx::Some(cand_idx) =
                cursor.pop_next_asc(&self.state.sibling_index, cur_kslot)?
            else {
                break;
            };
            let outcome = self.step_keyed_bucket_cand(axis, cur_sidx, cand_idx, spec, plan)?;
            cur_sidx = outcome.valid_sidx;
            step_res = outcome.step;
            if step_res != AxisStep::More {
                break;
            }
        }
        self.finish_axis(axis, step_res)
    }

    /// Lazily iterate matching hash-bucket candidates in descending (`CollectLast`) order.
    pub(super) fn eval_keyed_lazy_rev(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: KeyedProbeState,
        tag: SiblingIndexTag<T::Node>,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let mut cursor = self.init_keyed_probe_cursor(axis, probe, spec, plan)?;
        let mut cur_sidx = plan.sidx;
        let mut cur_kslot = probe.kslot;
        let mut expected_gen = probe.expected_gen;
        let mut step_res = AxisStep::More;
        while cursor.is_empty() == Flag::Lowered {
            let slot_stale = self
                .state
                .sibling_index
                .slots
                .get(cur_kslot.0)
                .is_none_or(|slot| slot.build_gen != expected_gen);
            if slot_stale {
                let RebuiltSiblingSlot {
                    kslot,
                    build_gen,
                    sidx,
                } = self.rebuild_evicted_index(axis, tag, spec, plan)?;
                cur_kslot = kslot;
                expected_gen = build_gen;
                cur_sidx = sidx;
            }
            let PeekIdx::Some(cand_idx) =
                cursor.pop_next_desc(&self.state.sibling_index, cur_kslot)?
            else {
                break;
            };
            let outcome = self.step_keyed_bucket_cand(axis, cur_sidx, cand_idx, spec, plan)?;
            cur_sidx = outcome.valid_sidx;
            step_res = outcome.step;
            if step_res != AxisStep::More || axis.sess.has_hit() == Flag::Raised {
                break;
            }
        }
        self.finish_axis(axis, step_res)
    }
}
