//! Internal typed state, scope maps, and argument bags for pack expansion.

use crate::expansion::types::{InternedStep, Steps};
use crate::lower::types::{ContextObservation, DeclaredShape, PlanRelation, RelationSource};
use crate::partition::types::BaseUse;
use ryo_operators::{ParameterName, PlanConstant, RelationInput, RuleOrdinal, StepNumber};
use ryo_relations::description::types::{HostedRelation, RelationName};
use ryo_ryoql::{BoundObservationInput, FragmentProgram, ObservationName, QuerySourceId};
use ryo_table::table::schema::Shape;
use std::collections::BTreeMap;

/// Owned fragment module identifier used as a memoization key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ModuleId(pub String);

/// Borrowed fragment module identifier inside a scope import map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ModuleRef<'a>(pub &'a str);

/// Borrowed import alias name inside a program scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FragmentAlias<'a>(pub &'a str);

/// Borrowed local step name inside a program scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StepBinding<'a>(pub &'a str);

/// Owned call argument name stored in a lowered argument bag.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArgKey(pub String);

/// Borrowed call argument name looked up in an argument bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArgKeyRef<'a>(pub &'a str);

/// Borrowed operator spelling for refusal diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorSpelling<'a>(pub &'a str);

/// Borrowed relation name being resolved against context, catalog, or host tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RelationKeyRef<'a>(pub &'a str);

/// Borrowed source alias spelling for join lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AliasText<'a>(pub &'a str);

/// Borrowed column name extracted from a constant list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnText<'a>(pub &'a str);

/// Snapshot step count saved before lowering a tentative rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepLen(pub usize);

/// Snapshot relation count saved before lowering a tentative rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RelationLen(pub usize);

/// Zero-based column position in a shape before converting to `ColumnNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShapeSlot(pub usize);

/// Whether the deferred observer pass has opened recorded producer observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObservationVisibility {
    /// First pass: producer observations are not yet visible to observers.
    Closed,
    /// Second pass: recorded producer observations are open to deferred observers.
    Open,
}

/// Whether an argument name is present in a [`GivenArgs`] bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GivenArgPresence {
    /// Argument is present.
    Present,
    /// Argument is absent.
    Absent,
}

/// Key identifying a memoized fragment instantiation within one pack.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FragmentInstance {
    /// Logical module id of the fragment.
    pub fragment: ModuleId,
    /// Lowered input steps in declaration order.
    pub inputs: Vec<StepNumber>,
    /// Bound parameter values in declaration order.
    pub values: Vec<PlanConstant>,
}

/// Key identifying one producer rule's named observation output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ObservedOutputKey {
    /// Producer rule's original ordinal.
    pub rule: RuleOrdinal,
    /// Producer's declared observation name.
    pub output: ObservationName,
}

/// Local scope of a root rule or inlined fragment during expansion.
#[derive(Default)]
pub(crate) struct ProgramScope<'p> {
    /// Imported alias -> module id mapping.
    pub imports: hashbrown::HashMap<FragmentAlias<'p>, ModuleRef<'p>>,
    /// Local step name -> lowered step ordinal.
    pub steps: hashbrown::HashMap<StepBinding<'p>, StepNumber>,
    /// Parameter name -> bound constant value.
    pub parameters: hashbrown::HashMap<ParameterName, PlanConstant>,
}

/// One lowered call argument before operator parsing.
#[derive(Debug)]
pub struct LoweredArg {
    /// Written argument name.
    pub name: ArgKey,
    /// Either a lowered relation step or a constant value.
    pub value: LoweredArgValue,
}

/// Payload of a lowered call argument.
#[derive(Debug)]
pub enum LoweredArgValue {
    /// A step input.
    Step(StepNumber),
    /// A constant value.
    Constant(PlanConstant),
}

/// Mutable operator argument bag shared with the selected readers and parsers.
///
/// Readers remove each consumed value from `arguments`. Preserve `operator` for
/// diagnostics and `written_inputs` for operators whose input order matters.
/// The builder rejects any arguments left over after constructing a call.
#[derive(Debug)]
pub struct GivenArgs<'a> {
    /// Operator name for refusal diagnostics.
    pub operator: OperatorSpelling<'a>,
    /// Remaining unconsumed arguments in written order.
    pub arguments: Vec<LoweredArg>,
    /// Relation input steps in written order.
    pub written_inputs: Vec<StepNumber>,
}

/// Catalog, declared, hosted, or bound observation descriptor resolved for a base name.
pub(crate) struct RelationDescriptor {
    /// Relation provenance recorded in `PlanRelation`.
    pub source: RelationSource,
    /// Base provenance recorded in `Steps.bases`.
    pub base_use: BaseUse,
    /// Admitted column shape of the relation.
    pub shape: Shape,
}

/// Resolved relation input index paired with its base provenance and admitted shape.
pub(crate) struct ResolvedRelation {
    /// Dense relation ordinal inside `PackExpander::relations`.
    pub input: RelationInput,
    /// Base provenance for partition analysis.
    pub base_use: BaseUse,
    /// Admitted output shape.
    pub shape: Shape,
}

/// Mutable state threaded across one pack expansion.
pub(crate) struct PackExpander<'a> {
    /// Accumulated steps and metadata.
    pub steps: Steps,
    /// Hash-consing index over `steps.calls`.
    pub numbers: hashbrown::HashTable<InternedStep>,
    /// Hasher for step interning.
    pub hasher: hashbrown::DefaultHashBuilder,
    /// Declared relations indexed by `RelationInput`.
    pub relations: Vec<PlanRelation>,
    /// Relation lookup index by name.
    pub relation_index: hashbrown::HashMap<RelationName, RelationInput>,
    /// Parsed fragments for this pack.
    pub fragments: &'a BTreeMap<QuerySourceId, FragmentProgram>,
    /// Memoized fragment instantiations.
    pub instances: hashbrown::HashMap<FragmentInstance, StepNumber>,
    /// Recorded producer observation outputs.
    pub observed: hashbrown::HashMap<ObservedOutputKey, StepNumber>,
    /// Whether deferred observer pass has opened recorded observations.
    pub observations_open: ObservationVisibility,
    /// Hosted relations for the load.
    pub hosted: &'a [HostedRelation],
    /// Declared non-catalog relations.
    pub declared: &'a [DeclaredShape],
    /// Direct bound observations (used in `judge`).
    pub bound_observations: &'a [BoundObservationInput],
}

/// Outcome of classifying a step binding that is not in local scope.
pub(crate) enum UnboundStepKind<'a> {
    /// Matches a direct bound observation input.
    BoundObservation,
    /// Matches an open producer observation with its declaration.
    RuleObservation(&'a ContextObservation),
    /// Unknown step name.
    Unknown,
}

/// Snapshot point for rolling back a deferred observer rule's tentative steps.
pub(crate) struct RollbackMark {
    /// Number of steps present before the tentative rule began.
    pub step_count: StepLen,
    /// Number of relations present before the tentative rule began.
    pub relation_count: RelationLen,
}
