//! Structural shard lookup, geometric upward escalation, and superseded-slot reclamation for `DescKeyCache`.

use super::super::super::types::{
    DescKeyCache, DescKeyIndex, EdgeShardList, FirstShardEntry, NO_OWNER_IDX, OwnerKey, RootNode,
    StopScopeKey,
};
use super::super::descendant_keyed_index::{
    AllocatedShard, ShardHit, ShardLookup, desc_index_from_recycled, empty_desc_index,
    release_desc_index_payload,
};
use super::euler::{
    AncAt, EntryFound, OwnerLookup, ancestor_at, lookup_owner_in_slot, span_covers,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Compute the shard-entry hit or empty outcome when `owner_node` is structurally the shard root of `dslot`.
fn resolve_root_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    dslot: usize,
) -> Result<ShardLookup, WalkError>
where
    Node: Copy,
{
    if idx_slot.build_depth != 0 {
        return Err(WalkError::Library);
    }
    if idx_slot.cands.is_empty() {
        return Ok(ShardLookup::Empty);
    }
    let root_owner = idx_slot.owners.first().copied().ok_or(WalkError::Library)?;
    let owner_abs_off = usize::try_from(root_owner.abs_off)
        .ok()
        .ok_or(WalkError::Library)?;
    Ok(ShardLookup::Hit(ShardHit {
        dslot,
        build_gen: idx_slot.build_gen,
        owner_enter: 0,
        owner_exit: idx_slot.root_exit,
        owner_region: root_owner.stop_region,
        owner_abs_off,
    }))
}

/// Compute the shard-entry hit or empty outcome for a proven strict descendant member of `dslot`.
fn resolve_descendant_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    dslot: usize,
    owner_node: Node,
    owner_facts: NodeFacts,
    owner_depth: u32,
) -> Result<(ShardLookup, u64), WalkError>
where
    Node: Copy + PartialEq,
{
    if idx_slot.build_depth != 0 {
        return Err(WalkError::Library);
    }
    let (found, steps) = lookup_owner_in_slot(idx_slot, owner_node, owner_facts, owner_depth)?;
    match found {
        OwnerLookup::Found(owner) => {
            let owner_abs_off = usize::try_from(owner.abs_off)
                .ok()
                .ok_or(WalkError::Library)?;
            Ok((
                ShardLookup::Hit(ShardHit {
                    dslot,
                    build_gen: idx_slot.build_gen,
                    owner_enter: owner.enter,
                    owner_exit: owner.exit,
                    owner_region: owner.stop_region,
                    owner_abs_off,
                }),
                steps,
            ))
        }
        OwnerLookup::Absent => Ok((ShardLookup::Empty, steps)),
    }
}

/// Matched shard registry entry distinguishing root hits from strict-ancestor hits.
enum ShardMatch {
    /// No active shard structurally covers `owner_node`.
    Miss,
    /// `owner_node` is structurally the root of active entry `entry_idx`.
    Root(u32),
    /// A strict structural ancestor of `owner_node` is the root of active entry `entry_idx`.
    Ancestor(u32),
}

/// Scoped shard directory operating on `cache` for a specific `(edge, scope)` pair.
pub(in super::super) struct ShardDirectory<'a, Node> {
    /// Target descendant key cache.
    pub(in super::super) cache: &'a mut DescKeyCache<Node>,
    /// Keyed descendant edge identity.
    pub(in super::super) edge: EdgeId,
    /// Stop-scope partition for this shard lookup or allocation.
    pub(in super::super) scope: StopScopeKey,
}

