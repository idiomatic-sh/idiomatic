//! Structural shard lookup, geometric upward escalation, and superseded-slot reclamation for `DescKeyCache`.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    BuildDepth, BuildGen, EdgeScopeKey, ExpansionExp, FirstShardEntry, NO_OWNER_IDX, OwnerIdx,
    OwnerKey, PreorderPos, RootNode, ShardCount, ShardSlotIdx, StopScopeKey, TreeDepth, WorkSteps,
};
use super::super::types::{DescKeyCache, DescKeyIndex, EdgeShardList};
use super::{
    AllocatedShard, AncAt, EntryFound, EscalationPlan, MatcherSessionService, OwnerLookup,
    ShardHit, ShardLookup, ShardLookupSteps, ShardMatch, ShardMatchSteps, descendant_keyed_euler,
    descendant_keyed_index,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Compute the shard-entry hit or empty outcome when `owner_node` is structurally the shard root of `dslot`.
fn resolve_root_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    dslot: Count,
) -> Result<ShardLookup, WalkError>
where
    Node: Copy,
{
    if idx_slot.build_depth != BuildDepth(0) {
        return Err(WalkError::Library);
    }
    if idx_slot.cands.is_empty() {
        return Ok(ShardLookup::Empty);
    }
    let root_owner = idx_slot.owners.first().copied().ok_or(WalkError::Library)?;
    let Ok(owner_abs_off) = usize::try_from(root_owner.abs_off.0) else {
        return Err(WalkError::Library);
    };
    Ok(ShardLookup::Hit(ShardHit {
        dslot,
        build_gen: idx_slot.build_gen,
        owner_enter: PreorderPos(0),
        owner_exit: idx_slot.root_exit,
        owner_region: root_owner.stop_region,
        owner_abs_off: Count(owner_abs_off),
    }))
}

