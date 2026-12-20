//! Typed positions and scope in a logical operator graph.
use crate::compare::types::Function;
use crate::kernel_prepare::types::{CompileScopeId, PreparedStep};
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::steps::types::{PlanNodeId, RelationInput, SourceOrdinal};
use rustc_hash::FxHashMap;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, Count};
use std::iter::Zip;
use std::slice::Iter;
use std::sync::Arc;

mod conversions;

/// Direct relation producer paired with its catalog relation identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectRelationInput {
    /// Producer input ordinal within the node.
    pub input: RelationInput,
    /// Catalog relation identity read by this input.
    pub relation: Relation,
}

/// Where a step runs: in the worker that has the file, or once after the workers on the rows they
/// handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StepScope {
    /// On the frontier rows of every file.
    CrossFile,
    /// On one file's rows, in the worker.
    PerFile,
}

/// What one input of a node reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanInput<'p> {
    /// What the files handed over for an entry of a rule's frontier.
    Frontier(FrontierPlace),
    /// Rows provided by a host declaration.
    Hosted(HostedNumber),
    /// Rows supplied at this invocation.
    Supplied(InputNumber),
    /// An earlier node's rows.
    Node(PlanNodeId),
    /// The rows a bound observation of a rule answers.
    Observation(BoundObservationPlace),
    /// A relation's rows for the open file, lent by the facts.
    Relation(RelationInput),
    /// Rows corresponding to a known relation in the catalog.
    Catalog {
        /// Input in the owning plan.
        input: RelationInput,
        /// Relation supplying these facts.
        relation: Relation,
        /// Position of this relation in the caller’s input set.
        slot: Count,
    },
    /// A projected relation backed by the current tree.
    Tree(TreeInput<'p>),
}

/// Which relation the rows of a tree stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TreeForm {
    /// `syntax-child`: a row for each element but the root.
    Edges,
    /// `syntax-tree`: a row for each element.
    Elements,
    /// One location per element with a source span. Unlocated elements remain in the tree and its edges.
    Places,
    /// Links between tokens and their owner.
    TokenLinks,
}

/// One node of a logical program: the operation it is, borrowed from its rule's plan, what it reads,
/// the bindings it reads and the scope it runs in.
#[derive(Debug, PartialEq, Eq)]
pub struct LogicalNode<'p> {
    /// Operation borrowed from the caller’s plan.
    pub call: &'p OperatorCall,
    /// What its inputs read.
    pub inputs: PlanInputList<'p>,
    /// Whether it runs on one file's rows or after the files.
    pub scope: StepScope,
}

/// The inputs of a node, in the order its kind reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanInputList<'p>(pub &'p [PlanInput<'p>]);

/// A catalog relation read through the current semantic tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeInput<'p> {
    /// Relation supplying these facts.
    pub relation: RelationInput,
    /// Catalog identity used to resolve the native relation.
    pub catalog: Relation,
    /// Position of this relation in the caller’s input set.
    pub slot: Count,
    /// Native tree traversal used to produce these rows.
    pub form: TreeForm,
    /// Column ordinals or origins in projection order.
    pub columns: &'p [ColumnNumber],
}

/// Input availability needed before a step may yield rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Every listed input must contribute.
    AllOf(InputSet),
    /// At least one listed input must contribute.
    AnyOf(InputSet),
    /// No input-availability condition.
    Always,
}

/// Provenance retained for a prepared producer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundSource {
    /// Output of an earlier prepared node.
    Node(PlanNodeId),
    /// Rows corresponding to a known relation in the catalog.
    Catalog {
        /// Relation supplying these facts.
        relation: Relation,
        /// Position of this relation in the caller’s input set.
        slot: Count,
    },
    /// A projected relation backed by the current tree.
    Tree {
        /// Relation supplying these facts.
        relation: Relation,
        /// Position of this relation in the caller’s input set.
        slot: Count,
        /// Native tree traversal used to produce these rows.
        form: TreeForm,
        /// Column ordinals or origins in projection order.
        columns: Box<[ColumnNumber]>,
    },
    /// An externally held producer.
    Other,
}

/// Which subjects can yield rows after the file phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectScope {
    /// Every subject can participate.
    AllRows,
    /// The subject must be admitted by the named output column.
    AdmittedBy(ColumnNumber),
}

/// Positions of inputs used by one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSet(pub Box<[InputNumber]>);