/// Find an active shard entry in `list` rooted structurally at `owner_node` or a proven strict ancestor.
fn find_covering_entry<T, Node>(
    list: &EdgeShardList<Node>,
    tree: &T,
    owner_node: Node,
    owner_facts: NodeFacts,
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    total_u32: u32,
) -> Result<(ShardMatch, u64), WalkError>
where
    T: SyntaxTreeServicePort<Node = Node>,
    Node: Copy + PartialEq,
{
    let mut steps = 0_u64;
    if list.last_hit_entry != NO_OWNER_IDX {
        steps = steps.saturating_add(1);
        let entry = list.entry_at(list.last_hit_entry)?;
        if entry.active == Flag::Raised {
            if entry.root_depth == total_u32 && entry.root_node == owner_node {
                return Ok((ShardMatch::Root(list.last_hit_entry), steps));
            }
            if entry.root_depth < total_u32 {
                let depth_usize = usize::try_from(entry.root_depth)
                    .ok()
                    .ok_or(WalkError::Library)?;
                if let AncAt::Frame(anc) = ancestor_at(base_ancestors, extra_ancestors, depth_usize)
                    && anc.node == entry.root_node
                {
                    return Ok((ShardMatch::Ancestor(list.last_hit_entry), steps));
                }
            }
        }
    }
    let self_key = OwnerKey {
        start: owner_facts.span.start,
        end: owner_facts.span.end,
        kind: owner_facts.kind,
        depth: total_u32,
    };
    let (self_found, self_steps) = list.find_active_entry(self_key, owner_node)?;
    steps = steps.saturating_add(self_steps);
    if let EntryFound::At(entry_idx) = self_found {
        return Ok((ShardMatch::Root(entry_idx), steps));
    }
    match list.first {
        FirstShardEntry::Empty => {}
        FirstShardEntry::Inline { entry, .. } => {
            if entry.active == Flag::Raised && entry.root_depth < total_u32 {
                steps = steps.saturating_add(1);
                let depth_usize = usize::try_from(entry.root_depth)
                    .ok()
                    .ok_or(WalkError::Library)?;
                if let AncAt::Frame(anc) = ancestor_at(base_ancestors, extra_ancestors, depth_usize)
                    && anc.node == entry.root_node
                {
                    return Ok((ShardMatch::Ancestor(0), steps));
                }
            }
        }
        FirstShardEntry::Spilled => {
            if list
                .depth_counts
                .first_key_value()
                .is_some_and(|(&min_d, _)| min_d < total_u32)
            {
                for (&depth_u32, _) in list.depth_counts.range(..total_u32) {
                    let depth_usize = usize::try_from(depth_u32).ok().ok_or(WalkError::Library)?;
                    let AncAt::Frame(anc) =
                        ancestor_at(base_ancestors, extra_ancestors, depth_usize)
                    else {
                        continue;
                    };
                    let anc_facts = tree.node(anc.node);
                    let anc_key = OwnerKey {
                        start: anc_facts.span.start,
                        end: anc_facts.span.end,
                        kind: anc.kind,
                        depth: depth_u32,
                    };
                    let (anc_found, anc_steps) = list.find_active_entry(anc_key, anc.node)?;
                    steps = steps.saturating_add(anc_steps);
                    if let EntryFound::At(entry_idx) = anc_found {
                        return Ok((ShardMatch::Ancestor(entry_idx), steps));
                    }
                }
            }
        }
    }
    Ok((ShardMatch::Miss, steps))
}

