//! Choice points in the depth-first decision DAG traversal.

use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::schema::DedupGen;

/// Position on the dispatch path. The next free position marks a saved prefix.
#[derive(Clone, Copy)]
pub(super) struct TrailIndex(pub(super) u8);

/// A depth-first branch either reuses a live register or appends a sibling
/// when it becomes active. Node facts belong to the trail alone.
#[derive(Clone, Copy)]
pub(super) enum BranchTarget<Node> {
    /// Reuse an existing register or one populated by the preceding sibling.
    Register(TrailIndex),
    /// Append the next child of a multi-valued field.
    Child(Node),
}

/// Deferred trie branch frame stored on the explicit traversal stack.
#[derive(Clone, Copy)]
pub(super) struct TrieFrame<Node> {
    /// Target trie node identifier.
    pub(super) id: TrieId,
    /// Deduplication generation for non-capturing clauses inherited by this branch.
    pub(super) dedup_gen: DedupGen,
    /// Deduplication generation for capturing/streaming clauses inherited by this branch.
    pub(super) non_cap_dedup_gen: DedupGen,
    /// `DagTrail` watermark to restore when popping this frame.
    pub(super) mark: TrailIndex,
    /// Register to select after rewinding to the saved watermark.
    pub(super) target: BranchTarget<Node>,
}
