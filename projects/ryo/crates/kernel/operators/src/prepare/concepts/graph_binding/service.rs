//! Bind public graph inputs to their shapes, consumers, and admission faults.
use super::interface::GraphBindingServicePort;
use crate::compare::types::{Comparator, PlanExpression};
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operands::types::{CountMark, CountedRows, FileDomain, RowCondition};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::interface::DemandsServicePort;
use crate::prepare::types::PreparingGraph;
use crate::prepare::types::{
    BoundNode, BoundSource, Consumers, EmissionMode, FaultRisk, InternedShapeBucket,
    InternedShapeHash, InternedShapeIndex, InternedShapes, LogicalProgram, MultiplicityBlindness,
    NodeProfile, PlanInput, PreparedProgram, ProbeReachability, Producer, RelationDeps,
    RelationMask, RelationOverflow, RowFailure, ScanSelectivity, StepScope, StopDeps, StopFlags,
    SubgraphWeight, TraversalCost,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use rustc_hash::{FxHashSet, FxHasher};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::RowScope;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::collections::hash_map::Entry;
use std::hash::{Hash as _, Hasher as _};

/// Translate a borrowed plan source to the owned reference kept by a worker.
fn producer(source: PlanInput<'_>) -> Producer {
    match source {
        PlanInput::Node(node) => Producer::Node(node),
        PlanInput::Catalog { input, .. } | PlanInput::Relation(input) => Producer::Relation(input),
        PlanInput::Tree(tree) => Producer::Relation(tree.relation),
        PlanInput::Frontier(place) => Producer::Frontier(place),
        PlanInput::Hosted(number) => Producer::Hosted(number),
        PlanInput::Supplied(number) => Producer::Supplied(number),
        PlanInput::Observation(place) => Producer::Observation(place),
    }
}

/// Record the public identity of an input without borrowing its plan.
fn source_description(input: PlanInput<'_>) -> BoundSource {
    match input {
        PlanInput::Node(node) => BoundSource::Node(node),
        PlanInput::Catalog { relation, slot, .. } => BoundSource::Catalog { relation, slot },
        PlanInput::Tree(tree) => BoundSource::Tree {
            relation: tree.catalog,
            slot: tree.slot,
            form: tree.form,
            columns: tree.columns.into(),
        },
        PlanInput::Frontier(_)
        | PlanInput::Hosted(_)
        | PlanInput::Supplied(_)
        | PlanInput::Observation(_)
        | PlanInput::Relation(_) => BoundSource::Other,
    }
}

/// Borrow an input schema, propagating its original refusal.
fn source_shape<'a>(
    source: PlanInput<'_>,
    graph: &'a PreparedProgram,
    logical: &'a LogicalProgram<'_>,
) -> Result<&'a Shape, OperatorFault> {
    if let PlanInput::Node(node) = source {
        let bound = graph
            .as_ref()
            .nodes
            .get(NodeAddress::from(node).0)
            .ok_or(OperatorFault::MissingInput)?;
        return match &bound.fault {
            Some(fault) => Err(fault.clone()),
            None => Ok(&bound.shape),
        };
    }
    logical
        .0
        .sources
        .iter()
        .find(|input| input.source == source)
        .map(|input| &input.shape)
        .ok_or(OperatorFault::MissingInput)
}

