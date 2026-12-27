//! Incremental O(1)-amortized stop-scope resolution with collision-free structural `StopNodeId` interning.

use super::super::super::types::{
    DescKeyCache, NO_OWNER_IDX, OwnerKey, StopNodeEntry, StopNodeId, StopPathCache, StopScopeKey,
};
use super::super::descendant;
use super::super::descendant_keyed_index::StackRewind;
use super::euler::{AncAt, ancestor_at};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Flag, KindBits};

/// Find the longest common prefix length of `cached_path` and `[base..., extra...]` in O(1) push/pop or O(log D) switch.
fn find_path_lca<Node>(
    cached_path: &[Node],
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    total: usize,
) -> (usize, u64)
where
    Node: Copy + PartialEq,
{
    let cur_len = cached_path.len();
    if cur_len == 0 {
        return (0_usize, 0_u64);
    }
    let check_len = cur_len.min(total);
    let tip_match = match (
        ancestor_at(base_ancestors, extra_ancestors, check_len - 1),
        cached_path.get(check_len - 1),
    ) {
        (AncAt::Frame(anc), Some(&cached)) => anc.node == cached,
        _ => false,
    };
    if tip_match {
        return (check_len, 1_u64);
    }
    let mut lo = 0_usize;
    let mut hi = check_len;
    let mut steps = 1_u64;
    while lo < hi {
        steps = steps.saturating_add(1);
        let mid = lo + (hi - lo) / 2;
        let same = match (
            ancestor_at(base_ancestors, extra_ancestors, mid),
            cached_path.get(mid),
        ) {
            (AncAt::Frame(anc), Some(&cached)) => anc.node == cached,
            _ => false,
        };
        if same {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    (lo, steps)
}

/// Scoped incremental stop-scope resolver operating on `cache` for `edge`.
pub(in super::super) struct StopScopeResolver<'a, Node> {
    /// Target descendant key cache.
    pub(in super::super) cache: &'a mut DescKeyCache<Node>,
    /// Keyed descendant edge identity.
    pub(in super::super) edge: EdgeId,
}

impl<Node> StopScopeResolver<'_, Node> {
    /// Intern a concrete stop AST node to a collision-free dense `StopNodeId` (distinguishes same-span stops).
    fn intern_stop_node(
        &mut self,
        node: Node,
        facts: NodeFacts,
        depth: u32,
    ) -> Result<StopNodeId, WalkError>
    where
        Node: Copy + PartialEq,
    {
        let key = OwnerKey {
            start: facts.span.start,
            end: facts.span.end,
            kind: facts.kind,
            depth,
        };
        if let Some(&head) = self.cache.stop_node_lookup.get(&key) {
            let mut cur = head;
            while cur != NO_OWNER_IDX {
                let idx = usize::try_from(cur).ok().ok_or(WalkError::Library)?;
                let entry = self
                    .cache
                    .stop_nodes
                    .get(idx)
                    .copied()
                    .ok_or(WalkError::Library)?;
                if entry.node == node {
                    return Ok(StopNodeId(cur));
                }
                cur = entry.next_same_key;
            }
        }
        let id = u32::try_from(self.cache.stop_nodes.len())
            .ok()
            .ok_or(WalkError::Library)?;
        if id == NO_OWNER_IDX {
            return Err(WalkError::Library);
        }
        let prev_head = match self.cache.stop_node_lookup.get(&key) {
            Some(&head) => head,
            None => NO_OWNER_IDX,
        };
        self.cache.stop_nodes.push(StopNodeEntry {
            node,
            next_same_key: prev_head,
        });
        self.cache.stop_node_lookup.extend([(key, id)]);
        Ok(StopNodeId(id))
    }

    /// Resolve `StopScopeKey` in O(1) amortized via incremental per-`EdgeId` ancestor path caching.
    pub(in super::super) fn resolve<T>(
        &mut self,
        tree: &T,
        stops: &[KindBits],
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<Node>],
        extra_ancestors: &[AncestorFrame<Node>],
    ) -> Result<StopScopeKey, WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
        Node: Copy + PartialEq,
    {
        if stops.is_empty() || descendant::stops_contain(stops, owner_facts.kind) == Flag::Raised {
            return Ok(StopScopeKey::WholeFile);
        }
        let total = base_ancestors.len().saturating_add(extra_ancestors.len());
        let cache_idx = if let Some(&idx) = self.cache.stop_cache_lookup.get(&self.edge) {
            idx
        } else {
            let idx = self.cache.stop_caches.len();
            let stops_buf = self.cache.recycled_stop_vecs.pop().unwrap_or_default();
            self.cache.stop_caches.push(StopPathCache {
                path: Vec::new(),
                stops: stops_buf,
            });
            self.cache.stop_cache_lookup.extend([(self.edge, idx)]);
            idx
        };
        if total == 0 {
            let cache = self
                .cache
                .stop_caches
                .get_mut(cache_idx)
                .ok_or(WalkError::Library)?;
            StackRewind::new(&mut cache.path, 0).apply();
            StackRewind::new(&mut cache.stops, 0).apply();
            return Ok(StopScopeKey::TopLevel);
        }
        let (lca, lca_steps) = {
            let cache = self
                .cache
                .stop_caches
                .get(cache_idx)
                .ok_or(WalkError::Library)?;
            find_path_lca(&cache.path, base_ancestors, extra_ancestors, total)
        };
        self.cache.stop_resolve_steps = self.cache.stop_resolve_steps.saturating_add(lca_steps);
        {
            let cache = self
                .cache
                .stop_caches
                .get_mut(cache_idx)
                .ok_or(WalkError::Library)?;
            StackRewind::new(&mut cache.path, lca).apply();
            while let Some(&(depth, _)) = cache.stops.last() {
                if depth >= lca {
                    if cache.stops.pop().is_some() {
                        // Unwound stop beyond LCA.
                    }
                } else {
                    break;
                }
            }
        }
        for depth in lca..total {
            self.cache.stop_resolve_steps = self.cache.stop_resolve_steps.saturating_add(1);
            let AncAt::Frame(anc) = ancestor_at(base_ancestors, extra_ancestors, depth) else {
                return Err(WalkError::Library);
            };
            let stop_id = if descendant::stops_contain(stops, anc.kind) == Flag::Raised {
                let facts = tree.node(anc.node);
                let depth_u32 = u32::try_from(depth).ok().ok_or(WalkError::Library)?;
                Some(self.intern_stop_node(anc.node, facts, depth_u32)?)
            } else {
                None
            };
            let cache = self
                .cache
                .stop_caches
                .get_mut(cache_idx)
                .ok_or(WalkError::Library)?;
            cache.path.push(anc.node);
            if let Some(id) = stop_id {
                cache.stops.push((depth, id));
            }
        }
        let cache = self
            .cache
            .stop_caches
            .get(cache_idx)
            .ok_or(WalkError::Library)?;
        match cache.stops.last().copied() {
            Some((_, id)) => Ok(StopScopeKey::InsideStop(id)),
            None => Ok(StopScopeKey::TopLevel),
        }
    }
}
