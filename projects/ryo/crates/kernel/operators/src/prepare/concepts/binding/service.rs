//! Bind public graph inputs to their shapes, consumers, and admission faults.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::collections::operators::interface::OperatorShape;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::{intern_shape, plan_index};
use crate::prepare::types::{
    BoundNode, BoundSource, Consumers, InputNumber, InputSet, LogicalProgram, NodeProfile,
    PlanInput, PlanNodeId, PreparedProgram, Producer, RowFailure,
};
use rustc_hash::FxHashMap;
use ryo_symbols::Intern;
use ryo_table::Shape;
use std::sync::Arc;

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
            .get(plan_index(node).0)
            .ok_or(OperatorFault::MissingInput)?;
        return match &bound.fault {
            Some(fault) => Err(fault.clone()),
            None => Ok(&bound.shape),
        };
    }
    logical
        .as_ref()
        .sources
        .iter()
        .find(|input| input.source == source)
        .map(|input| &input.shape)
        .ok_or(OperatorFault::MissingInput)
}

/// Whether `call` passes through an unfiltered base/tree scan without selective filtering.
fn is_unfiltered_scan(
    call: &OperatorCall,
    inputs: &[PlanInput<'_>],
    graph: &PreparedProgram,
) -> crate::prepare::types::ScanSelectivity {
    use crate::operator_catalog::concepts::arguments::types::RowCondition;
    use crate::prepare::types::ScanSelectivity;
    let input_is_unfiltered = |input: PlanInput<'_>| match input {
        PlanInput::Tree(_) | PlanInput::Catalog { .. } | PlanInput::Relation(_) => true,
        PlanInput::Node(id) => graph
            .as_ref()
            .nodes
            .get(plan_index(id).0)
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
    heavy_traversal: crate::prepare::types::TraversalCost,
    /// Saturated structural weight of this node's upstream subgraph.
    subgraph_weight: crate::prepare::types::SubgraphWeight,
}

/// Per-operator structural cost contribution for unique-DAG subgraph weight estimation.
fn operator_self_weight(
    call: &OperatorCall,
    input_count: ryo_table::Count,
) -> crate::prepare::types::SubgraphWeight {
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
    crate::prepare::types::SubgraphWeight(weight)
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
            .get(plan_index(*id).0)
            .is_some_and(|up| {
                up.profile.heavy_traversal == crate::prepare::types::TraversalCost::Heavy
            }))
    });
    let mut total_weight = operator_self_weight(call, inputs.len().into()).0;
    let mut visited = rustc_hash::FxHashSet::default();
    let mut stack = Vec::new();
    for input in inputs {
        if let PlanInput::Node(id) = *input
            && visited.insert(id)
        {
            stack.push(id);
        }
    }
    while let Some(id) = stack.pop() {
        let Some(up) = graph.as_ref().nodes.get(plan_index(id).0) else {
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
            crate::prepare::types::TraversalCost::Heavy
        } else {
            crate::prepare::types::TraversalCost::Light
        },
        subgraph_weight: crate::prepare::types::SubgraphWeight(total_weight),
    }
}