/// Compute the shard-entry hit or empty outcome for a proven strict descendant member of `dslot`.
fn resolve_descendant_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    dslot: Count,
    owner_node: Node,
    owner_facts: NodeFacts,
    owner_depth: TreeDepth,
) -> Result<ShardLookupSteps, WalkError>
where
    Node: Copy + PartialEq,
{
    if idx_slot.build_depth != BuildDepth(0) {
        return Err(WalkError::Library);
    }
    let res = descendant_keyed_euler::lookup_owner_in_slot(
        idx_slot,
        owner_node,
        owner_facts,
        owner_depth,
    )?;
    match res.found {
        OwnerLookup::Found(owner) => {
            let Ok(owner_abs_off) = usize::try_from(owner.abs_off.0) else {
                return Err(WalkError::Library);
            };
            Ok(ShardLookupSteps {
                lookup: ShardLookup::Hit(ShardHit {
                    dslot,
                    build_gen: idx_slot.build_gen,
                    owner_enter: owner.enter,
                    owner_exit: owner.exit,
                    owner_region: owner.stop_region,
                    owner_abs_off: Count(owner_abs_off),
                }),
                steps: res.steps,
            })
        }
        OwnerLookup::Absent => Ok(ShardLookupSteps {
            lookup: ShardLookup::Empty,
            steps: res.steps,
        }),
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Find an active shard entry in `edge_lists[edge_idx]` rooted at `owner_node` or a strict ancestor.
    fn find_covering_entry(
        &self,
        edge_idx: Count,
        owner_node: T::Node,
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<T::Node>],
        extra_ancestors: &[AncestorFrame<T::Node>],
        total_depth: TreeDepth,
    ) -> Result<ShardMatchSteps, WalkError> {
        let list = self
            .state
            .desc_index
            .edge_lists
            .get(edge_idx.0)
            .ok_or(WalkError::Library)?;
        let mut steps = 0_u64;
        if list.last_hit_entry != NO_OWNER_IDX {
            steps = steps.saturating_add(1);
            let entry = list.entry_at(list.last_hit_entry)?;
            if entry.active == Flag::Raised {
                if entry.root_depth == total_depth && entry.root_node == owner_node {
                    return Ok(ShardMatchSteps {
                        matched: ShardMatch::Root(list.last_hit_entry),
                        steps: WorkSteps(steps),
                    });
                }
                if entry.root_depth < total_depth {
                    let Ok(depth_usize) = usize::try_from(entry.root_depth.0) else {
                        return Err(WalkError::Library);
                    };
                    if let AncAt::Frame(anc) = descendant_keyed_euler::ancestor_at(
                        base_ancestors,
                        extra_ancestors,
                        Count(depth_usize),
                    ) && anc.node == entry.root_node
                    {
                        return Ok(ShardMatchSteps {
                            matched: ShardMatch::Ancestor(list.last_hit_entry),
                            steps: WorkSteps(steps),
                        });
                    }
                }
            }
        }
        let self_key = OwnerKey {
            start: owner_facts.span.start,
            end: owner_facts.span.end,
            kind: owner_facts.kind,
            depth: total_depth,
        };
        let self_found = list.find_active_entry(self_key, owner_node)?;
        steps = steps.saturating_add(self_found.steps.0);
        if let EntryFound::At(entry_idx) = self_found.found {
            return Ok(ShardMatchSteps {
                matched: ShardMatch::Root(entry_idx),
                steps: WorkSteps(steps),
            });
        }
        match list.first {
            FirstShardEntry::Empty => {}
            FirstShardEntry::Inline { entry, .. } => {
                if entry.active == Flag::Raised && entry.root_depth < total_depth {
                    steps = steps.saturating_add(1);
                    let Ok(depth_usize) = usize::try_from(entry.root_depth.0) else {
                        return Err(WalkError::Library);
                    };
                    if let AncAt::Frame(anc) = descendant_keyed_euler::ancestor_at(
                        base_ancestors,
                        extra_ancestors,
                        Count(depth_usize),
                    ) && anc.node == entry.root_node
                    {
                        return Ok(ShardMatchSteps {
                            matched: ShardMatch::Ancestor(OwnerIdx(0)),
                            steps: WorkSteps(steps),
                        });
                    }
                }
            }
            FirstShardEntry::Spilled => {
                if list
                    .depth_counts
                    .first_key_value()
                    .is_some_and(|(&min_d, _)| min_d < total_depth)
                {
                    for (&depth, _) in list.depth_counts.range(..total_depth) {
                        let Ok(depth_usize) = usize::try_from(depth.0) else {
                            return Err(WalkError::Library);
                        };
                        let AncAt::Frame(anc) = descendant_keyed_euler::ancestor_at(
                            base_ancestors,
                            extra_ancestors,
                            Count(depth_usize),
                        ) else {
                            continue;
                        };
                        let anc_facts = self.tree.node(anc.node);
                        let anc_key = OwnerKey {
                            start: anc_facts.span.start,
                            end: anc_facts.span.end,
                            kind: anc.kind,
                            depth,
                        };
                        let anc_found = list.find_active_entry(anc_key, anc.node)?;
                        steps = steps.saturating_add(anc_found.steps.0);
                        if let EntryFound::At(entry_idx) = anc_found.found {
                            return Ok(ShardMatchSteps {
                                matched: ShardMatch::Ancestor(entry_idx),
                                steps: WorkSteps(steps),
                            });
                        }
                    }
                }
            }
        }
        Ok(ShardMatchSteps {
            matched: ShardMatch::Miss,
            steps: WorkSteps(steps),
        })
    }

    /// Look up any existing shard whose root is structurally `owner_node` or a strict ancestor.
    pub(super) fn lookup_existing_desc_shard(
        &mut self,
        edge: EdgeId,
        scope: StopScopeKey,
        owner_node: T::Node,
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<T::Node>],
        extra_ancestors: &[AncestorFrame<T::Node>],
    ) -> Result<ShardLookup, WalkError> {
        let Some(&edge_idx) = self
            .state
            .desc_index
            .slot_lookup
            .get(&EdgeScopeKey { edge, scope })
        else {
            return Ok(ShardLookup::Miss);
        };
        let total = base_ancestors.len().saturating_add(extra_ancestors.len());
        let Ok(total_raw) = u32::try_from(total) else {
            return Err(WalkError::Library);
        };
        let total_depth = TreeDepth(total_raw);
        let found = self.find_covering_entry(
            edge_idx,
            owner_node,
            owner_facts,
            base_ancestors,
            extra_ancestors,
            total_depth,
        )?;
        self.state.desc_index.shard_register_steps = WorkSteps(
            self.state
                .desc_index
                .shard_register_steps
                .0
                .saturating_add(found.steps.0),
        );
        let (entry_idx, matched_root) = match found.matched {
            ShardMatch::Miss => return Ok(ShardLookup::Miss),
            ShardMatch::Root(entry_idx) => (entry_idx, Flag::Raised),
            ShardMatch::Ancestor(entry_idx) => (entry_idx, Flag::Lowered),
        };
        let dslot = {
            let list = self
                .state
                .desc_index
                .edge_lists
                .get_mut(edge_idx.0)
                .ok_or(WalkError::Library)?;
            list.last_hit_entry = entry_idx;
            let slot_idx = list.entry_at(entry_idx)?.slot_idx;
            let Ok(slot_usize) = usize::try_from(slot_idx.0) else {
                return Err(WalkError::Library);
            };
            Count(slot_usize)
        };
        let idx_slot = self
            .state
            .desc_index
            .slots
            .get(dslot.0)
            .ok_or(WalkError::Library)?;
        if matched_root == Flag::Raised {
            resolve_root_in_slot(idx_slot, dslot)
        } else {
            let res =
                resolve_descendant_in_slot(idx_slot, dslot, owner_node, owner_facts, total_depth)?;
            self.state.desc_index.owner_lookup_steps = WorkSteps(
                self.state
                    .desc_index
                    .owner_lookup_steps
                    .0
                    .saturating_add(res.steps.0),
            );
            Ok(res.lookup)
        }
    }
}

