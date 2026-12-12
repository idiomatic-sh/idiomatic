//! Bind public graph inputs to their shapes, consumers, and admission faults.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service::shape_of;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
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
    let unfiltered_scan = is_unfiltered_scan(call, inputs, graph);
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
    NodeProfile {
        heavy_traversal: if is_heavy_op || upstream_heavy {
            crate::prepare::types::TraversalCost::Heavy
        } else {
            crate::prepare::types::TraversalCost::Light
        },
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
    }
}

/// Validate ordinals, derive shapes, and compute consumer counts for every logical node.
pub(in crate::prepare) fn build_graph(
    logical: &LogicalProgram<'_>,
    symbols: &mut impl Intern,
) -> Result<PreparedProgram, OperatorFault> {
    validate_ordinals(logical)?;
    let mut graph = PreparedProgram::default();
    graph.as_mut().emission = if logical.as_ref().emits.is_empty() {
        crate::prepare::types::EmissionMode::AdHoc
    } else {
        crate::prepare::types::EmissionMode::Declared
    };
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
            .and_then(|inputs| shape_of(node.call, inputs));
        let (output, fault) = match shape {
            Ok(shape) => (shape, None),
            Err(fault) => (Shape::from(Vec::new()), Some(fault)),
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
        let bound = BoundNode {
            call: node.call.clone(),
            summary,
            shape: output,
            inputs: node
                .inputs
                .0
                .iter()
                .filter_map(|source| {
                    if let PlanInput::Node(id) = source {
                        Some(*id)
                    } else {
                        None
                    }
                })
                .collect(),
            sources: node
                .inputs
                .0
                .iter()
                .copied()
                .map(source_description)
                .collect(),
            scope: *scope,
            consumers: Consumers::Unused,
            producers: node.inputs.0.iter().copied().map(producer).collect(),
            lifetime: node.scope,
            source_shapes: source_shapes.into_iter().cloned().collect(),
            binding: None,
            fault,
            profile,
        };
        graph.as_mut().nodes.push(bound);
    }
    count_consumers(&mut graph, logical)?;
    Ok(graph)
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
