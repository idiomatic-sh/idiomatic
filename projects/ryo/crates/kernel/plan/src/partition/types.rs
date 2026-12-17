//! Partitioning types: rule cuts, crossings, node demands, and file slices.

use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::ObservationBindingId;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;

/// Where a rule runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleCut {
    /// Only within each file; the rule never enters the cross-file phase.
    FileLocal,
    /// Only in the cross-file phase.
    ProjectOnly,
    /// Within each file and again across files, with what crosses.
    Split(Cut),
}

/// A split rule's cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    /// Each step's scope, indexed by step number.
    pub steps: Vec<StepScope>,
    /// What crosses between files, sorted by step.
    pub crossing: Vec<Crossing>,
    /// The emit's scope.
    pub emit: StepScope,
}

/// One relation a cross-file reader reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crossing {
    /// The step whose output crosses.
    pub step: StepNumber,
    /// The columns cross-file readers read.
    pub columns: ColumnSet,
    /// The literal equalities one of which a crossing row must satisfy.
    pub keys: Vec<CrossingKey>,
    /// Which rows can be needed.
    pub bound: CrossingBound,
    /// The file-subject column.
    pub subject: SubjectScope,
    /// Intermediate output schema retained at admission for frontier declaration.
    pub shape: Shape,
}

/// Which rows of a crossing can be needed; at most one bound holds per input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrossingBound {
    /// No bound proved: every row crosses.
    All,
    /// Rows keyed by a column, within the nodes it can need.
    KeyedBy {
        /// The input column carrying the key.
        column: ColumnNumber,
        /// The nodes it can need.
        nodes: NodeDemand,
    },
    /// Rows at nodes reachable from the demand.
    Reachable(NodeDemand),
    /// Rows below an ancestor axis's domain step.
    BelowAncestorDomain(StepNumber),
}

/// The nodes a crossing can need, numbered by plan steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeDemand {
    /// The nodes a step's column holds, narrowed by key tests.
    Column {
        /// The step.
        step: StepNumber,
        /// Its column.
        column: ColumnNumber,
        /// The literal tests on it.
        keys: Vec<CrossingKey>,
    },
    /// The children of the demanded nodes, within an extent.
    Children(Box<NodeDemand>, NodeExtent),
    /// The nodes below the demanded nodes, within an extent.
    Below(Box<NodeDemand>, NodeExtent),
    /// The nodes above the demanded nodes, within an extent.
    Above(Box<NodeDemand>, NodeExtent),
    /// Any of several demands.
    Union(Vec<NodeDemand>),
}

/// One literal equality a crossing row must satisfy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossingKey {
    /// The column tested.
    pub column: ColumnNumber,
    /// The key's bytes.
    pub text: KeyBytes,
}

/// Private backing storage for [`KeyBytes`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct KeyStorage(Box<[u8]>);

impl From<Box<[u8]>> for KeyStorage {
    fn from(value: Box<[u8]>) -> Self {
        Self(value)
    }
}

impl AsRef<[u8]> for KeyStorage {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// A crossing key's bytes; programs interns them once at load.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyBytes(KeyStorage);

impl From<KeyStorage> for KeyBytes {
    fn from(value: KeyStorage) -> Self {
        Self(value)
    }
}

impl AsRef<KeyStorage> for KeyBytes {
    fn as_ref(&self) -> &KeyStorage {
        &self.0
    }
}

/// Whether a rule's held relations can be read as each file's own rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleSlice {
    /// They can, with the slice.
    Sliced(FileSlice),
    /// They cannot.
    Unsliced,
}

/// The relations read as each file's own rows and the steps that are then per file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSlice {
    /// The project-held relations read per file.
    pub relations: Vec<Relation>,
    /// Each step's scope under the slice.
    pub steps: Vec<StepScope>,
}

/// One base operand and the facts used to determine its locality.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseUse {
    /// A built-in base, including the node extent for node tables.
    Catalog {
        /// Identifies the canonical catalog relation.
        relation: Relation,
        /// Distinguishes file from project scope.
        scope: RowScope,
        /// Retains the declared form and node extent for reach analysis.
        form: FactForm,
    },
    /// A supplied table and the column positions that carry file identities.
    Hosted {
        /// Identifies the supplied table within the host catalog.
        host: HostedNumber,
        /// Marks columns eligible for per-file slicing.
        file_columns: Box<[ColumnNumber]>,
    },
    /// Identifies the linked declaration whose shape supplied the input.
    Declared(RelationName),
    /// Identifies the input in the consuming rule's observation context.
    Observation(ObservationBindingId),
}

/// Private backing storage for [`PartitionedRule`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PartitionedRuleData {
    /// Where the rule runs and what crosses.
    pub cut: RuleCut,
    /// Whether its held relations can be sliced per file.
    pub slice: RuleSlice,
    /// Ordinary locality for every step.
    pub scopes: Vec<StepScope>,
}

/// One rule's cut, slice, and ordinary per-step scopes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionedRule(PartitionedRuleData);

impl From<PartitionedRuleData> for PartitionedRule {
    fn from(value: PartitionedRuleData) -> Self {
        Self(value)
    }
}

impl From<PartitionedRule> for PartitionedRuleData {
    fn from(value: PartitionedRule) -> Self {
        value.0
    }
}

impl AsRef<PartitionedRuleData> for PartitionedRule {
    fn as_ref(&self) -> &PartitionedRuleData {
        &self.0
    }
}