/// Smallest read a consumer asks of a relation.
#[derive(Clone, Debug)]
pub struct InputDemand {
    /// Input in the owning plan.
    pub input: RelationInput,
    /// Kind of read the operator needs.
    pub demand: Demand,
}

/// Preparation failure attributed to a rule.
#[derive(Clone, Debug)]
pub struct RuleFault {
    /// Rule owning this input or fault.
    pub rule: RuleOrdinal,
    /// Underlying operator failure.
    pub fault: OperatorFault,
}

/// Provenance of one output column.
#[derive(Clone, Debug, Copy, PartialEq, Eq)]
pub enum ColumnOrigin {
    /// Value copied from an input column.
    Input {
        /// Input in the owning plan.
        input: InputNumber,
        /// Column to read on this input.
        column: ColumnNumber,
    },
    /// Value constructed by this step.
    Made,
}

/// Condition under which execution may fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowFailure {
    /// This operation cannot fault on a row.
    Never,
    /// A row from the listed inputs can cause a fault.
    OnRows(InputSet),
    /// A missing location can cause a fault.
    UnlessLocated(ColumnNumber),
}

/// A bound predicate over one input column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepTest {
    /// Input in the owning plan.
    pub input: InputNumber,
    /// Column to read on this input.
    pub column: ColumnNumber,
    /// Bound scalar predicate.
    pub function: Function,
    /// Literal words in the owner dictionary.
    pub literals: Box<[TextId]>,
}

/// Input requirements and provenance for a prepared step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepSummary {
    /// Input availability needed to produce rows.
    pub gate: Gate,
    /// Row-dependent failure condition.
    pub fails: RowFailure,
    /// Column ordinals or origins in projection order.
    pub columns: Box<[ColumnOrigin]>,
    /// Static predicates bound at this step.
    pub tests: Box<[StepTest]>,
}

/// A rule’s bound observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundObservationPlace {
    /// Rule owning this input or fault.
    pub rule: RuleOrdinal,
    /// Input in the owning plan.
    pub input: ObservationBindingId,
}

/// The rows a rule receives from the per-file frontier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontierPlace {
    /// Rule owning this input or fault.
    pub rule: RuleOrdinal,
    /// Input in the owning plan.
    pub input: InputNumber,
}

/// A relation the host declared, by its place among the ones declared with the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostedNumber(u32);

/// An input of a plan's frontier, by its place among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InputNumber(usize);

/// A bound input's stable local position within one compiled consumer plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObservationBindingId(u32);

/// Stable position of a rule in the prepared program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleOrdinal(u32);

/// How a consumer needs to read a relation.
#[derive(Clone, Debug)]
pub enum Demand {
    /// Read the listed columns.
    Columns(ColumnSet),
    /// Only whether a row exists is needed.
    Exists,
    /// Rows matching one equality operand.
    Key {
        /// Column to read on this input.
        column: ColumnNumber,
        /// Value matched in the chosen column.
        key: CellWord,
    },
}

/// Ordered column ordinals requested from a producer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnSet(pub Box<[ColumnNumber]>);

/// Borrowed graph compiled for the rules and relations of one language.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct LogicalProgram<'p>(pub(crate) LogicalGraph<'p>);

/// Owned input descriptor mirroring [`PlanInput`] so a logical program can outlive its source `Plan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnedPlanInput {
    /// Per-file frontier crossing entry.
    Frontier(FrontierPlace),
    /// Host declaration table.
    Hosted(HostedNumber),
    /// Supplied alias input.
    Supplied(InputNumber),
    /// Earlier logical node.
    Node(PlanNodeId),
    /// Bound rule observation.
    Observation(BoundObservationPlace),
    /// Declared relation input.
    Relation(RelationInput),
    /// Catalog filled relation.
    Catalog {
        /// Input in the owning plan.
        input: RelationInput,
        /// Relation supplying these facts.
        relation: Relation,
        /// Position of this relation in the caller's input set.
        slot: Count,
    },
    /// Native tree reading with owned physical column projection.
    Tree {
        /// Relation supplying these facts.
        relation: RelationInput,
        /// Catalog identity used to resolve the native relation.
        catalog: Relation,
        /// Position of this relation in the caller's input set.
        slot: Count,
        /// Native tree traversal form.
        form: TreeForm,
        /// Physical column ordinals in projection order.
        columns: Box<[ColumnNumber]>,
    },
}

