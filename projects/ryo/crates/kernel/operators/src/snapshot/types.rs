//! Plain-data snapshot types mirroring [`crate::prepare::types::PreparedProgram`]
//! without serialization dependencies.

use crate::compare::types::RegexReason;
use crate::compare::types::{Comparator, Function, LiteralText};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::{
    BoundObservationPlace, BoundSource, FrontierPlace, HostedNumber, InputDemand, InputNumber,
    RuleFault, RuleOrdinal, StepScope, StepSummary, SubjectScope,
};
use crate::snapshot::schema::{
    GlobPoolId, RegexPoolId, SnapshotBytes, SnapshotWord, SyntaxPrefixSnapshot,
};
use crate::steps::types::SourceOrdinal;
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellKind, CellWord, Count},
};

/// Dense index into [`PreparedSnapshot::shapes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShapePoolId(pub u32);

/// Dense index into [`PreparedSnapshot::calls`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallPoolId(pub u32);

/// Dense index into [`PreparedSnapshot::symbol_sets`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SymbolSetPoolId(pub u32);

/// UTF-8 pattern or spelling string stored inside a snapshot pool.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PatternString(pub String);

/// Byte offset inside an interpreted glob pattern string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobByteOffset(pub u32);

/// Sorted list of interned words representing one pooled `SymbolSet`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WordList(pub Vec<SnapshotWord>);

/// IEEE-754 `f64` bit pattern for a finite number predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FloatBitPattern(pub u64);

/// Static subgraph weight estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubgraphWeightValue(pub u16);

/// 64-bit relation dependency mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RelationDepsMask(pub u64);

/// Static stop-analysis flag bitmask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StopFlagsBits(pub u8);

/// Optional finite `f64` target bit pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalFloatBits {
    /// No finite target.
    Absent,
    /// Validated finite `f64` bit pattern.
    Bits(FloatBitPattern),
}

/// Signed 128-bit integer target for a `Successor` predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SuccessorValue(pub i128);

/// Optional numeric successor target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalSuccessor {
    /// No integer target.
    Absent,
    /// Integer target.
    Value(SuccessorValue),
}

/// Optional admission fault on a [`SelectionSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionalAdmission {
    /// Admitted cleanly.
    Absent,
    /// Admission fault.
    Fault(Box<OperatorFault>),
}

/// Optional prepared step recipe on a [`BoundNodeSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionalPreparedStep {
    /// No compiled step recipe.
    Absent,
    /// Compiled step recipe.
    Step(PreparedStepSnapshot),
}

/// Optional node fault on a [`BoundNodeSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionalNodeFault {
    /// No node fault.
    Absent,
    /// Node-level fault.
    Fault(OperatorFault),
}

/// Plain-data snapshot of one `OwnedGlobText`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InterpretedGlobSnapshot {
    /// Original UTF-8 glob pattern string.
    pub glob_pattern: PatternString,
    /// Start byte offset of `required_literal` inside `glob_pattern` (validated on UTF-8 boundary).
    pub required_start: GlobByteOffset,
    /// Exclusive end byte offset of `required_literal` inside `glob_pattern`.
    pub required_end: GlobByteOffset,
}

/// Plain-data snapshot of one deduplicated `TextGlobProgram`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobPoolEntry {
    /// Compiled regex strings backing the `RegexSet`.
    pub compiled_patterns: Vec<PatternString>,
    /// Fallback interpreted globs not compiled into the `RegexSet`.
    pub interpreted: Vec<InterpretedGlobSnapshot>,
}

/// Plain-data snapshot of `Membership`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MembershipSnapshot {
    /// Value must appear in the set.
    Inside,
    /// Value must not appear in the set.
    Outside,
    /// Present value must not appear in the set.
    OutsidePresent,
}

/// Plain-data snapshot of `BoundPredicate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundPredicateSnapshot {
    /// Byte prefix test.
    Prefix(SnapshotBytes),
    /// Byte suffix test.
    Suffix(SnapshotBytes),
    /// Pooled regex index in `PreparedSnapshot::regexes`.
    Regex(RegexPoolId),
    /// Pooled glob set index in `PreparedSnapshot::globs`.
    Globs(GlobPoolId),
    /// Natural-order literal test.
    Natural(LiteralText),
    /// Numeric comparison target stored as `f64::to_bits()`.
    Numeric(OptionalFloatBits),
    /// Finite floating-point comparison target stored as `f64::to_bits()`.
    Finite(OptionalFloatBits),
    /// Integer successor comparison target.
    Successor(OptionalSuccessor),
}

