//! Owned logical graph records used while resolving bases and assembling programs.

use ryo_operators::{
    HostedNumber, InputNumber, ObservationBindingId, OperatorCall, PlanNodeId, RelationInput,
    RuleOrdinal, StepScope, SubjectScope, TreeForm,
};
use ryo_relations::catalog::types::{NameRef, Relation, TreeReading};
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::Count,
};

/// Catalog metadata needed to resolve a catalog base relation into a logical input.
pub(crate) struct CatalogBaseInfo {
    /// Slot index in the caller's catalog set.
    pub slot: Count,
    /// Native tree reading or filled form.
    pub reading: TreeReading,
    /// Native column names when `reading == TreeReading::Nodes`.
    pub node_columns: Vec<NameRef<'static>>,
}

/// Owned representation of a [`ryo_operators::PlanInput`] stored before constructing borrowed [`ryo_operators::LogicalProgram`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OwnedInput {
    /// Per-file frontier crossing input.
    Frontier {
        /// Owning rule ordinal.
        rule: RuleOrdinal,
        /// Input index in the rule's frontier.
        input: InputNumber,
    },
    /// Hosted table input.
    Hosted(HostedNumber),
    /// Call-wide supplied base alias.
    Supplied(InputNumber),
    /// Earlier merged logical node.
    Node(PlanNodeId),
    /// Bound rule observation input.
    Observation {
        /// Owning rule ordinal.
        rule: RuleOrdinal,
        /// Observation binding identity.
        input: ObservationBindingId,
    },
    /// Declared non-catalog relation input.
    Relation(RelationInput),
    /// Catalog relation filled per file or project.
    Catalog {
        /// Plan relation input ordinal.
        input: RelationInput,
        /// Catalog relation identity.
        relation: Relation,
        /// Slot index in caller's catalog set.
        slot: Count,
    },
    /// Native tree reading projected to reached columns.
    Tree {
        /// Plan relation input ordinal.
        relation: RelationInput,
        /// Catalog relation identity.
        catalog: Relation,
        /// Slot index in caller's catalog set.
        slot: Count,
        /// Native tree traversal form.
        form: TreeForm,
        /// Projected column ordinals in native schema.
        columns: Vec<ColumnNumber>,
    },
}

/// Owned declaration of one external input and its schema.
#[derive(Debug)]
pub(crate) struct OwnedDeclaration {
    /// Input key.
    pub input: OwnedInput,
    /// Schema for that input.
    pub shape: Shape,
}

/// Borrowed rule step call or synthesized canonical/widened call owned inside `PreparedLogical`.
#[derive(Debug)]
pub(crate) enum NodeCall<'p> {
    /// Borrowed directly from one of the selected rules.
    Borrowed(&'p OperatorCall),
    /// Synthesized canonical or widened call owned by `PreparedLogical` (boxed so `MergedNode` stays compact).
    Owned(Box<OperatorCall>),
}

/// One merged logical node before assembling [`ryo_operators::LogicalProgram`].
#[derive(Debug)]
pub(crate) struct MergedNode<'p> {
    /// Operator call from one of the selected rules or synthesized by cross-rule CSE.
    pub call: NodeCall<'p>,
    /// Resolved input list.
    pub inputs: Vec<OwnedInput>,
    /// Merged execution scope (`PerFile` wins over `CrossFile`).
    pub scope: StepScope,
}

/// Emit record for the assembled logical program.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LogicalEmitRecord {
    /// Dense rule ordinal.
    pub rule: RuleOrdinal,
    /// Merged emit node.
    pub node: PlanNodeId,
    /// Resolved subject column ordinal.
    pub subject_column: ColumnNumber,
}

/// Subject restriction record for one frontier crossing node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LogicalSubjectRecord {
    /// Merged crossing node.
    pub node: PlanNodeId,
    /// Subject scope.
    pub subject: SubjectScope,
}

/// Resolved external base input paired with its admitted [`Shape`].
#[derive(Clone, Debug)]
pub(crate) struct ResolvedWorkerBase {
    /// Input key for declaration and node references.
    pub owned: OwnedInput,
    /// Admitted schema of the base relation.
    pub shape: Shape,
}

/// Outcome of resolving a worker base before catalog metadata lookup.
pub(crate) enum WorkerBaseLookup {
    /// Non-catalog or supplied base already fully resolved.
    Resolved(ResolvedWorkerBase),
    /// Built-in catalog relation requiring metadata lookup.
    Catalog {
        /// Built-in catalog relation.
        relation: Relation,
        /// Admitted schema of the base relation.
        shape: Shape,
    },
}