/// Declared capacity hint passed to [`crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort::reserve_logical`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogicalCapacity {
    /// Expected number of declared external inputs.
    pub sources: Count,
    /// Expected number of logical nodes.
    pub nodes: Count,
    /// Expected number of emitted rule outputs.
    pub emits: Count,
}

/// Owned declared input and schema pair inside [`OwnedLogicalGraph`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OwnedDeclaredSource {
    /// Owned external input descriptor.
    pub input: OwnedPlanInput,
    /// Admitted schema for `input`.
    pub shape: Shape,
}

/// Owned backing storage for [`OwnedLogicalProgram`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OwnedLogicalGraph {
    /// Owned operator calls in dense node order.
    pub calls: Vec<OperatorCall>,
    /// Owned per-node input lists in dense node order.
    pub node_inputs: Vec<Box<[OwnedPlanInput]>>,
    /// Per-node execution scope in dense node order.
    pub scopes: Vec<StepScope>,
    /// Owned declared external inputs and shapes.
    pub sources: Vec<OwnedDeclaredSource>,
    /// Emitted rule outputs.
    pub emits: Vec<RuleOutput>,
    /// Subject scope per node.
    pub subjects: Vec<SubjectScope>,
}

/// Borrowed per-node input slices backing a temporary [`LogicalProgram`] assembled from an
/// [`OwnedLogicalProgram`].
#[derive(Debug, PartialEq, Eq)]
pub struct BorrowedPlanLists<'p>(pub(crate) Vec<Vec<PlanInput<'p>>>);

/// Owned snapshot of a [`LogicalProgram`] allowing callers to compact or drop the source `Plan`
/// before invoking [`crate::prepare::interface::PrepareServicePort::prepare`].
#[derive(Debug, PartialEq, Eq)]
pub struct OwnedLogicalProgram(pub(crate) OwnedLogicalGraph);

/// Input and shape declared together by the plan author.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DeclaredInput<'p> {
    /// Provider or plan step supplying this input.
    pub source: PlanInput<'p>,
    /// Schema available before the first row is requested.
    pub shape: Shape,
}

/// The node and column a rule emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RuleOutput {
    /// Rule that owns the emitted rows.
    pub rule: RuleOrdinal,
    /// Node producing the rows.
    pub node: PlanNodeId,
    /// Column containing the emitted subject.
    pub column: ColumnNumber,
}

/// Mutable node declarations accumulated by the plan builder.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct LogicalGraph<'p> {
    /// Registered operator nodes in their numeric order.
    pub nodes: Vec<LogicalNode<'p>>,
    /// Input sources in the order seen by this node or logical plan.
    pub sources: Vec<DeclaredInput<'p>>,
    /// Output node and column declared for each rule.
    pub emits: Vec<RuleOutput>,
    /// Declared scope of each subject.
    pub subjects: Vec<SubjectScope>,
}

/// The immutable graph shared by all workers executing this program.
///
/// Only preparation can construct the graph and its validated metadata.
///
/// ```compile_fail,E0423
/// use ryo_operators::prepare::types::PreparedProgram;
/// fn forged() -> PreparedProgram { PreparedProgram(todo!()) }
/// ```
///
/// External callers cannot overwrite the graph through the tuple field.
///
/// ```compile_fail,E0616
/// use ryo_operators::prepare::types::PreparedProgram;
/// fn overwrite(plan: &mut PreparedProgram) { plan.0 = Default::default(); }
/// ```
///
/// The public contract offers no mutable view of the restored graph.
///
/// ```compile_fail,E0599
/// use ryo_operators::prepare::types::PreparedProgram;
/// fn edit(plan: &mut PreparedProgram) { let _ = plan.as_mut(); }
/// ```
#[derive(Default, Debug)]
pub struct PreparedProgram(BoundGraph);

/// Only preparation stages can borrow a program for mutation.
pub(crate) struct PreparingGraph<'a>(pub &'a mut BoundGraph);

/// Whether the logical program declared explicit rule emissions (`emit()`), making
/// `Consumers::Single` safe to release immediately after its sole consumer finishes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EmissionMode {
    /// Ad-hoc graph without declared emissions; retain intermediate tables in the file frame.
    #[default]
    AdHoc,
    /// Program declared explicit rule outputs; release single-consumer intermediates once read.
    Declared,
}

/// Key identifying one `(node, column)` target for precomputed partition-keyed subgraph lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PartitionTarget {
    /// Output node ID rooted by the closed partition-keyed subgraph.
    pub node: PlanNodeId,
    /// Output column carrying the partition key.
    pub column: ColumnNumber,
}