/// Compute the bitmask of upstream `RelationInput` dependencies feeding `inputs`.
fn compute_relation_deps(
    inputs: &[PlanInput<'_>],
    graph: &PreparedProgram,
) -> crate::prepare::types::RelationDeps {
    use crate::prepare::types::{RelationDeps, RelationMask, RelationOverflow};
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
                if let Some(up) = graph.as_ref().nodes.get(plan_index(id).0) {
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
    scope: crate::prepare::types::StepScope,
    fault: Option<&OperatorFault>,
    fails: &RowFailure,
    graph: &PreparedProgram,
) -> NodeProfile {
    use crate::operator_catalog::concepts::arguments::types::FileDomain;
    use ryo_relations::Catalog as _;
    let SubgraphProfile {
        heavy_traversal,
        subgraph_weight,
    } = compute_subgraph_cost(call, inputs, graph);
    let unfiltered_scan = is_unfiltered_scan(call, inputs, graph);
    let is_clean = scope == crate::prepare::types::StepScope::PerFile
        && !inputs.is_empty()
        && inputs.iter().all(|input| match input {
            PlanInput::Tree(_) => true,
            PlanInput::Catalog { relation, .. } => {
                ryo_relations::CatalogService.scope_of(*relation) == ryo_relations::RowScope::File
            }
            PlanInput::Node(id) => graph
                .as_ref()
                .nodes
                .get(plan_index(*id).0)
                .is_some_and(|up| up.profile.file_domain == FileDomain::SingleFileClean),
            PlanInput::Relation(_)
            | PlanInput::Frontier(_)
            | PlanInput::Hosted(_)
            | PlanInput::Supplied(_)
            | PlanInput::Observation(_) => false,
        });
    let subgraph_may_fault = fault.is_some()
        || !matches!(fails, RowFailure::Never)
        || inputs.iter().any(|input| match input {
            PlanInput::Node(id) => graph
                .as_ref()
                .nodes
                .get(plan_index(*id).0)
                .is_none_or(|up| {
                    up.profile.subgraph_may_fault == crate::prepare::types::FaultRisk::MayFault
                }),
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
            crate::prepare::types::FaultRisk::MayFault
        } else {
            crate::prepare::types::FaultRisk::Clean
        },
        file_domain: if is_clean {
            FileDomain::SingleFileClean
        } else {
            FileDomain::General
        },
        multiplicity_blind: crate::prepare::types::MultiplicityBlindness::Observing,
        relation_deps,
        probe_reachable: crate::prepare::types::ProbeReachability::None,
    }
}

impl<Owner: OperationInstruments + OperatorShape<OperatorCall>> super::interface::GraphBinding
    for Owner
{
    fn build_graph(
        &self,
        logical: &LogicalProgram<'_>,
        symbols: &mut impl Intern,
    ) -> Result<PreparedProgram, OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::build_graph)).into(),
            || {
                validate_ordinals(logical)?;
                let mut graph = PreparedProgram::default();
                graph
                    .as_mut()
                    .nodes
                    .reserve_exact(logical.as_ref().nodes.len());
                graph.as_mut().emission = if logical.as_ref().emits.is_empty() {
                    crate::prepare::types::EmissionMode::AdHoc
                } else {
                    crate::prepare::types::EmissionMode::Declared
                };
                let mut interned_shapes = crate::prepare::types::InternedShapes::default();
                let empty_shape = intern_shape(&mut interned_shapes, Shape::from(Vec::new()));
                for (node, scope) in logical
                    .as_ref()
                    .nodes
                    .iter()
                    .zip(&logical.as_ref().subjects)
                {
                    let sources = node
                        .inputs
                        .0
                        .iter()
                        .copied()
                        .map(|input| source_shape(input, &graph, logical))
                        .collect::<Result<Vec<_>, _>>();
                    let shape = sources
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|inputs| self.shape_of(node.call, inputs));
                    let (output, fault) = match shape {
                        Ok(shape) => (intern_shape(&mut interned_shapes, shape), None),
                        Err(fault) => (empty_shape.clone(), Some(fault)),
                    };
                    let source_shapes = sources.unwrap_or_default();
                    let summary = crate::prepare::concepts::demands::service::describe(
                        node.call,
                        &source_shapes,
                        &output,
                        node.scope,
                        symbols,
                    );
                    let profile = compute_node_profile(
                        node.call,
                        node.inputs.0,
                        node.scope,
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
                    graph.as_mut().nodes.push(BoundNode {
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
                        consumer_count: ryo_table::Count::from(0),
                        producers: node.inputs.0.iter().copied().map(producer).collect(),
                        lifetime: node.scope,
                        source_shapes: owned_source_shapes,
                        binding: None,
                        fault,
                        profile,
                        stop_flags: crate::prepare::types::StopFlags(0_u8),
                        stop_deps: crate::prepare::types::StopDeps::None,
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
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
}

/// Classify whether `consumer` ignores duplicate rows received on input `ordinal`.
fn consumer_multiplicity_view(
    consumer: &BoundNode,
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> crate::prepare::types::MultiplicityBlindness {
    use crate::operator_catalog::concepts::arguments::types::{CountMark, CountedRows};
    use crate::prepare::types::MultiplicityBlindness;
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
    use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
    use crate::prepare::types::{EmissionMode, MultiplicityBlindness};
    if graph.as_ref().emission != EmissionMode::Declared {
        return;
    }
    let count = graph.as_ref().nodes.len();
    let mut emitted = vec![NodeEmission::Internal; count];
    for output in &logical.as_ref().emits {
        if let Some(slot) = emitted.get_mut(plan_index(output.node).0) {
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
                && let Some(list) = edges.get_mut(plan_index(*up_id).0)
            {
                list.push(ConsumerEdge {
                    consumer,
                    ordinal: SourceOrdinal::from(ord),
                });
            }
        }
    }
    let nodes = &mut graph.as_mut().nodes;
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
                .get(plan_index(edge.consumer).0)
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
        .as_ref()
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
        .chain(logical.as_ref().emits.iter().map(|output| &output.node));
    for id in readers {
        let node = graph
            .as_mut()
            .nodes
            .get_mut(plan_index(*id).0)
            .ok_or(OperatorFault::MissingInput)?;
        node.consumer_count = ryo_table::Count::from(usize::from(node.consumer_count) + 1);
        node.consumers = match node.consumers {
            Consumers::Unused => Consumers::Single,
            Consumers::Single | Consumers::Shared => Consumers::Shared,
        };
    }
    Ok(())
}

/// Store a prepared kernel step or record its admission fault on the bound node.
pub(in crate::prepare) fn record_step_result(
    graph: &mut PreparedProgram,
    id: PlanNodeId,
    result: Result<PreparedStep, OperatorFault>,
    faults: &mut FxHashMap<PlanNodeId, OperatorFault>,
) -> Result<(), OperatorFault> {
    let record = graph
        .as_mut()
        .nodes
        .get_mut(plan_index(id).0)
        .ok_or(OperatorFault::MissingInput)?;
    let refusal = match result {
        Ok(bound) => {
            let refusal =
                if let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
                    &bound.as_ref().data
                {
                    selection.admission.as_deref().cloned()
                } else {
                    None
                };
            record.binding = Some(Arc::new(bound));
            refusal
        }
        Err(fault) => Some(fault),
    };
    if let Some(fault) = refusal {
        if let Some(fault) = schema_fault(&record.call, id, fault) {
            let _first = faults.entry(id).or_insert(fault);
        }
        record.summary.fails = RowFailure::OnRows(InputSet(
            (0..record.producers.len()).map(InputNumber::from).collect(),
        ));
        record.profile.subgraph_may_fault = crate::prepare::types::FaultRisk::MayFault;
    }
    Ok(())
}

/// A producer must precede its consumer and every emitted node must exist.
fn validate_ordinals(logical: &LogicalProgram<'_>) -> Result<(), OperatorFault> {
    if logical
        .as_ref()
        .nodes
        .iter()
        .enumerate()
        .any(|(ordinal, node)| {
            node.inputs
                .0
                .iter()
                .any(|input| matches!(input,PlanInput::Node(id) if plan_index(*id).0 >= ordinal))
        })
        || logical
            .as_ref()
            .emits
            .iter()
            .any(|output| plan_index(output.node).0 >= logical.as_ref().nodes.len())
    {
        return Err(OperatorFault::WrongOperation);
    }
    Ok(())
}

/// Follow only the predecessor schemas consulted by the original static operation.
pub(in crate::prepare) fn inherited_schema_fault<'a>(
    node: &BoundNode,
    faults: &'a FxHashMap<PlanNodeId, OperatorFault>,
) -> Option<&'a OperatorFault> {
    use crate::operator_catalog::types::OperatorCall as Call;
    let fault = |source: &Producer| {
        if let Producer::Node(id) = source {
            faults.get(id)
        } else {
            None
        }
    };
    if let Call::Difference(set) | Call::Intersection(set) = &node.call {
        let left = set.written_inputs.0.iter().position(|id| *id == set.left)?;
        return fault(node.producers.get(left)?);
    }
    if matches!(
        &node.call,
        Call::Axis(_) | Call::Antijoin(_) | Call::Union(_)
    ) {
        return fault(node.producers.first()?);
    }
    node.producers.iter().find_map(fault)
}

/// A select's predicate belongs to its schema in build 139. Keep the authored source ordinals
/// on the rule diagnostic, independently of a future file's first-ask fault.
fn schema_fault(
    call: &OperatorCall,
    node: PlanNodeId,
    fault: OperatorFault,
) -> Option<OperatorFault> {
    use crate::operator_catalog::types::OperatorCall as Call;
    match (call, fault) {
        (Call::Select(select), OperatorFault::InvalidPattern(detail)) => {
            let crate::operator_catalog::errors::InvalidPatternFault { pattern, reason } = *detail;
            let index = u32::from(node);
            let sources = select
                .sources
                .iter()
                .map(|source| usize::from(source.step))
                .collect::<Vec<_>>();
            Some(OperatorFault::InvalidPattern(Box::new(
                crate::operator_catalog::errors::InvalidPatternFault {
                    pattern,
                    reason: format!("{} in step {index} over {sources:?}", reason.as_ref()).into(),
                },
            )))
        }
        (
            Call::Union(_) | Call::Difference(_) | Call::Intersection(_),
            fault @ (OperatorFault::NoColumnNamed(_)
            | OperatorFault::MissingInput
            | OperatorFault::ShapeMismatch),
        ) => Some(fault),
        _ => None,
    }
}
