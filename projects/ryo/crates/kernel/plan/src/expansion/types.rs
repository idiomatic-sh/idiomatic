//! Expanded operator steps and internal expansion state shared with passes, partition, and lower.

use crate::lower::errors::PlanLoweringError;
use crate::partition::types::BaseUse;
use hashbrown::DefaultHashBuilder;
use hashbrown::HashTable;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::ObservationBindingId;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;
use std::collections::HashMap;

/// Crate-internal storage behind [`Steps`].
#[derive(Clone, Debug)]
pub(crate) struct StepsInner {
    /// Typed operator calls in step order.
    pub calls: Vec<OperatorCall>,
    /// Direct consumer steps for each step.
    pub readers: Vec<Vec<StepNumber>>,
    /// Direct input steps for each step.
    pub inputs: Vec<Vec<StepNumber>>,
    /// Admitted output shapes for each step.
    pub shapes: Vec<Shape>,
    /// Whether each step is emitted by an emitting rule.
    pub emitted: Vec<Presence>,
    /// Per-rule emit records indexed by rule ordinal.
    pub emits: HashMap<RuleOrdinal, RuleEmit>,
    /// Direct base uses per step in operand order.
    pub bases: Vec<Vec<BaseUse>>,
    /// Fallback empty emit returned when a rule has no recorded emit.
    pub unwritten: RuleEmit,
    /// Fallback empty shape returned for an out-of-range step.
    pub empty_shape: Shape,
    /// File-inventory relation resolved through the injected `CatalogServicePort`, if declared.
    pub file_inventory: RelationLookup,
}

/// One pack's expanded steps and the facts read by passes and partition.
#[derive(Clone, Debug)]
pub struct Steps(StepsInner);

impl From<StepsInner> for Steps {
    fn from(value: StepsInner) -> Self {
        Self(value)
    }
}

impl From<Steps> for StepsInner {
    fn from(value: Steps) -> Self {
        value.0
    }
}

impl AsRef<StepsInner> for Steps {
    fn as_ref(&self) -> &StepsInner {
        &self.0
    }
}

impl AsMut<StepsInner> for Steps {
    fn as_mut(&mut self) -> &mut StepsInner {
        &mut self.0
    }
}

/// A rule that expanded cleanly within a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedRule {
    /// Original rule ordinal.
    pub ordinal: RuleOrdinal,
    /// Emitting or observed role.
    pub role: RuleRole,
    /// Resolved rule emit.
    pub emit: RuleEmit,
}

/// Why one rule failed during pack expansion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpandedFailure {
    /// Lowering refusal (`NotGiven`, `OperatorArgument`, `UnknownStep`, etc.).
    Lowering(PlanLoweringError),
    /// Operator schema admission failed on a lowered step.
    Admission {
        /// Step whose schema failed admission.
        step: StepNumber,
        /// Attribution of the failing step.
        origin: Attribution,
        /// Span of the failing step.
        span: QuerySpan,
        /// Operator fault reported by `OperatorCatalogServicePort::shape`.
        fault: OperatorFault,
    },
}

/// A rule that failed to expand within a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedUnplanned {
    /// Original rule ordinal.
    pub ordinal: RuleOrdinal,
    /// Emitting or observed role.
    pub role: RuleRole,
    /// Failure reason.
    pub failure: ExpandedFailure,
}

/// Complete output of expanding one compatible pack.
#[derive(Clone, Debug)]
pub struct ExpandedPack {
    /// Expanded, hash-consed steps and admitted shapes.
    pub steps: Steps,
    /// Admitted relation declarations indexed by `RelationInput`.
    pub relations: Vec<PlanRelation>,
    /// Rules that expanded cleanly.
    pub rules: Vec<ExpandedRule>,
    /// Rules that failed expansion, in recording order.
    pub unplanned: Vec<ExpandedUnplanned>,
}

/// Hash-consed step interning index shared by expansion, splitting, and logical merging.
/// The state service updates the dense ordinals and their hash buckets together.
///
/// ```
/// use ryo_plan::expansion::types::SharedSteps;
/// let index = SharedSteps::default();
/// ```
///
/// ```compile_fail,E0616
/// use ryo_plan::expansion::types::SharedSteps;
/// let mut index = SharedSteps::default();
/// index.steps.clear();
/// ```
#[derive(Debug, Default)]
pub struct SharedSteps {
    /// Interned operator calls in dense step order.
    pub(crate) steps: Vec<OperatorCall>,
    /// Hash table mapping call hash to dense step ordinal.
    pub(crate) numbers: HashTable<InternedStep>,
    /// Hasher used for call fingerprinting.
    pub(crate) hasher: DefaultHashBuilder,
}

/// Fingerprint of an interned [`OperatorCall`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepHash(pub u64);

/// One bucket entry in [`SharedSteps`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct InternedStep {
    /// Hash of the interned [`OperatorCall`].
    pub hash: StepHash,
    /// Dense ordinal of the interned step.
    pub step: StepNumber,
}

/// Whether a rule is reported or lowered solely as an observed producer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RuleRole {
    /// Reported; its emit counts in the marking passes.
    Emits,
    /// Lowered only because another rule observes it; left out of marking passes.
    Observed,
}

/// Whether a rule writes an emit statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleEmit {
    /// No emit statement written.
    Unwritten,
    /// Written emit metadata.
    Written(PlanEmit),
}

/// Metadata for a rule's emit step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEmit {
    /// Step number that emits findings.
    pub step: StepNumber,
    /// Written subject column name.
    pub subject: EmitSubject,
    /// Written deduplication key column names.
    pub key: Vec<ColumnName>,
    /// Resolved subject column position in the emit step's output shape.
    pub subject_column: ColumnNumber,
}

/// The subject column name written on an emit statement.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmitSubject(String);

/// One relation input of a [`Plan`](crate::lower::types::Plan).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRelation {
    /// The relation's name as written in the rule.
    pub name: RelationName,
    /// Where its rows come from.
    pub source: RelationSource,
    /// Its columns and kinds.
    pub shape: Shape,
}

/// Where a [`PlanRelation`]'s rows originate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationSource {
    /// A built-in catalog relation.
    Catalog(Relation),
    /// A relation declared by a linked language.
    Declared,
    /// A caller-supplied hosted relation.
    Hosted(HostedNumber),
    /// A rule-local observation input.
    Observation(ObservationBindingId),
}

impl From<String> for EmitSubject {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<EmitSubject> for String {
    fn from(value: EmitSubject) -> Self {
        value.0
    }
}

impl AsRef<str> for EmitSubject {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Index a step to inspect readers metadata.
#[derive(Clone, Copy, Debug)]
pub struct Readers(pub StepNumber);

/// Index a step to inspect emitted metadata.
#[derive(Clone, Copy, Debug)]
pub struct Emitted(pub StepNumber);

/// Index a step to inspect bases metadata.
#[derive(Clone, Copy, Debug)]
pub struct BaseUses(pub StepNumber);
/// A shape-preserving update to one step and its input edges.
#[derive(Debug)]
pub(crate) struct StepReplacement {
    /// Position in the current graph.
    pub step: StepNumber,
    /// Rewritten operation.
    pub call: OperatorCall,
    /// Input edges of the rewritten call.
    pub inputs: StepInputs,
}
