//! Bind public graph inputs to their worker recipes and physical provider demands.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service::shape_of;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::types::{BoundNode, Consumers, PlanNodeId, Producer};
use crate::prepare::types::{BoundSource, LogicalProgram, PlanInput, PreparedProgram};
use crate::prepare::types::{InputNumber, InputSet, RowFailure};

use rustc_hash::FxHashMap;
use ryo_symbols::Intern;
use ryo_table::{CellWord, Shape};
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
/// Validate the execution graph, bind row recipes, then collect the physical demands of each emitted rule.
pub(crate) fn program<Sym>(
    logical: &LogicalProgram<'_>,
    kind_words: &[CellWord],
    symbols: &mut Sym,
    bind_step: &impl Fn(
        &PreparedProgram,
        PlanNodeId,
        &[&Shape],
        &[CellWord],
        &mut Sym,
    )
        -> Result<crate::kernels::concepts::recipe::types::PreparedStep, OperatorFault>,
) -> Result<PreparedProgram, OperatorFault>
where
    Sym: Intern,
{
    validate_ordinals(logical)?;
    let mut graph = PreparedProgram::default();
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
        let bound = BoundNode {
            call: node.call.clone(),
            summary: crate::prepare::concepts::demands::service::describe(
                node.call,
                &source_shapes,
                &output,
                node.scope,
                symbols,
            ),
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
        };
        graph.as_mut().nodes.push(bound);
    }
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
    let admission_faults = bind_steps(&mut graph, kind_words, symbols, bind_step)?;
    crate::prepare::concepts::demands::service::collect_demands(
        &mut graph,
        logical,
        &admission_faults,
    )?;
    Ok(graph)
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

/// Compile each viable kernel once while preserving row-dependent failure for the worker.
fn bind_steps<Sym>(
    graph: &mut PreparedProgram,
    kind_words: &[CellWord],
    symbols: &mut Sym,
    bind_step: &impl Fn(
        &PreparedProgram,
        PlanNodeId,
        &[&Shape],
        &[CellWord],
        &mut Sym,
    )
        -> Result<crate::kernels::concepts::recipe::types::PreparedStep, OperatorFault>,
) -> Result<FxHashMap<PlanNodeId, OperatorFault>, OperatorFault>
where
    Sym: Intern,
{
    let mut faults = FxHashMap::default();
    for index in 0..graph.as_ref().nodes.len() {
        let node = graph
            .as_ref()
            .nodes
            .get(index)
            .ok_or(OperatorFault::MissingInput)?;
        let id = u32::try_from(index)
            .map_err(|_overflow| OperatorFault::WrongOperation)?
            .into();
        if !faults.is_empty()
            && let Some(fault) = inherited_schema_fault(node, &faults).cloned()
        {
            let _prior = faults.insert(id, fault);
        }
        if node.fault.is_some() {
            continue;
        }
        let shapes = node.source_shapes.iter().collect::<Vec<_>>();
        let result = bind_step(graph, id, &shapes, kind_words, symbols);
        let record = graph
            .as_mut()
            .nodes
            .get_mut(index)
            .ok_or(OperatorFault::MissingInput)?;
        let refusal = match result {
            Ok(bound) => {
                let refusal =
                    if let crate::kernels::concepts::recipe::types::BoundOperation::Select(
                        selection,
                    ) = &bound.as_ref().data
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
        }
    }
    Ok(faults)
}
/// Follow only the predecessor schemas consulted by the original static operation.
fn inherited_schema_fault<'a>(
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
        (Call::Select(select), OperatorFault::InvalidPattern { pattern, reason }) => {
            let index = u32::from(node);
            let sources = select
                .sources
                .iter()
                .map(|source| usize::from(source.step))
                .collect::<Vec<_>>();
            Some(OperatorFault::InvalidPattern {
                pattern,
                reason: format!("{} in step {index} over {sources:?}", reason.as_ref()).into(),
            })
        }
        (
            Call::Union(_) | Call::Difference(_) | Call::Intersection(_),
            fault @ (OperatorFault::NoColumnNamed { .. }
            | OperatorFault::MissingInput
            | OperatorFault::ShapeMismatch),
        ) => Some(fault),
        _ => None,
    }
}