/// Plain-data snapshot of `Scalar`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScalarSnapshot {
    /// Column read `(source, column, kind)`.
    Column(SourceOrdinal, ColumnNumber, CellKind),
    /// Constant value `(kind, word)`.
    Value(CellKind, CellWord),
    /// Binary comparison.
    Compare(Comparator, Box<Self>, Box<Self>),
    /// Logical AND.
    And(Box<Self>, Box<Self>),
    /// Logical OR.
    Or(Box<Self>, Box<Self>),
    /// Logical NOT.
    Not(Box<Self>),
    /// Dynamic membership test.
    Member(Box<Self>, Vec<Self>, MembershipSnapshot),
    /// Pooled constant-set membership test.
    MemberSet(Box<Self>, CellKind, SymbolSetPoolId, MembershipSnapshot),
    /// Pre-bound scalar predicate test.
    Test(BoundPredicateSnapshot, Box<Self>),
    /// Deferred pattern rejection fault.
    RejectedPattern(LiteralText, RegexReason, Vec<Self>),
    /// Built-in scalar function call.
    Call(Function, Vec<Self>),
}

/// Plain-data snapshot of `Candidates`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidatesSnapshot {
    /// Full scan.
    All,
    /// Single literal key lookup.
    Literal {
        /// Indexed column.
        column: ColumnNumber,
        /// Target word.
        key: CellWord,
    },
    /// Multi-key literal lookup.
    Member {
        /// Indexed column.
        column: ColumnNumber,
        /// Target words.
        keys: WordList,
    },
    /// Equijoin pair columns.
    Pair {
        /// Left join column.
        left: ColumnNumber,
        /// Right join column.
        right: ColumnNumber,
    },
}

/// Plain-data snapshot of `Multiplicity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplicitySnapshot {
    /// Emit all rows.
    All,
    /// Deduplicate rows.
    Distinct,
}

/// Plain-data snapshot of `Selection`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionSnapshot {
    /// Optional admission fault.
    pub select_admission: OptionalAdmission,
    /// Candidate access strategy.
    pub select_candidates: CandidatesSnapshot,
    /// Projected output expressions.
    pub select_values: Vec<ScalarSnapshot>,
    /// Filter predicate.
    pub select_condition: ScalarSnapshot,
    /// Output multiplicity.
    pub select_multiplicity: MultiplicitySnapshot,
}

/// One `(spelling, word)` entry inside [`BoundOperationSnapshot::Ranks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankMappingSnapshot {
    /// Layer spelling bytes.
    pub spelling: SnapshotBytes,
    /// Assigned rank cell word.
    pub word: CellWord,
}

/// Plain-data snapshot of `BoundOperation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundOperationSnapshot {
    /// Pass-through read.
    Read,
    /// Compiled pattern (`Ok(RegexPoolId)`) or compile fault.
    Pattern(Result<RegexPoolId, OperatorFault>),
    /// Bound `Select` recipe.
    Select(SelectionSnapshot),
    /// Bound rank layers or fault.
    Ranks(Result<Vec<RankMappingSnapshot>, OperatorFault>),
    /// Projected column numbers.
    Columns(Vec<ColumnNumber>),
    /// Pre-interned constant rows.
    Rows(Vec<Vec<TextId>>),
}

/// Plain-data snapshot of `RecipeScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeScopeSnapshot {
    /// Prepared graph scope.
    Graph,
    /// Worker-local scope.
    Worker,
}

/// Plain-data snapshot of `StepRecipe`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedStepSnapshot {
    /// Operator kind.
    pub operator: OperatorName,
    /// Bound operator payload.
    pub payload: BoundOperationSnapshot,
    /// Recipe scope.
    pub recipe_scope: RecipeScopeSnapshot,
}

/// Plain-data snapshot of `Consumers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsumersSnapshot {
    /// Zero consumers.
    Unused,
    /// Exactly one consumer.
    Single,
    /// Two or more consumers.
    Shared,
}

/// Plain-data snapshot of `Producer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProducerSnapshot {
    /// Another graph node.
    Node(PlanNodeId),
    /// Base relation input.
    Relation(RelationInput),
    /// Cross-file frontier input.
    Frontier(FrontierPlace),
    /// Caller-supplied hosted relation.
    Hosted(HostedNumber),
    /// Direct supplied input.
    Supplied(InputNumber),
    /// Rule observation binding.
    Observation(BoundObservationPlace),
}

/// Plain-data snapshot of `TraversalCost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraversalCostSnapshot {
    /// Cheap traversal.
    Light,
    /// Heavy traversal (closure/cycles/worklist/dfs).
    Heavy,
}