impl<Node> ShardDirectory<'_, Node> {
    /// Look up any existing shard whose root is structurally `owner_node` or a proven strict ancestor of `owner_node`.
    pub(in super::super) fn lookup_existing<T>(
        &mut self,
        tree: &T,
        owner_node: Node,
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<Node>],
        extra_ancestors: &[AncestorFrame<Node>],
    ) -> Result<ShardLookup, WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
        Node: Copy + PartialEq,
    {
        let Some(&edge_idx) = self.cache.slot_lookup.get(&(self.edge, self.scope)) else {
            return Ok(ShardLookup::Miss);
        };
        let total = base_ancestors.len().saturating_add(extra_ancestors.len());
        let total_u32 = u32::try_from(total).ok().ok_or(WalkError::Library)?;
        let (matched, lookup_steps) = {
            let list = self
                .cache
                .edge_lists
                .get(edge_idx)
                .ok_or(WalkError::Library)?;
            find_covering_entry(
                list,
                tree,
                owner_node,
                owner_facts,
                base_ancestors,
                extra_ancestors,
                total_u32,
            )?
        };
        self.cache.shard_register_steps =
            self.cache.shard_register_steps.saturating_add(lookup_steps);
        let (entry_idx, matched_root) = match matched {
            ShardMatch::Miss => return Ok(ShardLookup::Miss),
            ShardMatch::Root(entry_idx) => (entry_idx, true),
            ShardMatch::Ancestor(entry_idx) => (entry_idx, false),
        };
        let dslot = {
            let list = self
                .cache
                .edge_lists
                .get_mut(edge_idx)
                .ok_or(WalkError::Library)?;
            list.last_hit_entry = entry_idx;
            let slot_u32 = list.entry_at(entry_idx)?.slot_idx;
            usize::try_from(slot_u32).ok().ok_or(WalkError::Library)?
        };
        let idx_slot = self.cache.slots.get(dslot).ok_or(WalkError::Library)?;
        if matched_root {
            resolve_root_in_slot(idx_slot, dslot)
        } else {
            let (lookup, owner_steps) =
                resolve_descendant_in_slot(idx_slot, dslot, owner_node, owner_facts, total_u32)?;
            self.cache.owner_lookup_steps =
                self.cache.owner_lookup_steps.saturating_add(owner_steps);
            Ok(lookup)
        }
    }

    /// Resolve `ShardLookup` for the freshly built shard root `dslot` (empty if no candidates matched).
    pub(in super::super) fn root_lookup(
        &self,
        dslot: usize,
        build_gen: u64,
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy,
    {
        let idx_slot = self.cache.slots.get(dslot).ok_or(WalkError::Library)?;
        let Some(&root) = idx_slot.owners.first() else {
            return Ok(ShardLookup::Empty);
        };
        Ok(ShardLookup::Hit(ShardHit {
            dslot,
            build_gen,
            owner_enter: 0,
            owner_exit: idx_slot.root_exit,
            owner_region: root.stop_region,
            owner_abs_off: usize::try_from(root.abs_off)
                .ok()
                .ok_or(WalkError::Library)?,
        }))
    }

    /// Resolve `ShardLookup` for a proven descendant `owner_node` inside a freshly escalated shard `dslot`.
    pub(in super::super) fn member_lookup(
        &mut self,
        dslot: usize,
        build_gen: u64,
        owner_node: Node,
        owner_facts: NodeFacts,
        owner_depth: u32,
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy + PartialEq,
    {
        let idx_slot = self.cache.slots.get(dslot).ok_or(WalkError::Library)?;
        if idx_slot.build_gen != build_gen {
            return Err(WalkError::Library);
        }
        let (lookup, steps) =
            resolve_descendant_in_slot(idx_slot, dslot, owner_node, owner_facts, owner_depth)?;
        self.cache.owner_lookup_steps = self.cache.owner_lookup_steps.saturating_add(steps);
        Ok(lookup)
    }

    /// Compute geometric upward-escalation `(jump_levels, next_exp)` when `owner_node` expands over a prior shard.
    pub(in super::super) fn plan_escalation_jump(
        &self,
        owner_node: Node,
        owner_facts: NodeFacts,
        owner_depth: usize,
        orig_base: &[AncestorFrame<Node>],
    ) -> (usize, u8)
    where
        Node: Copy + PartialEq,
    {
        let Some(&edge_idx) = self.cache.slot_lookup.get(&(self.edge, self.scope)) else {
            return (0_usize, 0_u8);
        };
        let Some(list) = self.cache.edge_lists.get(edge_idx) else {
            return (0_usize, 0_u8);
        };
        if list.last_built_entry == NO_OWNER_IDX {
            return (0_usize, 0_u8);
        }
        let Ok(prev) = list.entry_at(list.last_built_entry) else {
            return (0_usize, 0_u8);
        };
        if prev.active == Flag::Lowered {
            return (0_usize, 0_u8);
        }
        let Ok(prev_depth) = usize::try_from(prev.root_depth) else {
            return (0_usize, 0_u8);
        };
        if prev_depth <= owner_depth {
            return (0_usize, 0_u8);
        }
        let same_orig_path = orig_base
            .get(owner_depth)
            .is_some_and(|frame| frame.node == owner_node)
            && orig_base
                .get(prev_depth)
                .is_some_and(|frame| frame.node == prev.root_node);
        let is_expanding = prev.parent_node == RootNode::Bound(owner_node)
            || same_orig_path
            || span_covers(owner_facts.span, prev.root_span) == Flag::Raised;
        if !is_expanding {
            return (0_usize, 0_u8);
        }
        let next_exp = prev.expansion_exp.saturating_add(1).min(20);
        let jump = if next_exp <= 1 {
            0_usize
        } else {
            1_usize << u32::from(next_exp - 1)
        };
        (jump, next_exp)
    }

    /// Allocate (or reuse from `free_slots`) and register a new shard in O(1) amortized.
    pub(in super::super) fn alloc_shard(
        &mut self,
        root_node: Node,
        root_facts: NodeFacts,
        root_depth: u32,
        parent_node: RootNode<Node>,
        expansion_exp: u8,
    ) -> Result<AllocatedShard, WalkError>
    where
        Node: Copy,
    {
        let edge_idx = if let Some(&idx) = self.cache.slot_lookup.get(&(self.edge, self.scope)) {
            idx
        } else {
            let idx = self.cache.edge_lists.len();
            let list = match self.cache.recycled_edge_lists.pop() {
                Some(recycled) => EdgeShardList {
                    first: FirstShardEntry::Empty,
                    entries: Vec::new(),
                    root_to_entry: recycled.root_to_entry,
                    depth_counts: recycled.depth_counts,
                    last_hit_entry: NO_OWNER_IDX,
                    last_built_entry: NO_OWNER_IDX,
                    active_count: 0,
                },
                None => EdgeShardList::empty(),
            };
            self.cache.edge_lists.push(list);
            self.cache
                .slot_lookup
                .extend([((self.edge, self.scope), idx)]);
            idx
        };
        let dslot = if let Some(reused) = self.cache.free_slots.pop() {
            reused
        } else {
            let next = self.cache.slots.len();
            let slot = match self.cache.recycled_slots.pop() {
                Some(recycled) => desc_index_from_recycled(recycled),
                None => empty_desc_index(),
            };
            self.cache.slots.push(slot);
            next
        };
        let dslot_u32 = u32::try_from(dslot).ok().ok_or(WalkError::Library)?;
        let key = OwnerKey {
            start: root_facts.span.start,
            end: root_facts.span.end,
            kind: root_facts.kind,
            depth: root_depth,
        };
        let list = self
            .cache
            .edge_lists
            .get_mut(edge_idx)
            .ok_or(WalkError::Library)?;
        let entry_idx = list.register_entry(
            key,
            root_node,
            root_facts.span,
            parent_node,
            dslot_u32,
            expansion_exp,
        )?;
        if entry_idx == NO_OWNER_IDX {
            return Err(WalkError::Library);
        }
        self.cache.shard_register_steps = self.cache.shard_register_steps.saturating_add(1);
        Ok(AllocatedShard { dslot, edge_idx })
    }
}

/// Scoped reclaimer checking and releasing superseded unpinned shards in `edge_lists[edge_idx]`.
pub(in super::super) struct EdgeShardReclaimer<'a, Node> {
    /// Target descendant key cache.
    pub(in super::super) cache: &'a mut DescKeyCache<Node>,
    /// Index into `cache.edge_lists`.
    pub(in super::super) edge_idx: usize,
}

