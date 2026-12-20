//! Internal typed state, scope maps, and argument bags for pack expansion.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::expansion::types::{InternedStep, StepHash, Steps};
use crate::lower::types::ContextObservation;
use crate::lower::types::DeclaredShape;
use crate::partition::types::BaseUse;
use hashbrown::{DefaultHashBuilder, HashMap, HashTable};
use rustc_hash::FxHashSet;
use ryo_operators::compare::types::{PlanConstant, SourceAlias};
use ryo_operators::operands::types::ParameterName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::check::types::BoundObservationInput;
use ryo_ryoql::program::types::FragmentPrograms;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// A projected column retains its source qualifier even when the output is renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProjectedSourceColumn<'a> {
    /// Source qualifier as written, or Unwritten.
    pub alias: &'a SourceAlias,
    /// Original input column name before output renaming.
    pub column: &'a ColumnName,
}

/// Owned fragment module identifier used as a memoization key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModuleId(pub String);

/// Borrowed fragment module identifier inside a scope import map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModuleRef<'a>(pub &'a str);

/// Borrowed import alias name inside a program scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FragmentAlias<'a>(pub &'a str);

/// Borrowed local step name inside a program scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StepBinding<'a>(pub &'a str);

/// Borrowed relation name being resolved against context, catalog, or host tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationKeyRef<'a>(pub &'a str);

/// Borrowed source alias spelling for join lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AliasText<'a>(pub &'a str);

/// Borrowed column name extracted from a constant list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnText<'a>(pub &'a str);

/// Snapshot step count saved before lowering a tentative rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepLen(pub usize);

/// Snapshot relation count saved before lowering a tentative rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationLen(pub usize);

/// Zero-based column position in a shape before converting to `ColumnNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeSlot(pub usize);

/// Whether the deferred observer pass has opened recorded producer observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservationVisibility {
    /// First pass: producer observations are not yet visible to observers.
    Closed,
    /// Second pass: recorded producer observations are open to deferred observers.
    Open,
}

/// Key identifying a memoized fragment instantiation within one pack.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FragmentInstance {
    /// Logical module id of the fragment.
    pub fragment: ModuleId,
    /// Lowered input steps in declaration order.
    pub inputs: Vec<StepNumber>,
    /// Bound parameter values in declaration order.
    pub values: Vec<PlanConstant>,
}

/// Key identifying one producer rule's named observation output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObservedOutputKey {
    /// Producer rule's original ordinal.
    pub rule: RuleOrdinal,
    /// Producer's declared observation name.
    pub output: ObservationName,
}

/// Lookup result for a step in the pack's hash-cons table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepLookup {
    /// Existing call with the same inputs and operation.
    Admitted(StepNumber),
    /// Candidate hash to reuse when the catalog admits a new step.
    Vacant(StepHash),
}

/// Memoized output of inlining one fragment instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FragmentOutcome {
    /// Lowered result step of the fragment.
    pub step: StepNumber,
    /// Whether the fragment's result binding comes from a joined `select` with an unprojected `where` filter.
    pub hidden_filter: Presence,
}

/// Local scope of a root rule or inlined fragment during expansion.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct ProgramScope<'p> {
    /// Imported alias -> module id mapping.
    pub imports: HashMap<FragmentAlias<'p>, ModuleRef<'p>>,
    /// Local step name -> lowered step ordinal.
    pub steps: HashMap<StepBinding<'p>, StepNumber>,
    /// Local bindings originating from a joined `select` with an unprojected written `where` filter.
    pub hidden_filter_steps: FxHashSet<StepBinding<'p>>,
    /// Parameter name -> bound constant value.
    pub parameters: HashMap<ParameterName, PlanConstant>,
}

/// `CatalogServicePort`, declared, hosted, or bound observation descriptor resolved for a base name.
#[derive(Debug)]
pub struct RelationDescriptor {
    /// Relation provenance recorded in `PlanRelation`.
    pub source: RelationSource,
    /// Base provenance recorded in `Steps.bases`.
    pub base_use: BaseUse,
    /// Admitted column shape of the relation.
    pub shape: Shape,
}

/// Resolved relation input index paired with its base provenance and admitted shape.
#[derive(Debug, PartialEq, Eq)]
pub struct ResolvedRelation {
    /// Dense relation ordinal inside `PackExpander::relations`.
    pub input: RelationInput,
    /// Base provenance for partition analysis.
    pub base_use: BaseUse,
    /// Admitted output shape.
    pub shape: Shape,
}

/// Mutable state threaded across one pack expansion.
#[derive(Debug)]
pub struct PackExpander<'a> {
    /// Accumulated steps and metadata.
    pub(crate) steps: Steps,
    /// Hash-consing index over `steps.calls`.
    pub(crate) numbers: HashTable<InternedStep>,
    /// Hasher for step interning.
    pub(crate) hasher: DefaultHashBuilder,
    /// Declared relations indexed by `RelationInput`.
    pub(crate) relations: Vec<PlanRelation>,
    /// Relation lookup index by name.
    pub(crate) relation_index: HashMap<RelationName, RelationInput>,
    /// Parsed fragments for this pack.
    pub(crate) fragments: &'a FragmentPrograms,
    /// Memoized fragment instantiations.
    pub(crate) instances: HashMap<FragmentInstance, FragmentOutcome>,
    /// Recorded producer observation outputs.
    pub(crate) observed: HashMap<ObservedOutputKey, StepNumber>,
    /// Whether deferred observer pass has opened recorded observations.
    pub(crate) observations_open: ObservationVisibility,
    /// Hosted relations for the load.
    pub(crate) hosted: &'a [HostedRelation],
    /// Declared non-catalog relations.
    pub(crate) declared: &'a [DeclaredShape],
    /// Direct bound observations (used in `judge`).
    pub(crate) bound_observations: &'a [BoundObservationInput],
}

/// Outcome of classifying a step binding that is not in local scope.
#[derive(Debug, PartialEq, Eq)]
pub enum UnboundStepKind<'a> {
    /// Matches a direct bound observation input.
    BoundObservation,
    /// Matches an open producer observation with its declaration.
    RuleObservation(&'a ContextObservation),
    /// Unknown step name.
    Unknown,
}

/// Snapshot point for rolling back a deferred observer rule's tentative steps.
#[derive(Clone, Copy, Debug)]
pub struct RollbackMark {
    /// Number of steps present before the tentative rule began.
    pub step_count: StepLen,
    /// Number of relations present before the tentative rule began.
    pub relation_count: RelationLen,
}

/// Ordered base relation uses recorded for an admitted step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpansionBaseUses(pub Vec<BaseUse>);

/// Recorded producer output steps for an observation.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProducerSteps(pub Vec<StepNumber>);

/// Ordinal mapping for a shape-preserving call rewrite.
#[derive(Clone, Copy, Debug)]
pub enum StepRemap<'a> {
    /// Map inputs to numbered steps in a compacted rule.
    /// `usize::MAX` cannot index a vector and marks an unmapped input.
    Compact(&'a [StepNumber]),
    /// Renumber previously emitted steps in topological order.
    Rebuilt(&'a [StepNumber]),
    /// Strip ordinal identity for comparing equivalent nodes.
    Erased,
}
