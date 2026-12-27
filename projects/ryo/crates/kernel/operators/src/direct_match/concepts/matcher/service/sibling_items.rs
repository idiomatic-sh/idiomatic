//! Direct-children/tokens LRU cache loaders and exact-granularity fetch helpers.

use super::super::interface::MatcherServicePort;
use super::super::types::{CachedDirectItem, DirectItemsGranularity, NodeStep, RootNode};
use super::MatcherSessionService;
use crate::direct_match::schema::MatcherObserver;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{Count, Flag};

/// Cache granularity matching policy for `ensure_direct_items_loaded`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectItemsMatch {
    /// Accept any cached slot whose granularity satisfies `L::GRANULARITY`.
    Satisfies,
    /// Require exact granularity equality so precomputed direct-item indices remain identical.
    Exact,
}

/// Outcome of fetching one direct item from `DirectItemsCache` with cache re-validation.
#[derive(Clone, Copy)]
pub(super) enum DirectItemLookup<Node> {
    /// Requested index is out of range.
    Absent,
    /// Cached direct child item at the requested index.
    Found(CachedDirectItem<Node>),
}

/// Static ZST adapter selecting which direct child/token items to collect into a cache slot.
pub(super) trait DirectItemsLoader {
    /// Cached granularity recorded on the populated `DirectItemsSlot`.
    const GRANULARITY: DirectItemsGranularity;

    /// Populate `session_svc.state.direct_items.slots[evict].items` with direct children/tokens.
    fn populate<Owner, T, O>(
        session_svc: &mut MatcherSessionService<'_, Owner, T, O>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        evict: usize,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
        O: MatcherObserver;
}

/// Collect direct AST child nodes only.
pub(super) struct NodesOnlyItems;

impl DirectItemsLoader for NodesOnlyItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::NodesOnly;

    fn populate<Owner, T, O>(
        session_svc: &mut MatcherSessionService<'_, Owner, T, O>,
        _: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        evict: usize,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
        O: MatcherObserver,
    {
        let node_base = session_svc.state.nodes_buf.len();
        session_svc
            .tree
            .children(parent_node, &mut session_svc.state.nodes_buf);
        let count = session_svc.state.nodes_buf.len().saturating_sub(node_base);
        session_svc.state.clear_field_counts();
        if let Some(slot) = session_svc.state.direct_items.slots.get_mut(evict) {
            slot.items.clear();
            slot.items.reserve(count);
            if let Some(children) = session_svc.state.nodes_buf.get(node_base..) {
                for &child in children {
                    let facts = session_svc.tree.node(child);
                    let entry = session_svc
                        .state
                        .field_counts
                        .entry(facts.field)
                        .or_insert(0);
                    let field_idx = Count(*entry);
                    *entry += 1;
                    slot.items.push(CachedDirectItem::Node {
                        node: child,
                        facts,
                        idx: field_idx,
                    });
                }
            }
        }
        session_svc.state.truncate_nodes_buf(node_base);
    }
}

/// Collect direct AST child nodes merged with significant (non-trivia) tokens.
pub(super) struct SignificantTokenItems;

impl DirectItemsLoader for SignificantTokenItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::SignificantTokens;

    fn populate<Owner, T, O>(
        session_svc: &mut MatcherSessionService<'_, Owner, T, O>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        evict: usize,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
        O: MatcherObserver,
    {
        super::axes::AxesStage { svc: session_svc }.collect_direct_into_slot(
            step,
            parent_node,
            TokenSelection::SignificantOnly,
            evict,
        );
    }
}

/// Collect direct AST child nodes merged with all tokens including trivia.
pub(super) struct AllTokenItems;

impl DirectItemsLoader for AllTokenItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::AllTokens;