impl<Node> EdgeShardReclaimer<'_, Node> {
    /// Return `Flag::Raised` when `edge_lists[edge_idx]` holds more than one active shard.
    #[inline]
    pub(in super::super) fn has_other_active_shards(&self) -> Flag {
        if self
            .cache
            .edge_lists
            .get(self.edge_idx)
            .is_some_and(|list| list.active_count > 1)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Reclaim any active unpinned shard structurally rooted at `(node, facts, depth)` inside `edge_lists[edge_idx]`.
    pub(in super::super) fn reclaim_superseded_node(
        &mut self,
        cur_dslot: usize,
        node: Node,
        facts: NodeFacts,
        depth: u32,
    ) -> Result<(), WalkError>
    where
        Node: Copy + PartialEq,
    {
        let key = OwnerKey {
            start: facts.span.start,
            end: facts.span.end,
            kind: facts.kind,
            depth,
        };
        let (found, steps) = {
            let list = self
                .cache
                .edge_lists
                .get(self.edge_idx)
                .ok_or(WalkError::Library)?;
            list.find_active_entry(key, node)?
        };
        self.cache.shard_register_steps = self.cache.shard_register_steps.saturating_add(steps);
        let EntryFound::At(old_entry_idx) = found else {
            return Ok(());
        };
        let old_slot = {
            let list = self
                .cache
                .edge_lists
                .get(self.edge_idx)
                .ok_or(WalkError::Library)?;
            let slot_u32 = list.entry_at(old_entry_idx)?.slot_idx;
            usize::try_from(slot_u32).ok().ok_or(WalkError::Library)?
        };
        if old_slot == cur_dslot {
            return Ok(());
        }
        let is_unpinned = self
            .cache
            .slots
            .get(old_slot)
            .ok_or(WalkError::Library)?
            .build_depth
            == 0;
        if !is_unpinned {
            return Ok(());
        }
        let list = self
            .cache
            .edge_lists
            .get_mut(self.edge_idx)
            .ok_or(WalkError::Library)?;
        let deactivated_slot = list.deactivate_entry(old_entry_idx)?;
        if usize::try_from(deactivated_slot).ok() != Some(old_slot) {
            return Err(WalkError::Library);
        }
        let slot = self
            .cache
            .slots
            .get_mut(old_slot)
            .ok_or(WalkError::Library)?;
        release_desc_index_payload(slot);
        self.cache.free_slots.push(old_slot);
        Ok(())
    }
}
