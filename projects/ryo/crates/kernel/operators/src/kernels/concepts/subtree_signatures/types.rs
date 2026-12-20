//! Nominal signature words, member tables and class maps for subtree classification.
use rustc_hash::FxHashMap;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::CellWord;

/// Assigned structural class or unresolved status for a subtree node or signature word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeClass {
    /// Node or child class is missing (unknown node, cycle, or incomplete subtree).
    Unresolved,
    /// Complete structural class or label word.
    Assigned(CellWord),
}

/// Lazy signature word stream for a reachable subtree member.
pub(crate) enum SignatureStream<I> {
    /// Member has no signature (for example, an unknown node).
    Incomplete,
    /// Member produces a complete or partially resolved signature word stream.
    Ready(I),
}

/// Mapping from reachable node identifiers to their resolved or unresolved classes.
#[repr(transparent)]
#[derive(Debug, Default)]
pub(crate) struct NodeClasses(pub(crate) FxHashMap<NodeId, NodeClass>);

impl core::ops::Deref for NodeClasses {
    type Target = FxHashMap<NodeId, NodeClass>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for NodeClasses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<NodeId, NodeClass>> for NodeClasses {
    fn from(value: FxHashMap<NodeId, NodeClass>) -> Self {
        Self(value)
    }
}

/// Mapping from reachable node identifiers to their collected subtree member entries.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct SubtreeMembers<M>(pub(crate) FxHashMap<NodeId, M>);

impl<M> Default for SubtreeMembers<M> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<M> core::ops::Deref for SubtreeMembers<M> {
    type Target = FxHashMap<NodeId, M>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<M> core::ops::DerefMut for SubtreeMembers<M> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<M> From<FxHashMap<NodeId, M>> for SubtreeMembers<M> {
    fn from(value: FxHashMap<NodeId, M>) -> Self {
        Self(value)
    }
}