/// Plain-data snapshot of `ScanSelectivity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanSelectivitySnapshot {
    /// Selective scan.
    Selective,
    /// Unfiltered scan.
    Unfiltered,
}

/// Plain-data snapshot of `FaultRisk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultRiskSnapshot {
    /// Cannot fault.
    Clean,
    /// Subgraph may emit a fault.
    MayFault,
}

/// Plain-data snapshot of `FileDomain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDomainSnapshot {
    /// General multi-file domain.
    General,
    /// Single-file clean domain.
    SingleFileClean,
}

/// Plain-data snapshot of `MultiplicityBlindness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplicityBlindnessSnapshot {
    /// Observes multiplicity.
    Observing,
    /// Blind with direct dedup.
    BlindDirectDedup,
    /// Completely multiplicity-blind.
    Blind,
}

/// Plain-data snapshot of `RelationOverflow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationOverflowSnapshot {
    /// All relation dependencies fit in the 64-bit mask.
    Bounded,
    /// More than 64 relations referenced.
    Overflow,
}

/// Plain-data snapshot of `ProbeReachability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeReachabilitySnapshot {
    /// Not probe-reachable.
    None,
    /// Heavy partition probe-reachable.
    HeavyPartition,
}

/// Crate-internal wrapper for [`NodeProfileSnapshot`] built from `NodeProfile`.
pub(crate) struct SnapshotNodeProfile(pub(crate) NodeProfileSnapshot);

/// Plain-data snapshot of `NodeProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeProfileSnapshot {
    /// Heavy traversal classification.
    pub heavy_traversal: TraversalCostSnapshot,
    /// Static subgraph weight.
    pub subgraph_weight: SubgraphWeightValue,
    /// Scan selectivity classification.
    pub unfiltered_scan: ScanSelectivitySnapshot,
    /// Fault risk classification.
    pub subgraph_may_fault: FaultRiskSnapshot,
    /// File domain classification.
    pub file_domain: FileDomainSnapshot,
    /// Multiplicity blindness classification.
    pub multiplicity_blind: MultiplicityBlindnessSnapshot,
    /// 64-bit relation dependency mask.
    pub relation_deps_mask: RelationDepsMask,
    /// Whether relation dependencies overflowed 64 bits.
    pub relation_deps_overflow: RelationOverflowSnapshot,
    /// Heavy partition probe reachability.
    pub probe_reachable: ProbeReachabilitySnapshot,
}

/// Plain-data snapshot of `StopDeps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopDepsSnapshot {
    /// No stop dependencies.
    None,
    /// Single upstream dependency.
    One(PlanNodeId),
    /// Disjunction of two upstream dependencies.
    AnyTwo(PlanNodeId, PlanNodeId),
    /// Disjunction of many upstream dependencies.
    AnyMany(Vec<PlanNodeId>),
    /// Conjunction of upstream dependencies.
    AllOf(Vec<PlanNodeId>),
}

/// Plain-data snapshot of `BoundNode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundNodeSnapshot {
    /// Pooled call index.
    pub call_id: CallPoolId,
    /// Pooled output shape index.
    pub shape_id: ShapePoolId,
    /// Upstream graph node inputs.
    pub node_inputs: Vec<PlanNodeId>,
    /// Bound source descriptors.
    pub node_sources: Vec<BoundSource>,
    /// Subject scope.
    pub subject_scope: SubjectScope,
    /// Static step summary.
    pub step_summary: StepSummary,
    /// Consumer cardinality class.
    pub consumer_class: ConsumersSnapshot,
    /// Exact consumer count.
    pub consumers_total: Count,
    /// Upstream producer descriptors.
    pub node_producers: Vec<ProducerSnapshot>,
    /// Pooled source shape indices.
    pub input_shapes: Vec<ShapePoolId>,
    /// Optional compiled step recipe.
    pub step_binding: OptionalPreparedStep,
    /// Optional node fault.
    pub node_fault: OptionalNodeFault,
    /// Step lifetime scope.
    pub step_lifetime: StepScope,
    /// Static node cost profile.
    pub node_profile: NodeProfileSnapshot,
    /// Static stop flags bitmask.
    pub node_stop_flags: StopFlagsBits,
    /// Static stop dependencies.
    pub node_stop_deps: StopDepsSnapshot,
}

/// Plain-data snapshot of `EmissionMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmissionModeSnapshot {
    /// Ad-hoc execution without declared rule emissions.
    AdHoc,
    /// Declared rule emissions.
    Declared,
}

