#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// Shared worker fixtures compile against the same crate name in unit and external suites.
#[cfg(test)]
extern crate self as ryo_operators;
pub use compare::collections::functions::interface::ScalarFamily;
pub use compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
pub use compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
pub use compare::interface::CompareServicePort;
pub use compare::service::{CompareService, FunctionItems};
pub use compare::types::{
    AliasName, BoundComparison, Comparator, ConstantEntry, ConstantEntryKey, ExpressionColumn,
    ExpressionPair, FractionNumber, Function, FunctionCall, LiteralText, PlanConstant,
    PlanExpression, PlanNumber, PredicateOutcome, RegexReason, RowComparison, SharedExpression,
    SourceAlias, WholeNumber,
};
pub use kernels::interface::{KernelPrepare, Kernels};
pub use kernels::service::KernelsService;
pub use kernels::types::{KernelRun, PreparedStep, Swapped};
pub use operands::types::{
    AsOfBound, CaptureSeparator, CapturedText, ConstantRow, CountMark, CountedRows, Direction,
    EdgeKeys, ExistsMark, ExtendedValue, OptionalColumn, OrderComparison, OrderKind, OutputColumn,
    ParameterName, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns, SharedItems,
    Side, SortDirection, StepInputs,
};
pub use operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorSelection, OperatorShape,
};
pub use operator_catalog::errors::{
    FillMessage, InvalidPatternFault, NoColumnNamedFault, OperatorFault, RenderContext,
    RenderReason, RenderRefusal, UnsupportedRenderFault, WithheldInput,
};
pub use operator_catalog::interface::OperatorCatalog;
pub use operator_catalog::service::{OperatorCatalogService, OperatorItems};
pub use operator_catalog::types::{
    AntijoinArguments, AsOfArguments, AxisArguments, CaptureArguments, CyclesArguments,
    EdgeArguments, ExtendArguments, FitsRenderedArguments, GroupCountArguments,
    GroupDigestArguments, GroupOrderArguments, GroupOrdinalArguments, OperatorCall, OperatorLookup,
    OperatorName, OperatorWord, OrderArguments, OrderedDfsArguments, OrderedMatchArguments,
    PrefixesArguments, ProjectArguments, RankArguments, RenderSyntaxArguments, ReplaceArguments,
    RowsArguments, SelectArguments, SetArguments, SharedRows, SourceMatchesArguments,
    SpanBetweenArguments, SpanBoundsArguments, SubtreeClassArguments, UnionArguments,
    WordsArguments, WorklistArguments,
};
pub use prepare::concepts::prefix_snapshot::types::{
    AnchorPlanSnapshot, AxisIndex, AxisPatternDirSnapshot, BranchWeight, BytePredicateSnapshot,
    CheckPolaritySnapshot, ChildCountIndex, ChildCountSpecSnapshot, ChildOrdinalGuardSnapshot,
    ExistentialCheckSnapshot, FieldConditionSnapshot, GlobPoolId, HopOpSnapshot, MatcherIndex,
    MatcherPlanSnapshot, NodeCheckFlags, NodeCheckSnapshot, OptionalComparator, OptionalEdges,
    OptionalMatcherIndex, OptionalNodeBinding, OptionalSeed, OrdinalValue, PatternAxisSpecSnapshot,
    PatternDemandSnapshot, PatternGuardSnapshot, PatternRegIndex, PredicateIndex,
    PrefixAtomSnapshot, PrefixConditionSnapshot, PrefixDedupSnapshot, PrefixExprSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    ProbeStepSnapshot, RegexPoolId, SignedCount, SnapshotBytes, SnapshotWord, SyntaxPrefixSnapshot,
    TreePatternSnapshot, UnionBranchSnapshot,
};
pub use prepare::concepts::snapshot::interface::SnapshotServicePort;
pub use prepare::concepts::snapshot::types::{
    BoundNodeSnapshot, BoundOperationSnapshot, BoundPredicateSnapshot, CallPoolId,
    CandidatesSnapshot, ConsumersSnapshot, EmissionModeSnapshot, FaultRiskSnapshot,
    FileDomainSnapshot, FloatBitPattern, GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot,
    MembershipSnapshot, MultiplicityBlindnessSnapshot, MultiplicitySnapshot, NodeProfileSnapshot,
    OptionalAdmission, OptionalFloatBits, OptionalNodeFault, OptionalPreparedStep,
    OptionalSuccessor, PartitionSubgraphSnapshot, PatternString, PreparedRestoreFault,
    PreparedSnapshot, PreparedStepSnapshot, ProbeReachabilitySnapshot, ProducerSnapshot,
    RankMappingSnapshot, RecipeScopeSnapshot, RelationDepsMask, RelationOverflowSnapshot,
    RuleDemandSnapshot, ScalarSnapshot, ScanSelectivitySnapshot, SelectionSnapshot, ShapePoolId,
    StopDepsSnapshot, StopFlagsBits, SubgraphWeightValue, SuccessorValue, SymbolSetPoolId,
    TraversalCostSnapshot, WordList,
};
pub use prepare::interface::Prepare;
pub use prepare::service::{PrepareService, emit, input, logical_program, node};
pub use prepare::types::{
    BoundObservationPlace, BoundSource, ColumnOrigin, ColumnSet, Demand, FrontierPlace, Gate,
    HostedNumber, InputDemand, InputNumber, InputSet, LogicalNode, LogicalProgram,
    ObservationBindingId, PlanInput, PlanInputList, PreparedProgram, RowFailure, RuleFault,
    RuleOrdinal, StepScope, StepSummary, StepTest, SubjectScope, TreeForm, TreeInput,
};
pub use run::concepts::resources::service::{bytes, capture_path};
pub use run::interface::{PlanInputs, RenderRows, Resources, Run};
pub use run::service::RunService;
#[cfg(test)]
use run::service_test::{
    test_admission, test_dispatch, test_feeds, test_observed, test_operations, test_probes,
    test_streams, test_tables as tables, test_tables, test_worker as builder, test_worker,
};
pub use run::types::{
    AdmittedSubjects, CapturePath, ColoringFingerprint, FactRows, FieldWords, FileBuffers,
    FrameColoring, FrameSlot, HeldRows, NativeExtent, NodeRows, NodeTable, OpenFileBytes,
    PrefixPassInput, RenderOutcome, RenderRequest, RunCounts, RunPhase, SlotColoring, StepCount,
    TextCarriage,
};
pub use steps::types::{PlanNodeId, RelationInput, SourceOrdinal, StepNumber};
pub use stops::interface::Stops;
pub use stops::service::StopsService;
pub use stops::types::StopAnswer;

/// Scalar expressions and bound comparisons.
pub mod compare;
/// Sensitivity of operator results to incomplete inputs.
pub mod completeness;
pub mod factory;
/// Bind and execute operator kernels.
pub mod kernels;
/// Bind scalar cell matching to one worker file.
pub mod match_binding;
/// Shared operands of authored calls.
pub mod operands;
/// Query vocabulary and per-operation output schemas.
pub mod operator_catalog;
/// Resolve the logical graph and its demands.
pub mod prepare;
/// Evaluate the graph on a worker.
pub mod run;
/// Test bound predicates using the current file dictionary.
pub mod scalar_match;
/// Ordinals and relation inputs in an authored or prepared plan.
pub mod steps;
/// File-local reasons for an early empty result.
pub mod stops;
/// Bind plan codecs or syntax execution to their worker inputs.
pub mod worker;
/// Restricted table writes for engine workers.
pub mod worker_write;

#[cfg(test)]
mod cases;
/// Fused syntax execution selected by the worker.
pub mod prefix;
