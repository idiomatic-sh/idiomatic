//! Internal typed state, scope maps, and argument bags for pack expansion.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::expansion::types::{InternedStep, StepHash, Steps};
use crate::lower::types::ContextObservation;
use crate::lower::types::DeclaredShape;
use crate::partition::types::BaseUse;
use hashbrown::{DefaultHashBuilder, HashMap, HashTable};
use ryo_operators::compare::types::PlanConstant;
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

/// Local scope of a root rule or inlined fragment during expansion.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct ProgramScope<'p> {
    /// Imported alias -> module id mapping.
    pub imports: HashMap<FragmentAlias<'p>, ModuleRef<'p>>,
    /// Local step name -> lowered step ordinal.
    pub steps: HashMap<StepBinding<'p>, StepNumber>,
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
    pub(crate) instances: HashMap<FragmentInstance, StepNumber>,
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
pub struct BaseUses(pub Vec<BaseUse>);

impl core::ops::Deref for BaseUses {
    type Target = Vec<BaseUse>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BaseUses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<BaseUse>> for BaseUses {
    fn from(value: Vec<BaseUse>) -> Self {
        Self(value)
    }
}

impl From<BaseUses> for Vec<BaseUse> {
    fn from(value: BaseUses) -> Self {
        value.0
    }
}

impl AsRef<[BaseUse]> for BaseUses {
    fn as_ref(&self) -> &[BaseUse] {
        &self.0
    }
}

impl PartialEq<Vec<BaseUse>> for BaseUses {
    fn eq(&self, other: &Vec<BaseUse>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[BaseUse; N]> for BaseUses {
    fn eq(&self, other: &[BaseUse; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for BaseUses {
    type Item = BaseUse;
    type IntoIter = std::vec::IntoIter<BaseUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a BaseUses {
    type Item = &'a BaseUse;
    type IntoIter = std::slice::Iter<'a, BaseUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut BaseUses {
    type Item = &'a mut BaseUse;
    type IntoIter = std::slice::IterMut<'a, BaseUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<BaseUse> for BaseUses {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = BaseUse>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<BaseUse> for BaseUses {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = BaseUse>,
    {
        self.0.extend(iter);
    }
}

/// Recorded producer output steps for an observation.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProducerSteps(pub Vec<StepNumber>);

impl core::ops::Deref for ProducerSteps {
    type Target = Vec<StepNumber>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ProducerSteps {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<StepNumber>> for ProducerSteps {
    fn from(value: Vec<StepNumber>) -> Self {
        Self(value)
    }
}

impl From<ProducerSteps> for Vec<StepNumber> {
    fn from(value: ProducerSteps) -> Self {
        value.0
    }
}

impl AsRef<[StepNumber]> for ProducerSteps {
    fn as_ref(&self) -> &[StepNumber] {
        &self.0
    }
}

impl PartialEq<Vec<StepNumber>> for ProducerSteps {
    fn eq(&self, other: &Vec<StepNumber>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[StepNumber; N]> for ProducerSteps {
    fn eq(&self, other: &[StepNumber; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ProducerSteps {
    type Item = StepNumber;
    type IntoIter = std::vec::IntoIter<StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ProducerSteps {
    type Item = &'a StepNumber;
    type IntoIter = std::slice::Iter<'a, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ProducerSteps {
    type Item = &'a mut StepNumber;
    type IntoIter = std::slice::IterMut<'a, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<StepNumber> for ProducerSteps {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = StepNumber>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<StepNumber> for ProducerSteps {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = StepNumber>,
    {
        self.0.extend(iter);
    }
}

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
