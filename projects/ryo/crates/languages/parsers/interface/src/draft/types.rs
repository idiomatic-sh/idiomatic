//! Pure data definitions for the compact linked draft AST arena and iterative flattener frames.

use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::OpenNodeHandle;

/// Transparent `u32` slot or sentinel link inside [`DraftTreeArena`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DraftLink(pub(super) u32);

impl From<u32> for DraftLink {
    #[inline]
    fn from(raw: u32) -> Self {
        Self(raw)
    }
}

impl From<DraftLink> for u32 {
    #[inline]
    fn from(link: DraftLink) -> Self {
        link.0
    }
}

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
pub struct ArenaDraftNode<K, F, M = ()> {
    /// Inclusive UTF-8 start byte offset in source text.
    pub(super) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset in source text.
    pub(super) end: SourceOffset,
    /// First direct child index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`].
    pub(super) first_child: DraftLink,
    /// Last direct child index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`] (O(1) append).
    pub(super) last_child: DraftLink,
    /// Next direct sibling index in the owning [`DraftTreeArena`], or [`crate::NO_NODE`].
    pub(super) next_sibling: DraftLink,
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
    size_of::<ArenaDraftNode<u8, u8, ()>>() == 24_usize,
    "ArenaDraftNode<u8, u8, ()> must stay 24 bytes"
);
const _: () = assert!(
    size_of::<ArenaDraftNode<u8, u8, u8>>() == 24_usize,
    "ArenaDraftNode<u8, u8, u8> must stay 24 bytes"
);

/// Preorder emission event yielded by [`DraftTreeArena::step_flatten`].
#[derive(Clone, Copy, Debug)]
pub struct DraftEmitted<K, F, M = ()> {
    /// Preorder index assigned to this node inside [`crate::FlatTreeBuilder`].
    pub flat_index: NodeIndex,
    /// Preorder index assigned to this node's enclosing parent (`NodeIndex::ROOT` for root).
    pub parent_index: NodeIndex,
    /// Original arena index of this node inside [`DraftTreeArena`].
    pub draft_index: NodeIndex,
    /// Emitted draft node record copied by value.
    pub node: ArenaDraftNode<K, F, M>,
}

/// One step produced by [`DraftTreeArena::step_flatten`].
#[derive(Clone, Copy, Debug)]
pub enum DraftFlattenStep<K, F, M = ()> {
    /// One node emitted in exact preorder.
    Emitted(DraftEmitted<K, F, M>),
    /// Flattening completed; all open branch frames have been closed.
    Done,
}

/// Active open branch frame used while iteratively flattening a [`DraftTreeArena`] into [`crate::FlatTreeBuilder`].
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftFlattenFrame {
    /// Open handle inside `FlatTreeBuilder`.
    pub(super) handle: OpenNodeHandle,
    /// Exclusive UTF-8 end byte offset of this branch node.
    pub(super) end: SourceOffset,
    /// Next direct draft child index to visit (`NO_NODE` when all children are emitted).
    pub(super) next_child: DraftLink,
}

const _: () = assert!(
    size_of::<DraftFlattenFrame>() == size_of::<[u32; 3]>(),
    "DraftFlattenFrame must stay 12 bytes"
);

/// Explicit iterative frame used by [`DraftTreeArena::propagate_spans`] for bottom-up span widening.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftSpanFrame {
    /// Draft index of the active branch node.
    pub(super) idx: DraftLink,
    /// Next direct draft child index to visit (`NO_NODE` when all children are processed).
    pub(super) next_child: DraftLink,
    /// Running minimum inclusive start byte offset across this node and its descendants.
    pub(super) min_start: SourceOffset,
    /// Running maximum exclusive end byte offset across this node and its descendants.
    pub(super) max_end: SourceOffset,
}

const _: () = assert!(
    size_of::<DraftSpanFrame>() == size_of::<[u32; 4]>(),
    "DraftSpanFrame must stay 16 bytes"
);

/// Reusable O(1)-stack linked draft AST arena with checked cycle prevention, optional bottom-up
/// span propagation, bounded scratch release, and direct flattening into [`crate::FlatTreeBuilder`].
#[derive(Debug)]
pub struct DraftTreeArena<K, F, M = ()> {
    /// Contiguous draft node storage indexed by [`NodeIndex`].
    pub(super) nodes: Vec<ArenaDraftNode<K, F, M>>,
    /// Reusable explicit iterative preorder flattener stack.
    pub(super) flatten_stack: Vec<DraftFlattenFrame>,
    /// Reusable explicit iterative bottom-up span propagation stack (zero allocation if unused).
    pub(super) span_stack: Vec<DraftSpanFrame>,
    /// Pending root link queued by [`DraftTreeArena::begin_flatten`] (`NO_NODE` when idle).
    pub(super) pending_root: DraftLink,
}
