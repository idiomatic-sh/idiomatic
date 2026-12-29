//! Direct-children/tokens `GreedyDual` cache loaders and exact-granularity fetch helpers.

use super::super::constants::COLD_SLOTS;
use super::super::types::{CachedDirectItem, NodeStep, RootNode, TokenLocation, VmRun};
use super::MatcherCore;
use crate::direct_match::concepts::vm_ir::ops::DirectItemsGranularity;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::mem;

/// Outcome of fetching one direct item from `DirectItemsCache` with cache re-validation.
#[derive(Clone, Copy)]
pub(super) enum DirectItemLookup<Node> {
    /// Requested index is out of range.
    Absent,
    /// Cached direct child item at the requested index.
    Found(CachedDirectItem<Node>),
}

/// Borrowed execution stage for `sibling_items.rs`.
pub(super) struct SiblingItemsStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<T> SiblingItemsStage<'_, MatcherCore<'_, T>>
where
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
        let cache = &mut self.svc.state.direct_items;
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
                    .min_by_key(|&pos| cache.slots.get(pos).map(|slot| slot.credit))
                    .unwrap_or(0)
            });
        if let Some(slot) = cache.slots.get_mut(idx) {
            if slot.owner != RootNode::Bound(parent_node) {
                cache.order.floor = cache.order.floor.max(slot.credit);
                for view in std::iter::once(&mut slot.active).chain(&mut slot.alternates) {
                    view.items.clear();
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
                slot.credit = cache.order.touch(idx, slot.cost);
                return Count(idx);
            }
        }
        super::axes::AxesStage { svc: self.svc }.collect_direct_into_slot(step, parent_node, idx);
        let filled = &mut self.svc.state.direct_items;
        if let Some(slot) = filled.slots.get_mut(idx) {
            slot.active.loaded = Flag::Raised;
            let sorted = slot.active.items.windows(2).all(
                |pair| matches!(pair,[left,right] if left.start_offset()<=right.start_offset()),
            );
            slot.active.sorted_by_start = if sorted { Flag::Raised } else { Flag::Lowered };
            slot.cost.0 = slot.cost.0.saturating_add(slot.active.items.len());
            slot.credit = filled.order.touch(idx, slot.cost);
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
        let ranks = &self.svc.state.direct_items.ranks;
        if let Some(&bounds) = ranks.owners.get(&parent) {
            return ranks.at(bounds, rank);
        }
        let idx =
            self.ensure_direct_items_exact(run.step, parent, DirectItemsGranularity::AllTokens);
        let lists = &mut self.svc.state.direct_items;
        let slot = lists.slots.get(idx.0).ok_or(WalkError::Library)?;
        let bounds = lists.ranks.project(parent, &slot.active.items);
        lists.ranks.at(bounds, rank)
    }

    /// Fetch `items[cursor]` for `(parent_node, exact_granularity)` in O(1), returning `(item, valid_sidx)`.
    #[inline]
    pub(super) fn fetch_direct_item(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        exact_granularity: DirectItemsGranularity,
        cur_sidx: Count,
        cursor: usize,
    ) -> (DirectItemLookup<T::Node>, Count) {
        let stale = self
            .svc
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
        let found = match self
            .svc
            .state
            .direct_items
            .slots
            .get(valid_sidx.0)
            .and_then(|slot| slot.active.items.get(cursor))
            .copied()
        {
            Some(item) => DirectItemLookup::Found(item),
            None => DirectItemLookup::Absent,
        };
        (found, valid_sidx)
    }
}