/// Precomputed static boundary metadata for a closed partition-keyed subgraph rooted at `(target, col)`.
#[derive(Clone, Debug)]
pub(crate) struct StaticPartitionEntry {
    /// Plan node ID of the boundary `Select` entry inside the closed subgraph.
    pub entry_id: PlanNodeId,
    /// Input ordinal of `entry_id` reading the partitioned boundary source.
    pub keyed_source: SourceOrdinal,
    /// Column on `keyed_source` restricted by the driving keys.
    pub keyed_col: ColumnNumber,
    /// External `Producer::Node` inputs read by the closed subgraph that must be ready first.
    pub external_nodes: Box<[PlanNodeId]>,
    /// All plan node IDs inside the closed subgraph (cleaned from `frame` and `known` on exit).
    pub subgraph_nodes: Box<[PlanNodeId]>,
}

/// Resolved node records and demand indexes shared by workers.
#[derive(Default, Debug)]
pub struct BoundGraph {
    /// Registered operator nodes in their numeric order.
    pub(crate) nodes: Vec<BoundNode>,
    /// Physical input columns required across rules.
    pub(crate) demands: Vec<InputDemand>,
    /// Physical demands by authored rule number, including sparse rule numbers.
    pub(crate) rule_demands: FxHashMap<RuleOrdinal, Vec<InputDemand>>,
    /// Rules whose output cannot be bound.
    pub(crate) refused: Vec<RuleFault>,
    /// Emission declaration mode governing single-consumer intermediate table release.
    pub(crate) emission: EmissionMode,
    /// Precomputed static closed partition-keyed subgraphs keyed by `PartitionTarget`.
    pub(crate) partition_subgraphs: FxHashMap<PartitionTarget, StaticPartitionEntry>,
    /// Compiled CSR single-pass syntax prefix program over `Base(Tree(Elements))` chains.
    pub(crate) prefix: SyntaxPrefixProgram,
    /// Active compilation scope identifier while `PrepareService::bind_steps` binds nodes.
    pub(crate) compile_scope: Option<CompileScopeId>,
}

/// Whether a subgraph includes an expensive graph or tree traversal operator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TraversalCost {
    /// No heavy traversal in this node or its upstream producers.
    #[default]
    Light,
    /// Contains a traversal (`Closure`, `Axis`, `Worklist`, etc.) whose evaluation is expensive.
    Heavy,
}

/// Whether a node outputs an unfiltered base/tree scan with high expected row count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ScanSelectivity {
    /// Filtered or selective output suitable as a short-circuit driver.
    #[default]
    Selective,
    /// Unfiltered base or tree scan; poor short-circuit driver.
    Unfiltered,
}

/// Whether evaluating this node or an upstream producer may raise a row or withheld fault.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FaultRisk {
    /// Subgraph is statically fault-free, so input evaluation order cannot alter fault behavior.
    #[default]
    Clean,
    /// Node or an upstream producer may fault; preserve written evaluation order.
    MayFault,
}

/// Whether all consumers of a node ignore duplicate row multiplicities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MultiplicityBlindness {
    /// At least one consumer or rule output may observe duplicate rows.
    #[default]
    Observing,
    /// Every direct consumer deduplicates immediately (`Project`, `Union`, `GroupOrdinal`, distinct count).
    BlindDirectDedup,
    /// Every downstream consumer ignores duplicates, and at least one expands/indexes rows before dedup.
    Blind,
}

/// Saturated upstream subgraph complexity weight used to order binary short-circuit joins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SubgraphWeight(pub u16);

/// 64-bit bitmask of `RelationInput` ordinals (`< 64`) feeding a node's upstream DAG.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RelationMask(pub u64);

/// Whether a node's upstream DAG depends on any `RelationInput` with ordinal `>= 64`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RelationOverflow {
    /// All upstream `RelationInput` ordinals fit inside `RelationMask`.
    #[default]
    Bounded,
    /// At least one upstream `RelationInput` has ordinal `>= 64`.
    Overflow,
}

/// Static set of `RelationInput` dependencies for invalidating cached stop decisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RelationDeps {
    /// Bitmask of upstream `RelationInput` ordinals `< 128`.
    pub mask: RelationMask,
    /// Whether any upstream `RelationInput` has ordinal `>= 128`.
    pub overflow: RelationOverflow,
}

