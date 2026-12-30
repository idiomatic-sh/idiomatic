//! Direct-children/tokens `GreedyDual` cache loaders and exact-granularity fetch helpers.

use super::super::constants::{COLD_SLOTS, SCRATCH_RETAIN_CAP};
use super::super::interface::MatcherServicePort;
use super::super::schema::{RootNode, TokenLocation};
use super::super::types::{NodeStep, VmRun};
use super::{DirectItemFetch, DirectItemLookup, MatcherSessionService};
use crate::direct_match::concepts::vm_ops::schema::DirectItemsGranularity;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::iter;
use std::mem;

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Resolve an exact list. Token-heavy parents cannot change the work or
    /// the ordinals of an AST-only traversal, even while an outer probe is suspended.
    pub(super) fn ensure_direct_items_exact(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        granularity: DirectItemsGranularity,
    ) -> Count {
        let cache = &mut self.state.direct_items;
        let idx = cache
            .slots
            .iter()
            .position(|slot| slot.owner == RootNode::Bound(parent_node))
            .unwrap_or_else(|| {
                cache
                    .order
                    .recent
                    .iter()
                    .rev()
                    .take(COLD_SLOTS)
                    .copied()
                    .min_by_key(|&pos| cache.slots.get(pos.0).map(|slot| slot.credit))
                    .map_or(0, |pos| pos.0)
            });
        if let Some(slot) = cache.slots.get_mut(idx) {
            if slot.owner != RootNode::Bound(parent_node) {
                cache.order.floor = cache.order.floor.max(slot.credit);
                for view in iter::once(&mut slot.active).chain(&mut slot.alternates) {
                    view.items.clear();
                    if view.items.capacity() > SCRATCH_RETAIN_CAP {
                        view.items.shrink_to(SCRATCH_RETAIN_CAP);
                    }
                    view.loaded = Flag::Lowered;
                }
                slot.owner = RootNode::Bound(parent_node);
                slot.cost = Count(0);
            }
            if slot.active.granularity != granularity
                && let Some(view) = slot
                    .alternates
                    .iter_mut()
                    .find(|view| view.granularity == granularity)
            {
                mem::swap(&mut slot.active, view);
            }
            if slot.active.loaded == Flag::Raised {
                slot.credit = cache.order.touch(Count(idx), slot.cost);
                return Count(idx);
            }
        }
        self.collect_direct_into_slot(step, parent_node, Count(idx));
        let filled = &mut self.state.direct_items;
        if let Some(slot) = filled.slots.get_mut(idx) {
            slot.active.loaded = Flag::Raised;
            let sorted = slot.active.items.windows(2).all(
                |pair| matches!(pair,[left,right] if left.start_offset()<=right.start_offset()),
            );
            slot.active.sorted_by_start = if sorted { Flag::Raised } else { Flag::Lowered };
            slot.cost.0 = slot.cost.0.saturating_add(slot.active.items.len());
            slot.credit = filled.order.touch(Count(idx), slot.cost);
        }
        Count(idx)
    }

    /// The same owner may be reached at unrelated virtual depths. Key by
    /// the provider handle so all routes share the same ordinal projection.
    pub(super) fn token_location(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        parent: T::Node,
        rank: Count,
    ) -> Result<TokenLocation, WalkError> {
        let ranks = &self.state.direct_items.ranks;
        if let Some(&bounds) = ranks.owners.get(&parent) {
            return ranks.at(bounds, rank);
        }
        let idx =
            self.ensure_direct_items_exact(run.step, parent, DirectItemsGranularity::AllTokens);
        let lists = &mut self.state.direct_items;
        let slot = lists.slots.get(idx.0).ok_or(WalkError::Library)?;
        let bounds = lists.ranks.project(parent, &slot.active.items);
        lists.ranks.at(bounds, rank)
    }

    /// Fetch `items[cursor]` for `(parent_node, exact_granularity)` in O(1) with cache re-validation.
    #[inline]
    pub(super) fn fetch_direct_item(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        exact_granularity: DirectItemsGranularity,
        cur_sidx: Count,
        cursor: Count,
    ) -> DirectItemFetch<T::Node> {
        let stale = self
            .state
            .direct_items
            .slots
            .get(cur_sidx.0)
            .is_none_or(|slot| {
                slot.owner != RootNode::Bound(parent_node)
                    || slot.active.granularity != exact_granularity
            });
        let valid_sidx = if stale {
            self.ensure_direct_items_exact(step, parent_node, exact_granularity)
        } else {
            cur_sidx
        };
        let lookup = match self
            .state
            .direct_items
            .slots
            .get(valid_sidx.0)
            .and_then(|slot| slot.active.items.get(cursor.0))
            .copied()
        {
            Some(item) => DirectItemLookup::Found(item),
            None => DirectItemLookup::Absent,
        };
        DirectItemFetch { lookup, valid_sidx }
    }
}
