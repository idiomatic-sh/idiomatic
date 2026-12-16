//! Bind logical plans to reusable kernel recipes.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use crate::operator_catalog::types::{OperatorCall as Call, OperatorCall};
use crate::prepare::concepts::binding::interface::BindingServicePort;
use crate::prepare::concepts::demands::interface::DemandsServicePort;
use crate::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use crate::prepare::concepts::stop_meta::interface::StopMetaServicePort;
use crate::prepare::concepts::subgraph::interface::SubgraphServicePort;
use crate::prepare::interface::PrepareServicePort;
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, DirectRelationInput, EmissionMode, FaultRisk, InputNumber,
    InputSet, LogicalProgram, PreparedNode, PreparedOverview, PreparedProgram, Producer,
    RelationInputs, RowFailure, RuleDemands, RuleOrdinal, SelectCall,
};
use crate::steps::types::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{CellWord, Count};
use std::ops::Index;
use std::sync::{Arc, Mutex};

/// Bind an entire logical graph before asking the selected kernels for reusable records.
#[derive(Clone, Debug)]
pub(super) struct PrepareService<K, B, D, M, S, P, I> {
    /// Resolve shapes and prepare their reusable recipes.
    kernels: K,
    /// Validate dependencies and construct the bound graph.
    binding: B,
    /// Determine input columns and compile conservative row tests.
    demands: D,
    /// Precompute static emptiness propagation.
    stops: M,
    /// Discover closed partitions for probe execution.
    subgraphs: S,
    /// Compile syntax prefixes.
    prefixes: P,
    /// Record graph preparation.
    instruments: I,
}
impl<
    K: KernelPrepareServicePort,
    B: BindingServicePort,
    D: DemandsServicePort,
    M: StopMetaServicePort,
    S: SubgraphServicePort,
    P: PrefixCompilationServicePort + Sync,
    I: Instruments,
> PrepareService<K, B, D, M, S, P, I>
{
    /// Retain the stages selected by the caller.
    pub(super) fn new(
        kernels: K,
        binding: B,
        demands: D,
        stops: M,
        subgraphs: S,
        prefixes: P,
        instruments: I,
    ) -> Self {
        Self {
            kernels,
            binding,
            demands,
            stops,
            subgraphs,
            prefixes,
            instruments,
        }
    }
    /// Validate the execution graph, bind row recipes, then collect the physical demands of each emitted rule.
    fn bind_program(
        &self,
        logical: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        let mut graph = self
            .binding
            .build_graph(&self.kernels, &self.demands, logical, symbols)?;
        let admission_faults = self.bind_steps(&mut graph, kind_words, symbols)?;
        self.demands
            .collect_demands(&mut graph, logical, &admission_faults)?;
        self.subgraphs.precompute_partition_subgraphs(&mut graph);
        let prefix = self
            .prefixes
            .compile_program(graph.as_ref(), kind_words, symbols);
        graph.0.prefix = prefix;
        Ok(graph)
    }

    /// Compile each viable kernel once while preserving row-dependent failure for the worker.
    fn bind_steps(
        &self,
        graph: &mut PreparedProgram,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<FxHashMap<PlanNodeId, OperatorFault>, OperatorFault> {
        graph.0.compile_cache = Some(Mutex::default());
        let mut faults = FxHashMap::default();
        let outcome = (|| -> Result<(), OperatorFault> {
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
                let result = self
                    .kernels
                    .prepare(graph, id, &shapes, kind_words, symbols);
                record_step_result(graph, id, result, &mut faults)?;
            }
            Ok(())
        })();
        graph.0.compile_cache = None;
        outcome?;
        let nodes = &mut graph.0.nodes;
        for index in 0..nodes.len() {
            let upstream_fault = nodes.get(index).is_some_and(|node| {
                node.profile.subgraph_may_fault == FaultRisk::Clean
                    && node.inputs.iter().any(|&up| {
                        nodes.get(NodeAddress::from(up).0).is_some_and(|upstream| {
                            upstream.profile.subgraph_may_fault == FaultRisk::MayFault
                        })
                    })
            });
            if upstream_fault && let Some(node) = nodes.get_mut(index) {
                node.profile.subgraph_may_fault = FaultRisk::MayFault;
            }
        }
        self.stops.populate_stop_metadata(graph);
        Ok(faults)
    }
}
impl<
    K: KernelPrepareServicePort,
    B: BindingServicePort,
    D: DemandsServicePort,
    M: StopMetaServicePort,
    S: SubgraphServicePort,
    P: PrefixCompilationServicePort + Sync,
    I: Instruments,