/// Plain-data snapshot of `PartitionTarget` and its `StaticPartitionEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionSubgraphSnapshot {
    /// Target partitioned node.
    pub target_node: PlanNodeId,
    /// Target key column.
    pub target_column: ColumnNumber,
    /// Entry node of the subgraph.
    pub entry_id: PlanNodeId,
    /// Keyed source ordinal.
    pub keyed_source: SourceOrdinal,
    /// Keyed column in `keyed_source`.
    pub keyed_col: ColumnNumber,
    /// External upstream nodes.
    pub external_nodes: Vec<PlanNodeId>,
    /// Internal subgraph nodes.
    pub subgraph_nodes: Vec<PlanNodeId>,
}

/// One rule's input demands inside [`PreparedSnapshot::rule_demands`].
#[derive(Clone, Debug)]
pub struct RuleDemandSnapshot {
    /// Dense rule ordinal.
    pub rule: RuleOrdinal,
    /// Demands for `rule`.
    pub demands: Vec<InputDemand>,
}

/// Complete plain-data snapshot of one [`crate::prepare::types::PreparedProgram`].
#[derive(Clone, Debug)]
pub struct PreparedSnapshot {
    /// Deduplicated output schemas.
    pub shapes: Vec<Shape>,
    /// Deduplicated regex pattern strings compiled once and shared on restore.
    pub regexes: Vec<PatternString>,
    /// Deduplicated glob pattern entries compiled once and shared on restore.
    pub globs: Vec<GlobPoolEntry>,
    /// Deduplicated operator calls.
    pub calls: Vec<OperatorCall>,
    /// Deduplicated sorted word lists for `SymbolSet`s.
    pub symbol_sets: Vec<WordList>,
    /// Graph nodes in `PlanNodeId` order.
    pub nodes: Vec<BoundNodeSnapshot>,
    /// Program-wide input demands.
    pub demands: Vec<InputDemand>,
    /// Per-rule input demands sorted by `RuleOrdinal`.
    pub rule_demands: Vec<RuleDemandSnapshot>,
    /// Deferred rule faults.
    pub refused: Vec<RuleFault>,
    /// Emission mode.
    pub emission: EmissionModeSnapshot,
    /// Partition subgraphs sorted by `(target_node, target_column)`.
    pub partition_subgraphs: Vec<PartitionSubgraphSnapshot>,
    /// Compiled syntax prefix program snapshot.
    pub prefix: SyntaxPrefixSnapshot,
}

/// Why a [`PreparedSnapshot`] could not be restored into a [`crate::prepare::types::PreparedProgram`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreparedRestoreFault {
    /// A pool index (`ShapePoolId`, `RegexPoolId`, `GlobPoolId`, `CallPoolId`, or `SymbolSetPoolId`) was out of bounds.
    InvalidPoolIndex,
    /// A `PlanNodeId` referenced a node outside `0..nodes.len()`.
    InvalidNodeIndex,
    /// A partition key names a missing input or a column outside its bound shape.
    InvalidPartitionKey,
    /// Two partition entries claim the same target node and column.
    DuplicatePartitionTarget,
    /// A rule has more than one demand record.
    DuplicateRuleDemand,
    /// A pooled regex or glob pattern failed compilation.
    InvalidPatternCompilation,
    /// An interpreted glob's required literal byte offsets were out of bounds or not UTF-8 boundaries.
    InvalidGlobBounds,
    /// A `BoundPredicateSnapshot::Finite` bit pattern encoded NaN or infinity.
    InvalidFiniteNumber,
    /// A prefix table index (predicate, text, matcher, axis, `child_count`, or union cycle) was invalid.
    InvalidPrefixIndex,
    /// A tree-pattern register count or register index was out of bounds.
    InvalidPrefixRegister,
    /// Prefix node mapping length did not match `0` or `nodes.len()`.
    InvalidNodeCount,
}

/// Ordered snapshots of bound plan nodes.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundNodeSnapshots(pub Vec<BoundNodeSnapshot>);

impl core::ops::Deref for BoundNodeSnapshots {
    type Target = Vec<BoundNodeSnapshot>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BoundNodeSnapshots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<BoundNodeSnapshot>> for BoundNodeSnapshots {
    fn from(value: Vec<BoundNodeSnapshot>) -> Self {
        Self(value)
    }
}

impl From<BoundNodeSnapshots> for Vec<BoundNodeSnapshot> {
    fn from(value: BoundNodeSnapshots) -> Self {
        value.0
    }
}

impl FromIterator<BoundNodeSnapshot> for BoundNodeSnapshots {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = BoundNodeSnapshot>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for BoundNodeSnapshots {
    type Item = BoundNodeSnapshot;
    type IntoIter = std::vec::IntoIter<BoundNodeSnapshot>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