    fn populate<Owner, T, O>(
        session_svc: &mut MatcherSessionService<'_, Owner, T, O>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        evict: usize,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
        O: MatcherObserver,
    {
        super::axes::AxesStage { svc: session_svc }.collect_direct_into_slot(
            step,
            parent_node,
            TokenSelection::All,
            evict,
        );
    }
}

/// Borrowed execution stage for `sibling_items.rs`.
pub(super) struct SiblingItemsStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> SiblingItemsStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Ensure the direct-items LRU cache holds `parent_node` under `policy` via static loader `L`.
    fn ensure_direct_items_loaded<L>(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        policy: DirectItemsMatch,
    ) -> Count
    where
        L: DirectItemsLoader,
    {
        self.svc.state.direct_items.lru_tick = self.svc.state.direct_items.lru_tick.wrapping_add(1);
        let tick = self.svc.state.direct_items.lru_tick;
        if let Some(idx) = self.svc.state.direct_items.slots.iter().position(|slot| {
            slot.owner == RootNode::Bound(parent_node)
                && match policy {
                    DirectItemsMatch::Satisfies => {
                        slot.granularity.satisfies(L::GRANULARITY) == Flag::Raised
                    }
                    DirectItemsMatch::Exact => slot.granularity == L::GRANULARITY,
                }
        }) {
            if let Some(slot) = self.svc.state.direct_items.slots.get_mut(idx) {
                slot.last_used = tick;
            }
            return Count(idx);
        }
        let evict = self
            .svc
            .state
            .direct_items
            .slots
            .iter()
            .position(|slot| slot.owner == RootNode::Bound(parent_node))
            .unwrap_or_else(|| {
                let mut best_idx = 0_usize;
                let mut best_tick = u64::MAX;
                for (idx, slot) in self.svc.state.direct_items.slots.iter().enumerate() {
                    if slot.last_used < best_tick {
                        best_tick = slot.last_used;
                        best_idx = idx;
                    }
                }
                best_idx
            });
        if let Some(slot) = self.svc.state.direct_items.slots.get_mut(evict) {
            slot.owner = RootNode::Unset;
        }
        L::populate(self.svc, step, parent_node, evict);
        if let Some(slot) = self.svc.state.direct_items.slots.get_mut(evict) {
            let sorted = slot.items.windows(2).all(
                |pair| matches!(pair, [left, right] if left.start_offset() <= right.start_offset()),
            );
            slot.owner = RootNode::Bound(parent_node);
            slot.granularity = L::GRANULARITY;
            slot.sorted_by_start = if sorted { Flag::Raised } else { Flag::Lowered };
            slot.last_used = tick;
        }
        Count(evict)
    }

    /// Ensure the direct-items LRU cache holds `parent_node` at least at loader `L`'s granularity.
    pub(super) fn ensure_direct_items_for<L>(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
    ) -> Count
    where
        L: DirectItemsLoader,
    {
        self.ensure_direct_items_loaded::<L>(step, parent_node, DirectItemsMatch::Satisfies)
    }

    /// Ensure the direct-items LRU cache holds `parent_node` at exact `granularity` (index-preserving).
    pub(super) fn ensure_direct_items_exact(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        granularity: DirectItemsGranularity,
    ) -> Count {
        match granularity {
            DirectItemsGranularity::NodesOnly => self.ensure_direct_items_loaded::<NodesOnlyItems>(
                step,
                parent_node,
                DirectItemsMatch::Exact,
            ),
            DirectItemsGranularity::SignificantTokens => self
                .ensure_direct_items_loaded::<SignificantTokenItems>(
                    step,
                    parent_node,
                    DirectItemsMatch::Exact,
                ),
            DirectItemsGranularity::AllTokens => self.ensure_direct_items_loaded::<AllTokenItems>(
                step,
                parent_node,
                DirectItemsMatch::Exact,
            ),
        }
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
                slot.owner != RootNode::Bound(parent_node) || slot.granularity != exact_granularity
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
            .and_then(|slot| slot.items.get(cursor))
            .copied()
        {
            Some(item) => DirectItemLookup::Found(item),
            None => DirectItemLookup::Absent,
        };
        (found, valid_sidx)
    }
}