> PrepareServicePort for PrepareService<K, B, D, M, S, P, I>
{
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        let start = self
            .instruments
            .enter(crate::prepare::constants::PREPARE.into());
        let answer = self.bind_program(program, kind_words, symbols);
        let count = answer
            .as_ref()
            .map_or(0, |graph| graph.as_ref().nodes.len());
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(program.as_ref().nodes.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT.into(),
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        answer
    }
}

/// Store a prepared kernel step or record its admission fault on the bound node.
fn record_step_result(
    graph: &mut PreparedProgram,
    id: PlanNodeId,
    result: Result<PreparedStep, OperatorFault>,
    faults: &mut FxHashMap<PlanNodeId, OperatorFault>,
) -> Result<(), OperatorFault> {
    let record = graph
        .0
        .nodes
        .get_mut(NodeAddress::from(id).0)
        .ok_or(OperatorFault::MissingInput)?;
    let refusal = match result {
        Ok(bound) => {
            let refusal = if let BoundOperation::Select(selection) = &bound.as_ref().data {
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
        record.profile.subgraph_may_fault = FaultRisk::MayFault;
    }
    Ok(())
}

/// Follow only the predecessor schemas consulted by the original static operation.
fn inherited_schema_fault<'a>(
    node: &BoundNode,
    faults: &'a FxHashMap<PlanNodeId, OperatorFault>,
) -> Option<&'a OperatorFault> {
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
    match (call, fault) {
        (Call::Select(select), OperatorFault::InvalidPattern(detail)) => {
            let InvalidPatternFault { pattern, reason } = *detail;
            let index = u32::from(node);
            let sources = select
                .sources
                .iter()
                .map(|source| usize::from(source.step))
                .collect::<Vec<_>>();
            Some(OperatorFault::InvalidPattern(Box::new(
                InvalidPatternFault {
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

impl Index<PlanNodeId> for BoundGraph {
    type Output = BoundNode;

    fn index(&self, index: PlanNodeId) -> &Self::Output {
        Index::index(&self.nodes, NodeAddress::from(index).0)
    }
}

impl<'a> From<(&'a PreparedProgram, PlanNodeId)> for PreparedNode<'a> {
    /// # Panics
    /// Panics if the node ordinal is outside this program.
    fn from((program, node): (&'a PreparedProgram, PlanNodeId)) -> Self {
        let bound = Index::index(program.as_ref(), node);
        Self {
            call: &bound.call,
            shape: &bound.shape,
            scope: bound.lifetime,
            inputs: &bound.inputs,
            sources: &bound.sources,
            summary: &bound.summary,
            subject_scope: bound.scope,
        }
    }
}

impl<'a> From<&'a OperatorCall> for SelectCall<'a> {
    fn from(call: &'a OperatorCall) -> Self {
        if let OperatorCall::Select(select) = call {
            Self::Select(select)
        } else {
            Self::Other
        }
    }
}

impl<'a> From<(&'a PreparedProgram, PlanNodeId)> for RelationInputs<'a> {
    /// # Panics
    /// Panics if the node ordinal is outside this program.
    fn from((program, node): (&'a PreparedProgram, PlanNodeId)) -> Self {
        let bound = Index::index(program.as_ref(), node);
        Self(bound.producers.iter().zip(&bound.sources))
    }
}

impl Iterator for RelationInputs<'_> {
    type Item = DirectRelationInput;

    fn next(&mut self) -> Option<Self::Item> {
        self.0
            .find_map(|(producer, source)| match (producer, source) {
                (
                    Producer::Relation(input),
                    BoundSource::Tree { relation, .. } | BoundSource::Catalog { relation, .. },
                ) => Some(DirectRelationInput {
                    input: *input,
                    relation: *relation,
                }),
                _ => None,
            })
    }
}

impl From<&PreparedProgram> for EmissionMode {
    fn from(program: &PreparedProgram) -> Self {
        program.as_ref().emission
    }
}

impl<'a> From<&'a PreparedProgram> for PreparedOverview<'a> {
    fn from(program: &'a PreparedProgram) -> Self {
        let graph = program.as_ref();
        Self {
            demands: &graph.demands,
            refused: &graph.refused,
            node_count: Count::from(graph.nodes.len()),
        }
    }
}

impl<'a> From<(&'a PreparedProgram, RuleOrdinal)> for RuleDemands<'a> {
    fn from((program, rule): (&'a PreparedProgram, RuleOrdinal)) -> Self {
        Self(
            program
                .as_ref()
                .rule_demands
                .get(&rule)
                .map_or(&[], Vec::as_slice),
        )
    }
}
