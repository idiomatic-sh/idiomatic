//! Pure data definitions for the compact linked draft AST arena and iterative flattener frames.

use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::OpenNodeHandle;

/// Checked attachment state preventing duplicate-parent links and cycles in [`DraftTreeArena`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DraftAttachState {
    /// Node has not been linked under any parent node.
    Detached,
    /// Node is already linked as a child of a parent node.
    Attached,
}

/// Compact 24-byte-friendly linked draft AST node (`size_of == 24` when `K`, `F` are 1 byte and `M` is `<= 1` byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraftNode<K, F, M = ()> {
    /// Inclusive UTF-8 start byte offset in source text.
    pub(super) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset in source text.
    pub(super) end: SourceOffset,
    /// First direct child index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`].
    pub(super) first_child: u32,
    /// Last direct child index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`] (O(1) append).
    pub(super) last_child: u32,
    /// Next direct sibling index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`].
    pub(super) next_sibling: u32,
    /// Language-specific AST production kind.
    pub(super) kind: K,
    /// Incoming structural field role from the enclosing parent production.
    pub(super) field: F,
    /// Checked child-attachment state preventing duplicate-link cycles.
    pub(super) attached: DraftAttachState,
    /// Language-specific per-node draft metadata (`()` when unused).
    pub(super) meta: M,
}

const _: () = assert!(
    size_of::<DraftNode<u8, u8, ()>>() == 24_usize,
    "DraftNode<u8, u8, ()> must stay 24 bytes"
);
const _: () = assert!(
    size_of::<DraftNode<u8, u8, u8>>() == 24_usize,
    "DraftNode<u8, u8, u8> must stay 24 bytes"
);

/// Preorder emission event passed to [`DraftTreeArena::flatten_into_with`] callbacks.
#[derive(Clone, Copy, Debug)]
pub struct DraftEmitted<'a, K, F, M = ()> {
    /// Preorder index assigned to this node inside [`crate::FlatTreeBuilder`].
    pub flat_index: NodeIndex,
    /// Preorder index assigned to this node's enclosing parent (`NodeIndex::ROOT` for root).
    pub parent_index: NodeIndex,
    /// Original arena index of this node inside [`DraftTreeArena`].
    pub draft_index: NodeIndex,
    /// Borrowed draft node record.
    pub node: &'a DraftNode<K, F, M>,
}

/// Active open branch frame used while iteratively flattening a [`DraftTreeArena`] into [`crate::FlatTreeBuilder`].
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftFlattenFrame {
    /// Open handle inside `FlatTreeBuilder`.
    pub(super) handle: OpenNodeHandle,
    /// Exclusive UTF-8 end byte offset of this branch node.
    pub(super) end: SourceOffset,
    /// Next direct draft child index to visit (`NO_NODE` when all children are emitted).
    pub(super) next_child: u32,
}

/// Explicit iterative frame used by [`DraftTreeArena::propagate_spans`] for bottom-up span widening.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftSpanFrame {
    /// Draft index of the active branch node.
    pub(super) idx: u32,
    /// Next direct draft child index to visit (`NO_NODE` when all children are processed).
    pub(super) next_child: u32,
    /// Running minimum inclusive start byte offset across this node and its descendants.
    pub(super) min_start: SourceOffset,
    /// Running maximum exclusive end byte offset across this node and its descendants.
    pub(super) max_end: SourceOffset,
}

/// Reusable O(1)-stack linked draft AST arena with checked cycle prevention, optional bottom-up
/// span propagation, bounded scratch release, and direct flattening into [`crate::FlatTreeBuilder`].
#[derive(Debug)]
pub struct DraftTreeArena<K, F, M = ()> {
    /// Contiguous draft node storage indexed by [`NodeIndex`].
    pub(super) nodes: Vec<DraftNode<K, F, M>>,
    /// Reusable explicit iterative preorder flattener stack.
    pub(super) flatten_stack: Vec<DraftFlattenFrame>,
    /// Reusable explicit iterative bottom-up span propagation stack (zero allocation if unused).
    pub(super) span_stack: Vec<DraftSpanFrame>,
}
