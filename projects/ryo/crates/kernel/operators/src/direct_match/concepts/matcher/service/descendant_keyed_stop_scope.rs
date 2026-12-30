//! Incremental O(1)-amortized stop-scope resolution with collision-free structural `StopNodeId` interning.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    NO_OWNER_IDX, OwnerIdx, OwnerKey, StopDepthEntry, StopNodeEntry, StopNodeId, StopPathCache,
    StopScopeKey, TreeDepth, WorkSteps,
};
use super::super::types::DescKeyCache;
use super::{
    AncAt, MatcherSessionService, PathLcaResult, descendant_keyed_euler, descendant_keyed_index,
    local,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag, KindBits};

/// Find the longest common prefix length of `cached_path` and `[base..., extra...]` in O(1) push/pop or O(log D) switch.
fn find_path_lca<Node>(
    cached_path: &[Node],
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    total: Count,
) -> PathLcaResult
where
    Node: Copy + PartialEq,
{
    let cur_len = cached_path.len();
    if cur_len == 0 {
        return PathLcaResult {
            lca: Count(0),
            steps: WorkSteps(0),
        };
    }
    let check_len = cur_len.min(total.0);
    let tip_match = match (
        descendant_keyed_euler::ancestor_at(base_ancestors, extra_ancestors, Count(check_len - 1)),
        cached_path.get(check_len - 1),
    ) {
        (AncAt::Frame(anc), Some(&cached)) => anc.node == cached,
        _ => false,
    };
    if tip_match {
        return PathLcaResult {
            lca: Count(check_len),
            steps: WorkSteps(1),
        };
    }
    let mut lo = 0_usize;
    let mut hi = check_len;
    let mut steps = 1_u64;
    while lo < hi {
        steps = steps.saturating_add(1);
        let mid = lo + (hi - lo) / 2;
        let same = match (
            descendant_keyed_euler::ancestor_at(base_ancestors, extra_ancestors, Count(mid)),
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
    PathLcaResult {
        lca: Count(lo),
        steps: WorkSteps(steps),
    }
}

impl<Node> DescKeyCache<Node> {
    /// Intern a concrete stop AST node to a collision-free dense `StopNodeId` (distinguishes same-span stops).
    pub(super) fn intern_stop_node(
        &mut self,
        node: Node,
        facts: NodeFacts,
        depth: TreeDepth,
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
        if let Some(&head) = self.stop_node_lookup.get(&key) {
            let mut cur = head;
            while cur != NO_OWNER_IDX {
                let Ok(idx) = usize::try_from(cur.0) else {
                    return Err(WalkError::Library);
                };
                let entry = self
                    .stop_nodes
                    .get(idx)
                    .copied()
                    .ok_or(WalkError::Library)?;
                if entry.node == node {
                    return Ok(StopNodeId(cur.0));
                }
                cur = entry.next_same_key;
            }
        }
        let Ok(id_raw) = u32::try_from(self.stop_nodes.len()) else {
            return Err(WalkError::Library);
        };
        let id = OwnerIdx(id_raw);
        if id == NO_OWNER_IDX {
            return Err(WalkError::Library);
        }
        let prev_head = match self.stop_node_lookup.get(&key) {
            Some(&head) => head,
            None => NO_OWNER_IDX,
        };
        self.stop_nodes.push(StopNodeEntry {
            node,
            next_same_key: prev_head,
        });
        self.stop_node_lookup.extend([(key, id)]);
        Ok(StopNodeId(id_raw))
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Resolve `StopScopeKey` in O(1) amortized via incremental per-`EdgeId` ancestor path caching.
    pub(super) fn resolve_stop_scope(
        &mut self,
        edge: EdgeId,
        stops: &[KindBits],
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<T::Node>],
        extra_ancestors: &[AncestorFrame<T::Node>],
    ) -> Result<StopScopeKey, WalkError> {
        if stops.is_empty() || local::stops_contain(stops, owner_facts.kind) == Flag::Raised {
            return Ok(StopScopeKey::WholeFile);
        }
        let total = Count(base_ancestors.len().saturating_add(extra_ancestors.len()));
        let cache_idx = if let Some(&idx) = self.state.desc_index.stop_cache_lookup.get(&edge) {
            idx
        } else {
            let idx = Count(self.state.desc_index.stop_caches.len());
            let stops_buf = match self.state.desc_index.recycled_stop_vecs.pop() {
                Some(buf) => buf,
                None => Vec::new(),
            };
            self.state.desc_index.stop_caches.push(StopPathCache {
                path: Vec::new(),
                stops: stops_buf,
            });
            self.state
                .desc_index
                .stop_cache_lookup
                .extend([(edge, idx)]);
            idx
        };
        if total.0 == 0 {
            let cache = self
                .state
                .desc_index
                .stop_caches
                .get_mut(cache_idx.0)
                .ok_or(WalkError::Library)?;
            descendant_keyed_index::rewind_scratch_vec(&mut cache.path, Count(0));
            descendant_keyed_index::rewind_scratch_vec(&mut cache.stops, Count(0));
            return Ok(StopScopeKey::TopLevel);
        }
        let lca_res = {
            let cache = self
                .state
                .desc_index
                .stop_caches
                .get(cache_idx.0)
                .ok_or(WalkError::Library)?;
            find_path_lca(&cache.path, base_ancestors, extra_ancestors, total)
        };
        self.state.desc_index.stop_resolve_steps = WorkSteps(
            self.state
                .desc_index
                .stop_resolve_steps
                .0
                .saturating_add(lca_res.steps.0),
        );
        {
            let cache = self
                .state
                .desc_index
                .stop_caches
                .get_mut(cache_idx.0)
                .ok_or(WalkError::Library)?;
            descendant_keyed_index::rewind_scratch_vec(&mut cache.path, lca_res.lca);
            while let Some(entry) = cache.stops.last() {
                if entry.depth >= lca_res.lca {
                    if cache.stops.pop().is_some() {
                        // Unwound stop beyond LCA.
                    }
                } else {
                    break;
                }
            }
        }
        for depth in lca_res.lca.0..total.0 {
            self.state.desc_index.stop_resolve_steps =
                WorkSteps(self.state.desc_index.stop_resolve_steps.0.saturating_add(1));
            let AncAt::Frame(anc) =
                descendant_keyed_euler::ancestor_at(base_ancestors, extra_ancestors, Count(depth))
            else {
                return Err(WalkError::Library);
            };
            if local::stops_contain(stops, anc.kind) == Flag::Raised {
                let facts = self.tree.node(anc.node);
                let Ok(depth_raw) = u32::try_from(depth) else {
                    return Err(WalkError::Library);
                };
                let stop_id = self.state.desc_index.intern_stop_node(
                    anc.node,
                    facts,
                    TreeDepth(depth_raw),
                )?;
                let cache = self
                    .state
                    .desc_index
                    .stop_caches
                    .get_mut(cache_idx.0)
                    .ok_or(WalkError::Library)?;
                cache.path.push(anc.node);
                cache.stops.push(StopDepthEntry {
                    depth: Count(depth),
                    stop_id,
                });
            } else {
                let cache = self
                    .state
                    .desc_index
                    .stop_caches
                    .get_mut(cache_idx.0)
                    .ok_or(WalkError::Library)?;
                cache.path.push(anc.node);
            }
        }
        let cache = self
            .state
            .desc_index
            .stop_caches
            .get(cache_idx.0)
            .ok_or(WalkError::Library)?;
        match cache.stops.last().copied() {
            Some(entry) => Ok(StopScopeKey::InsideStop(entry.stop_id)),
            None => Ok(StopScopeKey::TopLevel),
        }
    }
}
