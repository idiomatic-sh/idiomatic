//! Direct-children/tokens LRU cache loaders and exact-granularity fetch helpers.

use super::super::interface::MatcherServicePort;
use super::super::types::{CachedDirectItem, DirectItemsGranularity, NodeStep, RootNode};
use super::{MatcherSessionService, axes};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{Count, Flag};
use std::mem;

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

    /// Populate `items` with direct children/tokens of `parent_node`.
    fn populate<Owner, T>(
        session_svc: &mut MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        items: &mut Vec<CachedDirectItem<T::Node>>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;
}

/// Collect direct AST child nodes only.
pub(super) struct NodesOnlyItems;

impl DirectItemsLoader for NodesOnlyItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::NodesOnly;

    fn populate<Owner, T>(
        session_svc: &mut MatcherSessionService<'_, Owner, T>,
        _: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        items: &mut Vec<CachedDirectItem<T::Node>>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        let node_base = session_svc.state.nodes_buf.len();
        session_svc
            .tree
            .children(parent_node, &mut session_svc.state.nodes_buf);
        items.clear();
        let count = session_svc.state.nodes_buf.len().saturating_sub(node_base);
        items.reserve(count);
        session_svc.state.field_counts.clear();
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
                items.push(CachedDirectItem::Node {
                    node: child,
                    facts,
                    idx: field_idx,
                });
            }
        }
        session_svc.state.nodes_buf.truncate(node_base);
    }
}

/// Collect direct AST child nodes merged with significant (non-trivia) tokens.
pub(super) struct SignificantTokenItems;

impl DirectItemsLoader for SignificantTokenItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::SignificantTokens;

    fn populate<Owner, T>(
        session_svc: &mut MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        items: &mut Vec<CachedDirectItem<T::Node>>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        axes::collect_direct_into(
            session_svc,
            step,
            parent_node,
            TokenSelection::SignificantOnly,
            items,
        );
    }
}

/// Collect direct AST child nodes merged with all tokens including trivia.
pub(super) struct AllTokenItems;

impl DirectItemsLoader for AllTokenItems {
    const GRANULARITY: DirectItemsGranularity = DirectItemsGranularity::AllTokens;

    fn populate<Owner, T>(
        session_svc: &mut MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        items: &mut Vec<CachedDirectItem<T::Node>>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        axes::collect_direct_into(session_svc, step, parent_node, TokenSelection::All, items);
    }
}

/// Ensure the direct-items LRU cache holds `parent_node` under `policy` via static loader `L`.
fn ensure_direct_items_loaded<L, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    parent_node: T::Node,
    policy: DirectItemsMatch,
) -> Count
where
    L: DirectItemsLoader,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.direct_items.lru_tick =
        session_svc.state.direct_items.lru_tick.wrapping_add(1);
    let tick = session_svc.state.direct_items.lru_tick;
    if let Some(idx) = session_svc
        .state
        .direct_items
        .slots
        .iter()
        .position(|slot| {
            slot.owner == RootNode::Bound(parent_node)
                && match policy {
                    DirectItemsMatch::Satisfies => {
                        slot.granularity.satisfies(L::GRANULARITY) == Flag::Raised
                    }
                    DirectItemsMatch::Exact => slot.granularity == L::GRANULARITY,
                }
        })
    {
        if let Some(slot) = session_svc.state.direct_items.slots.get_mut(idx) {
            slot.last_used = tick;
        }
        return Count(idx);
    }
    let evict = session_svc
        .state
        .direct_items
        .slots
        .iter()
        .position(|slot| slot.owner == RootNode::Bound(parent_node))
        .unwrap_or_else(|| {
            let mut best_idx = 0_usize;
            let mut best_tick = u64::MAX;
            for (idx, slot) in session_svc.state.direct_items.slots.iter().enumerate() {
                if slot.last_used < best_tick {
                    best_tick = slot.last_used;
                    best_idx = idx;
                }
            }
            best_idx
        });
    let mut items = match session_svc.state.direct_items.slots.get_mut(evict) {
        Some(slot) => {
            slot.owner = RootNode::Unset;
            mem::take(&mut slot.items)
        }
        None => Vec::new(),
    };
    L::populate(session_svc, step, parent_node, &mut items);
    let sorted = items
        .windows(2)
        .all(|pair| matches!(pair, [left, right] if left.start_offset() <= right.start_offset()));
    if let Some(slot) = session_svc.state.direct_items.slots.get_mut(evict) {
        slot.owner = RootNode::Bound(parent_node);
        slot.granularity = L::GRANULARITY;
        slot.sorted_by_start = if sorted { Flag::Raised } else { Flag::Lowered };
        slot.last_used = tick;
        slot.items = items;
    }
    Count(evict)
}

/// Ensure the direct-items LRU cache holds `parent_node` at least at loader `L`'s granularity.
pub(super) fn ensure_direct_items_for<L, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    parent_node: T::Node,
) -> Count
where
    L: DirectItemsLoader,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    ensure_direct_items_loaded::<L, _, _>(
        session_svc,
        step,
        parent_node,
        DirectItemsMatch::Satisfies,
    )
}

/// Ensure the direct-items LRU cache holds `parent_node` at exact `granularity` (index-preserving).
pub(super) fn ensure_direct_items_exact<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    parent_node: T::Node,
    granularity: DirectItemsGranularity,
) -> Count
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match granularity {
        DirectItemsGranularity::NodesOnly => ensure_direct_items_loaded::<NodesOnlyItems, _, _>(
            session_svc,
            step,
            parent_node,
            DirectItemsMatch::Exact,
        ),
        DirectItemsGranularity::SignificantTokens => {
            ensure_direct_items_loaded::<SignificantTokenItems, _, _>(
                session_svc,
                step,
                parent_node,
                DirectItemsMatch::Exact,
            )
        }
        DirectItemsGranularity::AllTokens => ensure_direct_items_loaded::<AllTokenItems, _, _>(
            session_svc,
            step,
            parent_node,
            DirectItemsMatch::Exact,
        ),
    }
}

/// Fetch `items[cursor]` for `(parent_node, exact_granularity)` in O(1), re-validating `cur_sidx` if evicted.
#[inline]
pub(super) fn fetch_direct_item<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    parent_node: T::Node,
    exact_granularity: DirectItemsGranularity,
    cur_sidx: &mut Count,
    cursor: usize,
) -> DirectItemLookup<T::Node>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let stale = session_svc
        .state
        .direct_items
        .slots
        .get(cur_sidx.0)
        .is_none_or(|slot| {
            slot.owner != RootNode::Bound(parent_node) || slot.granularity != exact_granularity
        });
    if stale {
        *cur_sidx = ensure_direct_items_exact(session_svc, step, parent_node, exact_granularity);
    }
    match session_svc
        .state
        .direct_items
        .slots
        .get(cur_sidx.0)
        .and_then(|slot| slot.items.get(cursor))
        .copied()
    {
        Some(item) => DirectItemLookup::Found(item),
        None => DirectItemLookup::Absent,
    }
}
