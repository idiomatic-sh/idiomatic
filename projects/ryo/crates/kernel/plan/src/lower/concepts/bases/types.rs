//! Owned logical graph records used while resolving bases and assembling programs.

use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::ObservationBindingId;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::TreeReading;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;

/// `CatalogServicePort` metadata needed to resolve a catalog base relation into a logical input.
#[derive(Debug)]
pub(super) struct CatalogBaseInfo {
    /// Slot index in the caller's catalog set.
    pub slot: Count,
    /// Native tree reading or filled form.
    pub reading: TreeReading,
    /// Native column names when `reading == TreeReading::Nodes`.
    pub node_columns: Vec<NameRef<'static>>,
}

/// Owned representation of a [`ryo_operators::prepare::types::PlanInput`] stored before constructing borrowed [`ryo_operators::prepare::types::LogicalProgram`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OwnedInput {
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
    /// `CatalogServicePort` relation filled per file or project.
    Catalog {
        /// Plan relation input ordinal.
        input: RelationInput,
        /// `CatalogServicePort` relation identity.
        relation: Relation,
        /// Slot index in caller's catalog set.
        slot: Count,
    },
    /// Native tree reading projected to reached columns.
    Tree {
        /// Plan relation input ordinal.
        relation: RelationInput,
        /// `CatalogServicePort` relation identity.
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
pub struct OwnedDeclaration {
    /// Input key.
    pub input: OwnedInput,
    /// Schema for that input.
    pub shape: Shape,
}

/// Borrowed rule step call or synthesized canonical/widened call owned inside `PreparedLogical`.
#[derive(Debug)]
pub enum NodeCall<'p> {
    /// Borrowed directly from one of the selected rules.
    Borrowed(&'p OperatorCall),
    /// Synthesized canonical or widened call owned by `PreparedLogical` (boxed so `MergedNode` stays compact).
    Owned(Box<OperatorCall>),
}

/// One merged logical node before assembling [`ryo_operators::prepare::types::LogicalProgram`].
#[derive(Debug)]
pub struct MergedNode<'p> {
    /// Operator call from one of the selected rules or synthesized by cross-rule CSE.
    pub call: NodeCall<'p>,
    /// Resolved input list.
    pub inputs: Vec<OwnedInput>,
    /// Merged execution scope (`PerFile` wins over `CrossFile`).
    pub scope: StepScope,
}

/// Emit record for the assembled logical program.
#[derive(Clone, Copy, Debug)]
pub struct LogicalEmitRecord {
    /// Dense rule ordinal.
    pub rule: RuleOrdinal,
    /// Merged emit node.
    pub node: PlanNodeId,
    /// Resolved subject column ordinal.
    pub subject_column: ColumnNumber,
}

/// Subject restriction record for one frontier crossing node.
#[derive(Clone, Copy, Debug)]
pub struct LogicalSubjectRecord {
    /// Merged crossing node.
    pub node: PlanNodeId,
    /// Subject scope.
    pub subject: SubjectScope,
}

/// Resolved external base input paired with its admitted [`Shape`].
#[derive(Clone, Debug)]
pub struct ResolvedWorkerBase {
    /// Input key for declaration and node references.
    pub owned: OwnedInput,
    /// Admitted schema of the base relation.
    pub shape: Shape,
}

/// Outcome of resolving a worker base before catalog metadata lookup.
#[derive(Debug)]
pub(super) enum WorkerBaseLookup {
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
