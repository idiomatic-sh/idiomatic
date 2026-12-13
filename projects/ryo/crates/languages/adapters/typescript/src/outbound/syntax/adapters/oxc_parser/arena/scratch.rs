//! Oxc allocator and retained buffer lifecycle between phases and files.

use super::super::constants::{
    ALLOCATOR_RETAIN_BYTES, ARENA_RETAIN_ITEMS, ARENA_RETAIN_TEXT_BYTES,
};
use super::super::types::OxcWalkScratch;
use oxc_allocator::Allocator;
use ryo_language::Count;

/// Shrinks an already-cleared `Vec` back to `cap` when its capacity exceeds `cap`.
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl ryo_language::WalkScratch for OxcWalkScratch {
    fn reset_after_file(&mut self) {
        if self.allocator.capacity() > ALLOCATOR_RETAIN_BYTES {
            self.allocator = Allocator::default();
        } else {
            self.allocator.reset();
        }
        self.clear_and_shrink_leaf_scratch();
        self.clear_and_shrink_lazy_scratch();
    }
}

/// Recycle parser memory and staging buffers at each phase boundary.
///
/// These operations belong to the storage owned by `OxcWalkScratch`. Only that
/// scratch type knows the allocator and the retained buffers that must be reset
/// together. The enclosing syntax adapter selects this storage via `SyntaxOutboundPort::Scratch`.
pub(in super::super) trait ArenaScratch {
    /// Takes the reusable `Allocator` out of `scratch` for a fresh parse.
    fn take_allocator(&mut self) -> Allocator;
    /// Returns `allocator` to `scratch` if within `ALLOCATOR_RETAIN_BYTES`, otherwise drops it.
    fn return_allocator(&mut self, allocator: Allocator);
    /// Clears and shrinks temporary leaf/decoded staging scratch right after `attach_leaves`.
    fn clear_and_shrink_leaf_scratch(&mut self);
    /// Clears and shrinks `FlatArena` scratch right after `out.tree(...)` completes.
    fn clear_and_shrink_arena_scratch(&mut self);
    /// Clears and shrinks `sorted_idents` after lazy semantic identifier lookup finishes.
    fn clear_and_shrink_sorted_idents(&mut self);
    /// Clears and shrinks lazy-pass scratch buffers after a lazy pass or file visit finishes.
    fn clear_and_shrink_lazy_scratch(&mut self);
}

impl ArenaScratch for OxcWalkScratch {
    /// Takes the reusable `Allocator` out of `scratch` for a fresh parse.
    fn take_allocator(&mut self) -> Allocator {
        std::mem::take(&mut self.allocator)
    }

    /// Returns `allocator` to `scratch` if within `ALLOCATOR_RETAIN_BYTES`, otherwise drops it.
    fn return_allocator(&mut self, mut allocator: Allocator) {
        if allocator.capacity() <= ALLOCATOR_RETAIN_BYTES {
            allocator.reset();
            self.allocator = allocator;
        }
    }

    /// Clears and shrinks temporary leaf/decoded staging scratch right after `attach_leaves`.
    fn clear_and_shrink_leaf_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.decoded.clear();
        shrink_vec(&mut self.decoded, items_cap);
        self.raw_leaves.clear();
        shrink_vec(&mut self.raw_leaves, items_cap);
    }

    /// Clears and shrinks `FlatArena` scratch right after `out.tree(...)` completes.
    fn clear_and_shrink_arena_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.arena.nodes.clear();
        shrink_vec(&mut self.arena.nodes, items_cap);
        self.arena.leaves.clear();
        shrink_vec(&mut self.arena.leaves, items_cap);
        self.arena.properties.clear();
        shrink_vec(&mut self.arena.properties, items_cap);
        self.arena.text_pool.0.clear();
        if self.arena.text_pool.0.capacity() > ARENA_RETAIN_TEXT_BYTES {
            self.arena.text_pool.0.shrink_to(ARENA_RETAIN_TEXT_BYTES);
        }
        self.arena.decoded_ranges.clear();
        shrink_vec(&mut self.arena.decoded_ranges, items_cap);
        self.arena.node_ids.clear();
        shrink_vec(&mut self.arena.node_ids, items_cap);
    }

    /// Clears and shrinks `sorted_idents` after lazy semantic identifier lookup finishes.
    fn clear_and_shrink_sorted_idents(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.sorted_idents.clear();
        shrink_vec(&mut self.sorted_idents, items_cap);
    }

    /// Clears and shrinks lazy-pass scratch buffers after a lazy pass or file visit finishes.
    fn clear_and_shrink_lazy_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.clear_and_shrink_arena_scratch();
        self.clear_and_shrink_sorted_idents();
        self.flow_open.clear();
        shrink_vec(&mut self.flow_open, items_cap);
        self.flow_sibling.clear();
        shrink_vec(&mut self.flow_sibling, items_cap);
        self.flow_draft.cfg_steps.clear();
        shrink_vec(&mut self.flow_draft.cfg_steps, items_cap);
        self.flow_draft.node_blocks.clear();
        shrink_vec(&mut self.flow_draft.node_blocks, items_cap);
        self.flow_draft.references.clear();
        shrink_vec(&mut self.flow_draft.references, items_cap);
        self.flow_draft.redeclarations.clear();
        shrink_vec(&mut self.flow_draft.redeclarations, items_cap);
        self.flow_positions.0.clear();
        shrink_vec(&mut self.flow_positions.0, items_cap);
    }
}
