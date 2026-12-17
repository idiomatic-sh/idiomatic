//! Types for worker logical graph merging and hash-consing.

use crate::lower::concepts::projection_bases::types::LogicalEmitRecord;
use crate::lower::concepts::projection_bases::types::LogicalSubjectRecord;
use crate::lower::concepts::projection_bases::types::MergedNode;
use crate::lower::concepts::projection_bases::types::OwnedDeclaration;
use crate::lower::concepts::projection_bases::types::OwnedInput;
use crate::lower::types::BindingNumber;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::PlanNodeId;
use std::collections::BTreeMap;

/// Hash-cons key for merging identical logical nodes across bindings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct MergedNodeKey {
    /// Operator call with local step operands canonicalized (resolved edges live in `inputs`).
    pub call: OperatorCall,
    /// Resolved inputs in operator order.
    pub inputs: Vec<OwnedInput>,
}

/// Mutable accumulator used while merging worker rules into a logical graph.
#[derive(Debug)]
pub(super) struct LogicalBuilder<'p> {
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