impl<Node> DescKeyCache<Node> {
    /// Resolve `ShardLookup` for the freshly built shard root `dslot` (empty if no candidates matched).
    pub(super) fn root_shard_lookup(
        &self,
        dslot: Count,
        build_gen: BuildGen,
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy,
    {
        let idx_slot = self.slots.get(dslot.0).ok_or(WalkError::Library)?;
        let Some(&root) = idx_slot.owners.first() else {
            return Ok(ShardLookup::Empty);
        };
        let Ok(owner_abs_off) = usize::try_from(root.abs_off.0) else {
            return Err(WalkError::Library);
        };
        Ok(ShardLookup::Hit(ShardHit {
            dslot,
            build_gen,
            owner_enter: PreorderPos(0),
            owner_exit: idx_slot.root_exit,
            owner_region: root.stop_region,
            owner_abs_off: Count(owner_abs_off),
        }))
    }

    /// Resolve `ShardLookup` for a proven descendant `owner_node` inside a freshly escalated shard `dslot`.
    pub(super) fn member_shard_lookup(
        &mut self,
        dslot: Count,
        build_gen: BuildGen,
        owner_node: Node,
        owner_facts: NodeFacts,
        owner_depth: TreeDepth,
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy + PartialEq,
    {
        let idx_slot = self.slots.get(dslot.0).ok_or(WalkError::Library)?;
        if idx_slot.build_gen != build_gen {
            return Err(WalkError::Library);
        }
        let res =
            resolve_descendant_in_slot(idx_slot, dslot, owner_node, owner_facts, owner_depth)?;
        self.owner_lookup_steps = WorkSteps(self.owner_lookup_steps.0.saturating_add(res.steps.0));
        Ok(res.lookup)
    }

    /// Compute geometric upward-escalation jump plan when `owner_node` expands over a prior shard.
    pub(super) fn plan_escalation_jump(
        &self,
        edge: EdgeId,
        scope: StopScopeKey,
        owner_node: Node,
        owner_facts: NodeFacts,
        owner_depth: Count,
        orig_base: &[AncestorFrame<Node>],
    ) -> EscalationPlan
    where
        Node: Copy + PartialEq,
    {
        let none = EscalationPlan {
            desired_jump: Count(0),
            expansion_exp: ExpansionExp(0),
        };
        let Some(&edge_idx) = self.slot_lookup.get(&EdgeScopeKey { edge, scope }) else {
            return none;
        };
        let Some(list) = self.edge_lists.get(edge_idx.0) else {
            return none;
        };
        if list.last_built_entry == NO_OWNER_IDX {
            return none;
        }
        let Ok(prev) = list.entry_at(list.last_built_entry) else {
            return none;
        };
        if prev.active == Flag::Lowered {
            return none;
        }
        let Ok(prev_depth) = usize::try_from(prev.root_depth.0) else {
            return none;
        };
        if prev_depth <= owner_depth.0 {
            return none;
        }
        let same_orig_path = orig_base
            .get(owner_depth.0)
            .is_some_and(|frame| frame.node == owner_node)
            && orig_base
                .get(prev_depth)
                .is_some_and(|frame| frame.node == prev.root_node);
        let is_expanding = prev.parent_node == RootNode::Bound(owner_node)
            || same_orig_path
            || descendant_keyed_euler::span_covers(owner_facts.span, prev.root_span)
                == Flag::Raised;
        if !is_expanding {
            return none;
        }
        let next_exp = prev.expansion_exp.0.saturating_add(1).min(20);
        let jump = if next_exp <= 1 {
            0_usize
        } else {
            1_usize << u32::from(next_exp - 1)
        };
        EscalationPlan {
            desired_jump: Count(jump),
            expansion_exp: ExpansionExp(next_exp),
        }
    }

    /// Allocate (or reuse from `free_slots`) and register a new shard in O(1) amortized.
    pub(super) fn alloc_shard(
        &mut self,
        edge: EdgeId,
        scope: StopScopeKey,
        root_node: Node,
        root_facts: NodeFacts,
        root_depth: TreeDepth,
        parent_node: RootNode<Node>,
        expansion_exp: ExpansionExp,
    ) -> Result<AllocatedShard, WalkError>
    where
        Node: Copy,
    {
        let edge_key = EdgeScopeKey { edge, scope };
        let edge_idx = if let Some(&idx) = self.slot_lookup.get(&edge_key) {
            idx
        } else {
            let idx = Count(self.edge_lists.len());
            let list = match self.recycled_edge_lists.pop() {
                Some(recycled) => EdgeShardList {
                    first: FirstShardEntry::Empty,
                    entries: Vec::new(),
                    root_to_entry: recycled.root_to_entry,
                    depth_counts: recycled.depth_counts,
                    last_hit_entry: NO_OWNER_IDX,
                    last_built_entry: NO_OWNER_IDX,
                    active_count: ShardCount(0),
                },
                None => descendant_keyed_euler::empty_edge_shard_list(),
            };
            self.edge_lists.push(list);
            self.slot_lookup.extend([(edge_key, idx)]);
            idx
        };
        let dslot = if let Some(reused) = self.free_slots.pop() {
            reused
        } else {
            let next = Count(self.slots.len());
            let slot = match self.recycled_slots.pop() {
                Some(recycled) => descendant_keyed_index::desc_index_from_recycled(recycled),
                None => descendant_keyed_index::empty_desc_index(),
            };
            self.slots.push(slot);
            next
        };
        let Ok(dslot_raw) = u32::try_from(dslot.0) else {
            return Err(WalkError::Library);
        };
        let key = OwnerKey {
            start: root_facts.span.start,
            end: root_facts.span.end,
            kind: root_facts.kind,
            depth: root_depth,
        };
        let list = self
            .edge_lists
            .get_mut(edge_idx.0)
            .ok_or(WalkError::Library)?;
        let entry_idx = list.register_entry(
            key,
            root_node,
            root_facts.span,
            parent_node,
            ShardSlotIdx(dslot_raw),
            expansion_exp,
        )?;
        if entry_idx == NO_OWNER_IDX {
            return Err(WalkError::Library);
        }
        self.shard_register_steps = WorkSteps(self.shard_register_steps.0.saturating_add(1));
        Ok(AllocatedShard { dslot, edge_idx })
    }

    /// Return `Flag::Raised` when `edge_lists[edge_idx]` holds more than one active shard.
    #[inline]
    pub(super) fn has_other_active_shards(&self, edge_idx: Count) -> Flag {
        if self
            .edge_lists
            .get(edge_idx.0)
            .is_some_and(|list| list.active_count.0 > 1)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Reclaim any active unpinned shard structurally rooted at `(node, facts, depth)` inside `edge_lists[edge_idx]`.
    pub(super) fn reclaim_superseded_node(
        &mut self,
        edge_idx: Count,
        cur_dslot: Count,
        node: Node,
        facts: NodeFacts,
        depth: TreeDepth,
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
        let found = {
            let list = self.edge_lists.get(edge_idx.0).ok_or(WalkError::Library)?;
            list.find_active_entry(key, node)?
        };
        self.shard_register_steps =
            WorkSteps(self.shard_register_steps.0.saturating_add(found.steps.0));
        let EntryFound::At(old_entry_idx) = found.found else {
            return Ok(());
        };
        let old_slot = {
            let list = self.edge_lists.get(edge_idx.0).ok_or(WalkError::Library)?;
            let slot_idx = list.entry_at(old_entry_idx)?.slot_idx;
            let Ok(slot_usize) = usize::try_from(slot_idx.0) else {
                return Err(WalkError::Library);
            };
            Count(slot_usize)
        };
        if old_slot == cur_dslot {
            return Ok(());
        }
        let is_unpinned = self
            .slots
            .get(old_slot.0)
            .ok_or(WalkError::Library)?
            .build_depth
            == BuildDepth(0);
        if !is_unpinned {
            return Ok(());
        }
        let list = self
            .edge_lists
            .get_mut(edge_idx.0)
            .ok_or(WalkError::Library)?;
        let deactivated_slot = list.deactivate_entry(old_entry_idx)?;
        let Ok(deact_usize) = usize::try_from(deactivated_slot.0) else {
            return Err(WalkError::Library);
        };
        if deact_usize != old_slot.0 {
            return Err(WalkError::Library);
        }
        let slot = self.slots.get_mut(old_slot.0).ok_or(WalkError::Library)?;
        descendant_keyed_index::release_desc_index_payload(slot);
        self.free_slots.push(old_slot);
        Ok(())
    }
}
