//! Types for worker logical graph merging and hash-consing.

use crate::lower::concepts::bases::types::{
    LogicalEmitRecord, LogicalSubjectRecord, MergedNode, OwnedDeclaration, OwnedInput,
};
use crate::lower::types::BindingNumber;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{OperatorCall, PlanNodeId};
use std::collections::BTreeMap;

/// Hash-cons key for merging identical logical nodes across bindings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MergedNodeKey {
    /// Operator call with local step operands canonicalized (resolved edges live in `inputs`).
    pub call: OperatorCall,
    /// Resolved inputs in operator order.
    pub inputs: Vec<OwnedInput>,
}

/// Intermediate owned logical graph built inside [`crate::lower::interface::Lower::logical`]'s frame.
#[derive(Debug)]
pub struct PreparedLogical<'p> {
    /// Declared external inputs in first-seen order.
    pub declarations: Vec<OwnedDeclaration>,
    /// Merged logical nodes in dense order.
    pub nodes: Vec<MergedNode<'p>>,
    /// Per-binding local-step to merged-node mappings.
    pub bindings: BTreeMap<BindingNumber, Vec<PlanNodeId>>,
    /// Emitted outputs.
    pub emits: Vec<LogicalEmitRecord>,
    /// Subject restrictions for crossings.
    pub subjects: Vec<LogicalSubjectRecord>,
}

/// Mutable accumulator used while merging worker rules into a logical graph.
pub(crate) struct LogicalBuilder<'p> {
    /// Declared external inputs in first-seen order.
    pub declarations: Vec<OwnedDeclaration>,
    /// Deduplication set for declared external inputs.
    pub declared_set: FxHashSet<OwnedInput>,
    /// Merged logical nodes in dense order.
    pub nodes: Vec<MergedNode<'p>>,
    /// Hash-cons index for merged nodes.
    pub node_index: FxHashMap<MergedNodeKey, PlanNodeId>,
    /// Per-binding local-step to merged-node mappings.
    pub bindings: BTreeMap<BindingNumber, Vec<PlanNodeId>>,
    /// Emitted outputs.
    pub emits: Vec<LogicalEmitRecord>,
    /// Subject restrictions for crossings.
    pub subjects: Vec<LogicalSubjectRecord>,
}