/// Whether keyed partner restriction from a two-source `Select` can reach a heavy closed
/// partition-keyed subgraph (precomputed once at `prepare` time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ProbeReachability {
    /// No heavy closed partition-keyed subgraph is reachable through keyed pushdown.
    #[default]
    None,
    /// Node is a heavy closed partition subgraph or feeds one through pushable `Select`/`Antijoin`.
    HeavyPartition,
}

/// Bitmask of static stop checks applicable to a prepared node (precomputed once at `prepare` time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StopFlags(pub u8);

/// Precomputed upstream producer dependency rule for propagating known emptiness in O(1).
#[derive(Clone, Debug, Default)]
pub(crate) enum StopDeps {
    /// No upstream node emptiness can force this node empty.
    #[default]
    None,
    /// Empty if this single upstream node is empty.
    One(PlanNodeId),
    /// Empty if either of these two upstream nodes is empty.
    AnyTwo(PlanNodeId, PlanNodeId),
    /// Empty if any of these upstream nodes is empty (3 or more nodes).
    AnyMany(Box<[PlanNodeId]>),
    /// Empty only if every listed upstream node is empty (`Union` over node producers).
    AllOf(Box<[PlanNodeId]>),
}

/// Static evaluation profile used to order binary short-circuiting and file-key elision safely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NodeProfile {
    /// Subgraph contains an expensive graph/tree traversal (`Closure`, `Axis`, `Worklist`, etc.).
    pub heavy_traversal: TraversalCost,
    /// Relative structural weight of this node's upstream subgraph.
    pub subgraph_weight: SubgraphWeight,
    /// Node outputs an unfiltered base/tree scan (high row count, poor short-circuit driver).
    pub unfiltered_scan: ScanSelectivity,
    /// This node or any upstream producer may raise a row/withheld fault whose order matters.
    pub subgraph_may_fault: FaultRisk,
    /// Single-file cleanliness guarantee for `CellKind::File` key elision.
    pub file_domain: FileDomain,
    /// Whether every consumer of this node is provably blind to duplicate row multiplicity.
    pub multiplicity_blind: MultiplicityBlindness,
    /// Upstream `RelationInput` dependencies for per-relation stop-cache invalidation.
    pub relation_deps: RelationDeps,
    /// Whether keyed partner pushdown can reach a heavy closed partition-keyed subgraph.
    pub probe_reachable: ProbeReachability,
}

/// 64-bit hash key of a `Shape`'s column slice for deduplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct InternedShapeHash(pub u64);

/// Dense index into [`InternedShapes::shapes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InternedShapeIndex(pub usize);

/// Bucket of shape indices sharing one 64-bit column-slice hash.
#[derive(Debug)]
pub(crate) struct InternedShapeBucket {
    /// First shape index stored under this hash.
    pub first: InternedShapeIndex,
    /// Rare hash-collision overflow indices (stays unallocated on collision-free runs).
    pub extra: Vec<InternedShapeIndex>,
}

/// Deduplicates `Shape` handles by column slice without allocating per-shape keys.
#[derive(Debug, Default)]
pub(crate) struct InternedShapes {
    /// Deduplicated `Shape` handles in insertion order.
    pub shapes: Vec<Shape>,
    /// Index buckets keyed by 64-bit hash of the shape's column slice.
    pub buckets: FxHashMap<InternedShapeHash, InternedShapeBucket>,
}

/// Metadata for one numbered operator with resolved producer references.
#[derive(Debug)]
pub struct BoundNode {
    /// Immutable argument values for this operator.
    pub(crate) call: OperatorCall,
    /// Shared output schema.
    pub(crate) shape: Shape,
    /// Referenced upstream node IDs.
    pub(crate) inputs: Vec<PlanNodeId>,
    /// Input sources in the order seen by this node or logical plan.
    pub(crate) sources: Vec<BoundSource>,
    /// Subject scope bound for this node.
    pub(crate) scope: SubjectScope,
    /// Row-free presence, failure and column-origin information.
    pub(crate) summary: StepSummary,
    /// Whether exactly one reader can safely request a narrowed result.
    pub(crate) consumers: Consumers,
    /// Exact count of downstream consumers (operator inputs plus rule emissions) reading this node.
    pub(crate) consumer_count: Count,
    /// All sources in authored input order.
    pub(crate) producers: Vec<Producer>,
    /// Resolved schemas in producer order.
    pub(crate) source_shapes: Vec<Shape>,
    /// Shared prepared recipe when binding succeeds without actual rows.
    pub(crate) binding: Option<Arc<PreparedStep>>,
    /// First schema or dependency error discovered while binding.
    pub(crate) fault: Option<OperatorFault>,
    /// Worker phase in which this node may be evaluated.
    pub(crate) lifetime: StepScope,
    /// Static cost/selectivity/fault profile for short-circuit input ordering.
    pub(crate) profile: NodeProfile,
    /// Static bitmask of stop conditions applicable to this node.
    pub(crate) stop_flags: StopFlags,
    /// Precomputed upstream producer dependency rule for checking stop conditions in O(1).
    pub(crate) stop_deps: StopDeps,
}