/// Whether `expr` consists solely of cross-source column equality conjuncts with no single-source filter.
fn is_pure_equijoin_condition(expr: &PlanExpression) -> Presence {
    match expr {
        PlanExpression::And(pair) => {
            if is_pure_equijoin_condition(&pair.left) == Presence::Present
                && is_pure_equijoin_condition(&pair.right) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        PlanExpression::Compare(cmp)
            if cmp.comparator == Comparator::Equal
                && matches!(
                    (cmp.left.as_ref(), cmp.right.as_ref()),
                    (PlanExpression::Column(lhs), PlanExpression::Column(rhs))
                        if lhs.alias != rhs.alias
                ) =>
        {
            Presence::Present
        }
        PlanExpression::Column(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(_)
        | PlanExpression::Compare(_)
        | PlanExpression::Not(_)
        | PlanExpression::Or(_)
        | PlanExpression::In(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::List(_)
        | PlanExpression::Call(_) => Presence::Absent,
    }
}

/// Whether `call` passes through an unfiltered base/tree scan without selective filtering.
fn is_unfiltered_scan(
    call: &OperatorCall,
    inputs: &[PlanInput<'_>],
    graph: &PreparedProgram,
) -> ScanSelectivity {
    let input_is_unfiltered = |input: PlanInput<'_>| match input {
        PlanInput::Tree(_) | PlanInput::Catalog { .. } | PlanInput::Relation(_) => true,
        PlanInput::Node(id) => graph
            .as_ref()
            .nodes
            .get(NodeAddress::from(id).0)
            .is_some_and(|up| up.profile.unfiltered_scan == ScanSelectivity::Unfiltered),
        PlanInput::Frontier(_)
        | PlanInput::Hosted(_)
        | PlanInput::Supplied(_)
        | PlanInput::Observation(_) => false,
    };
    let unfiltered = match call {
        OperatorCall::Base(_)
        | OperatorCall::Project(_)
        | OperatorCall::Order(_)
        | OperatorCall::Extend(_) => inputs.first().copied().is_some_and(input_is_unfiltered),
        OperatorCall::Select(args)
            if inputs.len() == 1 && matches!(args.condition, RowCondition::Every) =>
        {
            inputs.first().copied().is_some_and(input_is_unfiltered)
        }
        OperatorCall::Select(args)
            if inputs.len() == 2
                && match &args.condition {
                    RowCondition::Every => true,
                    RowCondition::Tested(expr) => {
                        is_pure_equijoin_condition(expr.as_ref()) == Presence::Present
                    }
                } =>
        {
            inputs.iter().copied().all(input_is_unfiltered)
        }
        OperatorCall::Select(_)
        | OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => false,
    };
    if unfiltered {
        ScanSelectivity::Unfiltered
    } else {
        ScanSelectivity::Selective
    }
}

/// Combined traversal and structural weight derived for one bound node.
struct SubgraphProfile {
    /// Whether this node or an upstream producer runs a heavy graph/tree traversal.
    heavy_traversal: TraversalCost,
    /// Saturated structural weight of this node's upstream subgraph.
    subgraph_weight: SubgraphWeight,
}

/// Per-operator structural cost contribution for unique-DAG subgraph weight estimation.
fn operator_self_weight(call: &OperatorCall, input_count: Count) -> SubgraphWeight {
    let weight = if matches!(
        call,
        OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Worklist(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Axis(_)
    ) {
        8
    } else if matches!(
        call,
        OperatorCall::Antijoin(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
    ) {
        4
    } else if usize::from(input_count) > 1 {
        2
    } else {
        1
    };
    SubgraphWeight(weight)
}

/// Classify the static structural weight of `call` over unique upstream DAG nodes (preventing
/// exponential inflation on shared diamonds).
fn compute_subgraph_cost(
    call: &OperatorCall,
    inputs: &[PlanInput<'_>],
    graph: &PreparedProgram,
) -> SubgraphProfile {
    const MAX_WALKED_NODES: usize = 256;
    let is_heavy_op = matches!(
        call,
        OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Worklist(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Axis(_)
    );
    let upstream_heavy = inputs.iter().any(|input| {
        matches!(input, PlanInput::Node(id)
        if graph
            .as_ref()
            .nodes
            .get(NodeAddress::from(*id).0)
            .is_some_and(|up| {
                up.profile.heavy_traversal == TraversalCost::Heavy
            }))
    });
    let mut total_weight = operator_self_weight(call, inputs.len().into()).0;
    let mut visited = FxHashSet::default();
    let mut stack = Vec::new();
    for input in inputs {
        if let PlanInput::Node(id) = *input
            && visited.insert(id)
        {
            stack.push(id);
        }
    }
    while let Some(id) = stack.pop() {
        let Some(up) = graph.as_ref().nodes.get(NodeAddress::from(id).0) else {
            continue;
        };
        total_weight = total_weight
            .saturating_add(operator_self_weight(&up.call, up.producers.len().into()).0);
        if visited.len() >= MAX_WALKED_NODES {
            continue;
        }
        for &up_in in &up.inputs {
            if visited.len() < MAX_WALKED_NODES && visited.insert(up_in) {
                stack.push(up_in);
            }
        }
    }
    SubgraphProfile {
        heavy_traversal: if is_heavy_op || upstream_heavy {
            TraversalCost::Heavy
        } else {
            TraversalCost::Light
        },
        subgraph_weight: SubgraphWeight(total_weight),
    }
}

/// Compute the bitmask of upstream `RelationInput` dependencies feeding `inputs`.
fn compute_relation_deps(inputs: &[PlanInput<'_>], graph: &PreparedProgram) -> RelationDeps {
    let mut rel_mask: u64 = 0;
    let mut rel_overflow = RelationOverflow::Bounded;
    for input in inputs {
        match *input {
            PlanInput::Catalog { input: rel, .. } | PlanInput::Relation(rel) => {
                let ord = u32::from(rel);
                if ord < u64::BITS {
                    rel_mask |= 1_u64 << ord;
                } else {
                    rel_overflow = RelationOverflow::Overflow;
                }
            }
            PlanInput::Tree(tree) => {
                let ord = u32::from(tree.relation);
                if ord < u64::BITS {
                    rel_mask |= 1_u64 << ord;
                } else {
                    rel_overflow = RelationOverflow::Overflow;
                }
            }
            PlanInput::Node(id) => {
                if let Some(up) = graph.as_ref().nodes.get(NodeAddress::from(id).0) {
                    rel_mask |= up.profile.relation_deps.mask.0;
                    if up.profile.relation_deps.overflow == RelationOverflow::Overflow {
                        rel_overflow = RelationOverflow::Overflow;
                    }
                }
            }
            PlanInput::Frontier(_)
            | PlanInput::Hosted(_)
            | PlanInput::Supplied(_)
            | PlanInput::Observation(_) => {}
        }
    }
    RelationDeps {
        mask: RelationMask(rel_mask),
        overflow: rel_overflow,
    }
}

/// Compute the static evaluation profile for `call` from already-bound upstream node profiles.
fn compute_node_profile(
    call: &OperatorCall,
    inputs: &[PlanInput<'_>],
    file_domain: FileDomain,
    fault: Option<&OperatorFault>,
    fails: &RowFailure,
    graph: &PreparedProgram,
) -> NodeProfile {
    let SubgraphProfile {
        heavy_traversal,
        subgraph_weight,
    } = compute_subgraph_cost(call, inputs, graph);
    let unfiltered_scan = is_unfiltered_scan(call, inputs, graph);
    let subgraph_may_fault = fault.is_some()
        || !matches!(fails, RowFailure::Never)
        || inputs.iter().any(|input| match input {
            PlanInput::Node(id) => graph
                .as_ref()
                .nodes
                .get(NodeAddress::from(*id).0)
                .is_none_or(|up| up.profile.subgraph_may_fault == FaultRisk::MayFault),
            PlanInput::Hosted(_) => true,
            PlanInput::Tree(_)
            | PlanInput::Catalog { .. }
            | PlanInput::Relation(_)
            | PlanInput::Frontier(_)
            | PlanInput::Supplied(_)
            | PlanInput::Observation(_) => false,
        });
    let relation_deps = compute_relation_deps(inputs, graph);
    NodeProfile {
        heavy_traversal,
        subgraph_weight,
        unfiltered_scan,
        subgraph_may_fault: if subgraph_may_fault {
            FaultRisk::MayFault
        } else {
            FaultRisk::Clean
        },
        file_domain,
        multiplicity_blind: MultiplicityBlindness::Observing,
        relation_deps,
        probe_reachable: ProbeReachability::None,
    }
}

/// Bind graph inputs using the selected relation catalog.
pub(super) struct GraphBindingService<I, C, K, D> {
    /// Records planning operations for this worker.
    instruments: I,
    /// Resolves the file scope of catalog relations.
    catalog: C,
    /// Resolve schemas with the kernels that will bind the recipes.
    kernels: K,
    /// Summarize nodes and collect demands with the same policy.
    demands: D,
}
impl<I: Instruments, C, K, D> GraphBindingService<I, C, K, D> {
    /// Install the selected planning dependencies.
    pub(super) fn new(kernels: K, demands: D, catalog: C, instruments: I) -> Self {
        Self {
            instruments,
            catalog,
            kernels,
            demands,
        }
    }
}
impl<I, C: CatalogServicePort, K, D> GraphBindingService<I, C, K, D> {
    /// Only known file-local catalog rows, trees and clean producers qualify.
    fn file_local_inputs(
        &self,
        scope: StepScope,
        inputs: &[PlanInput<'_>],
        graph: &PreparedProgram,
    ) -> FileDomain {
        if scope == StepScope::PerFile
            && !inputs.is_empty()
            && inputs.iter().all(|input| match input {
                PlanInput::Tree(_) => true,
                PlanInput::Catalog { relation, .. } => {
                    self.catalog.scope_of(*relation) == RowScope::File
                }
                PlanInput::Node(id) => graph
                    .as_ref()
                    .nodes
                    .get(NodeAddress::from(*id).0)
                    .is_some_and(|up| up.profile.file_domain == FileDomain::SingleFileClean),
                PlanInput::Relation(_)
                | PlanInput::Frontier(_)
                | PlanInput::Hosted(_)
                | PlanInput::Supplied(_)
                | PlanInput::Observation(_) => false,
            })
        {
            FileDomain::SingleFileClean
        } else {
            FileDomain::General
        }
    }
}

impl<
    I: Instruments,
    C: CatalogServicePort + Sync,
    K: KernelPrepareServicePort,
    D: DemandsServicePort,
> GraphBindingServicePort for GraphBindingService<I, C, K, D>
{
    fn kernels(&self) -> &impl KernelPrepareServicePort {
        &self.kernels
    }
    fn demands(&self) -> &impl DemandsServicePort {
        &self.demands
    }
    fn build_graph(
        &self,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::build_graph)).into(),
            || {
                validate_ordinals(logical)?;
                let mut graph = PreparedProgram::default();
                PreparingGraph::from(&mut graph)
                    .0
                    .nodes
                    .reserve_exact(logical.0.nodes.len());
                PreparingGraph::from(&mut graph).0.emission = if logical.0.emits.is_empty() {
                    EmissionMode::AdHoc
                } else {
                    EmissionMode::Declared
                };
                let mut interned_shapes = InternedShapes::default();
                let empty_shape = intern_shape(&mut interned_shapes, Shape::from(Vec::new()));
                for (node, scope) in logical.0.nodes.iter().zip(&logical.0.subjects) {
                    let sources = node
                        .inputs
                        .0
                        .iter()
                        .copied()
                        .map(|input| source_shape(input, &graph, logical))
                        .collect::<Result<Vec<_>, _>>();
                    // Retain every resolved input when the call itself fails. A missing
                    // source instead invalidates the entire input list and its consumers.
                    let (source_shapes, output, fault) = match sources {
                        Ok(inputs) => match self.kernels.shape_of(node.call, &inputs) {
                            Ok(shape) => (inputs, intern_shape(&mut interned_shapes, shape), None),
                            Err(fault) => (inputs, empty_shape.clone(), Some(fault)),
                        },
                        Err(fault) => (Vec::new(), empty_shape.clone(), Some(fault)),
                    };
                    let summary = self.demands.describe(
                        node.call,
                        &source_shapes,
                        &output,
                        node.scope,
                        symbols,
                    );
                    let file_domain = self.file_local_inputs(node.scope, node.inputs.0, &graph);
                    let profile = compute_node_profile(
                        node.call,
                        node.inputs.0,
                        file_domain,
                        fault.as_ref(),
                        &summary.fails,
                        &graph,
                    );
                    let mut node_inputs = Vec::new();
                    for source in node.inputs.0 {
                        if let PlanInput::Node(id) = source {
                            node_inputs.push(*id);
                        }
                    }
                    let owned_source_shapes = source_shapes
                        .into_iter()
                        .map(|shape_ref| intern_shape(&mut interned_shapes, shape_ref.clone()))
                        .collect();
                    PreparingGraph::from(&mut graph).0.nodes.push(BoundNode {
                        call: node.call.clone(),
                        summary,
                        shape: output,
                        inputs: node_inputs,
                        sources: node
                            .inputs
                            .0
                            .iter()
                            .copied()
                            .map(source_description)
                            .collect(),
                        scope: *scope,
                        consumers: Consumers::Unused,
                        consumer_count: Count::from(0),
                        producers: node.inputs.0.iter().copied().map(producer).collect(),
                        lifetime: node.scope,
                        source_shapes: owned_source_shapes,
                        binding: None,
                        fault,
                        profile,
                        stop_flags: StopFlags(0_u8),
                        stop_deps: StopDeps::None,
                    });
                }
                count_consumers(&mut graph, logical)?;
                compute_multiplicity_blindness(&mut graph, logical);
                Ok(graph)
            },
        )
    }
}

/// Whether a node is directly emitted by at least one rule output.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NodeEmission {
    /// Only read by internal operator nodes.
    Internal,
    /// Directly emitted as a rule output.
    Emitted,
}

/// One downstream consumer edge referencing a producer node at an input ordinal.
#[derive(Clone, Copy)]
struct ConsumerEdge {
    /// Consumer plan node reading the producer.
    consumer: PlanNodeId,
    /// Input ordinal on `consumer` at which the producer is read.
    ordinal: SourceOrdinal,
}

/// Classify whether `consumer` ignores duplicate rows received on input `ordinal`.
fn consumer_multiplicity_view(
    consumer: &BoundNode,
    ordinal: SourceOrdinal,
) -> MultiplicityBlindness {
    let ord = usize::from(ordinal);
    match &consumer.call {
        OperatorCall::Antijoin(_) if ord == 1 => MultiplicityBlindness::Blind,
        OperatorCall::Union(_) | OperatorCall::Project(_) | OperatorCall::GroupOrdinal(_) => {
            MultiplicityBlindness::BlindDirectDedup
        }
        OperatorCall::GroupCount(args) if matches!(&args.distinct, CountedRows::Distinct(col) if !col.as_ref().is_empty()) => {
            MultiplicityBlindness::BlindDirectDedup
        }
        OperatorCall::Select(args) if args.count != CountMark::Counted => {
            match consumer.profile.multiplicity_blind {
                MultiplicityBlindness::Observing => MultiplicityBlindness::Observing,
                MultiplicityBlindness::BlindDirectDedup if consumer.producers.len() <= 1 => {
                    MultiplicityBlindness::BlindDirectDedup
                }
                MultiplicityBlindness::BlindDirectDedup | MultiplicityBlindness::Blind => {
                    MultiplicityBlindness::Blind
                }
            }
        }
        OperatorCall::Axis(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Capture(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::FitsRendered(_)
            if ord == 0 =>
        {
            match consumer.profile.multiplicity_blind {
                MultiplicityBlindness::Observing => MultiplicityBlindness::Observing,
                MultiplicityBlindness::BlindDirectDedup | MultiplicityBlindness::Blind => {
                    MultiplicityBlindness::Blind
                }
            }
        }
        OperatorCall::Antijoin(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::Extend(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
            if ord == 0 =>
        {
            consumer.profile.multiplicity_blind
        }
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Select(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => MultiplicityBlindness::Observing,
    }
}

/// Propagate `MultiplicityBlindness` backwards across declared-emission graphs.
fn compute_multiplicity_blindness(graph: &mut PreparedProgram, logical: &LogicalProgram<'_>) {
    if EmissionMode::from(&*graph) != EmissionMode::Declared {
        return;
    }
    let count = graph.as_ref().nodes.len();
    let mut emitted = vec![NodeEmission::Internal; count];
    for output in &logical.0.emits {
        if let Some(slot) = emitted.get_mut(NodeAddress::from(output.node).0) {
            *slot = NodeEmission::Emitted;
        }
    }
    let mut edges: Vec<Vec<ConsumerEdge>> = vec![Vec::new(); count];
    for (consumer_idx, node) in graph.as_ref().nodes.iter().enumerate() {
        let Ok(consumer_u32) = u32::try_from(consumer_idx) else {
            continue;
        };
        let consumer = PlanNodeId::from(consumer_u32);
        for (ord, producer) in node.producers.iter().enumerate() {
            if let Producer::Node(up_id) = producer
                && let Some(list) = edges.get_mut(NodeAddress::from(*up_id).0)
            {
                list.push(ConsumerEdge {
                    consumer,
                    ordinal: SourceOrdinal::from(ord),
                });
            }
        }
    }
    let nodes = &mut PreparingGraph::from(&mut *graph).0.nodes;
    for index in (0..count).rev() {
        if emitted.get(index) != Some(&NodeEmission::Internal) {
            continue;
        }
        let Some(readers) = edges.get(index) else {
            continue;
        };
        if readers.is_empty() {
            continue;
        }
        let mut combined = MultiplicityBlindness::BlindDirectDedup;
        for edge in readers {
            let view = nodes
                .get(NodeAddress::from(edge.consumer).0)
                .map_or(MultiplicityBlindness::Observing, |consumer| {
                    consumer_multiplicity_view(consumer, edge.ordinal)
                });
            match view {
                MultiplicityBlindness::Observing => {
                    combined = MultiplicityBlindness::Observing;
                    break;
                }
                MultiplicityBlindness::Blind => {
                    combined = MultiplicityBlindness::Blind;
                }
                MultiplicityBlindness::BlindDirectDedup => {}
            }
        }
        if combined != MultiplicityBlindness::Observing
            && let Some(node) = nodes.get_mut(index)
        {
            node.profile.multiplicity_blind = combined;
        }
    }
}

/// Record whether each node in `graph` is unused, single-consumer, or shared.
fn count_consumers(
    graph: &mut PreparedProgram,
    logical: &LogicalProgram<'_>,
) -> Result<(), OperatorFault> {
    let readers = logical
        .0
        .nodes
        .iter()
        .flat_map(|node| node.inputs.0.iter())
        .filter_map(|input| {
            if let PlanInput::Node(id) = input {
                Some(id)
            } else {
                None
            }
        })
        .chain(logical.0.emits.iter().map(|output| &output.node));
    for id in readers {
        let node = PreparingGraph::from(&mut *graph)
            .0
            .nodes
            .get_mut(NodeAddress::from(*id).0)
            .ok_or(OperatorFault::MissingInput)?;
        node.consumer_count = Count::from(usize::from(node.consumer_count) + 1);
        node.consumers = match node.consumers {
            Consumers::Unused => Consumers::Single,
            Consumers::Single | Consumers::Shared => Consumers::Shared,
        };
    }
    Ok(())
}

/// A producer must precede its consumer and every emitted node must exist.
fn validate_ordinals(logical: &LogicalProgram<'_>) -> Result<(), OperatorFault> {
    if logical.0.nodes.iter().enumerate().any(|(ordinal, node)| {
        node.inputs
            .0
            .iter()
            .any(|input| matches!(input,PlanInput::Node(id) if NodeAddress::from(*id).0 >= ordinal))
    }) || logical
        .0
        .emits
        .iter()
        .any(|output| NodeAddress::from(output.node).0 >= logical.0.nodes.len())
    {
        return Err(OperatorFault::WrongOperation);
    }
    Ok(())
}

/// Deduplicate an owned `Shape` against `interned` so identical shapes share one `Arc`.
fn intern_shape(interned: &mut InternedShapes, shape: Shape) -> Shape {
    let cols = shape.as_ref();
    let mut hasher = FxHasher::default();
    cols.hash(&mut hasher);
    let key = InternedShapeHash(hasher.finish());
    if let Some(bucket) = interned.buckets.get(&key) {
        for idx in std::iter::once(bucket.first).chain(bucket.extra.iter().copied()) {
            if let Some(existing) = interned.shapes.get(idx.0)
                && existing.as_ref() == cols
            {
                return existing.clone();
            }
        }
    }
    let idx = InternedShapeIndex(interned.shapes.len());
    interned.shapes.push(shape.clone());
    match interned.buckets.entry(key) {
        Entry::Vacant(slot) => {
            let _bucket = slot.insert(InternedShapeBucket {
                first: idx,
                extra: Vec::new(),
            });
        }
        Entry::Occupied(mut slot) => {
            slot.get_mut().extra.push(idx);
        }
    }
    shape
}