/// Graph requests and emitted findings may each retain a prepared node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Consumers {
    /// No node or rule requests this result.
    Unused,
    /// A sole consumer can restrict its input.
    Single,
    /// Multiple readers may independently need the complete result.
    Shared,
}

/// Runtime source kept by a worker graph, without borrowing the input plan.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Producer {
    /// Pull another operator in this prepared graph.
    Node(PlanNodeId),
    /// Borrow or fill relation rows through the worker input.
    Relation(RelationInput),
    /// Read the current rule frontier.
    Frontier(FrontierPlace),
    /// Read rows owned by the hosted provider.
    Hosted(HostedNumber),
    /// Read rows passed to the current invocation.
    Supplied(InputNumber),
    /// Read the bound observation at its declared place.
    Observation(BoundObservationPlace),
}

/// Borrowed result of inspecting whether a prepared node is a `Select` call.
#[derive(Clone, Copy, Debug)]
pub enum SelectCall<'a> {
    /// Node is a `Select` call carrying these arguments.
    Select(&'a SelectArguments),
    /// Node is any non-`Select` operator call.
    Other,
}

/// Public facts for a node in a bound plan. The node identifier must belong to that plan.
#[derive(Debug)]
pub struct PreparedNode<'a> {
    /// Call selected during preparation.
    pub call: &'a OperatorCall,
    /// Shape produced by the call.
    pub shape: &'a Shape,
    /// Scope of the storage for this node.
    pub scope: StepScope,
    /// Inputs from previous nodes in written order.
    pub inputs: &'a [PlanNodeId],
    /// All inputs, including native providers.
    pub sources: &'a [BoundSource],
    /// Static screen facts, including the early-exit gate.
    pub summary: &'a StepSummary,
    /// Restriction applied when admitting rows.
    pub subject_scope: SubjectScope,
}

/// Direct relation identities paired with the producers of one node.
#[derive(Debug)]
pub struct RelationInputs<'a>(pub(crate) Zip<Iter<'a, Producer>, Iter<'a, BoundSource>>);

/// Input requirements and rejected rules for one bound graph.
#[derive(Debug)]
pub struct PreparedOverview<'a> {
    /// Original input requirements in visitation order.
    pub demands: &'a [InputDemand],
    /// Rules rejected during preparation.
    pub refused: &'a [RuleFault],
    /// Upper bound on valid node ordinals.
    pub node_count: Count,
}

/// Input requirements for one rule, empty when the rule has no demands.
#[derive(Debug)]
pub struct RuleDemands<'a>(pub &'a [InputDemand]);

/// Inspect the operator and its parameters without taking ownership of the bound node.
impl AsRef<OperatorCall> for BoundNode {
    fn as_ref(&self) -> &OperatorCall {
        &self.call
    }
}

/// Deferred admission faults recorded per plan node during graph construction.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdmissionFaults(pub FxHashMap<PlanNodeId, OperatorFault>);

impl core::ops::Deref for AdmissionFaults {
    type Target = FxHashMap<PlanNodeId, OperatorFault>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for AdmissionFaults {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<PlanNodeId, OperatorFault>> for AdmissionFaults {
    fn from(value: FxHashMap<PlanNodeId, OperatorFault>) -> Self {
        Self(value)
    }
}

/// Conservative literal screening tests collected for one selection step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepTests(pub Vec<StepTest>);

impl core::ops::Deref for StepTests {
    type Target = Vec<StepTest>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for StepTests {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<StepTest>> for StepTests {
    fn from(value: Vec<StepTest>) -> Self {
        Self(value)
    }
}

impl From<StepTests> for Vec<StepTest> {
    fn from(value: StepTests) -> Self {
        value.0
    }
}

impl AsRef<[StepTest]> for StepTests {
    fn as_ref(&self) -> &[StepTest] {
        &self.0
    }
}
