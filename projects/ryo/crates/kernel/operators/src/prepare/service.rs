//! Assemble logical graphs and read the immutable results of binding.
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::collections::operators::interface::OperatorShape;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix::interface::PrefixServicePort as _;
use crate::prepare::interface::Prepare;
use crate::prepare::types::{
    BorrowedPlanLists, BoundSource, DeclaredInput, Gate, InputDemand, LogicalCapacity, LogicalNode,
    LogicalProgram, OwnedDeclaredSource, OwnedLogicalGraph, OwnedLogicalProgram, OwnedPlanInput,
    PlanInput, PlanInputList, PreparedProgram, RuleFault, RuleOrdinal, RuleOutput, StepSummary,
    SubjectScope, TreeInput,
};
use crate::prepare::types::{BoundNode, InputNumber, InputSet, Producer, RowFailure};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;
use std::sync::Arc;

use ryo_table::table::schema::{ColumnNumber, Shape};

use super::concepts::demands::service::plan_index;

/// Open a fresh graph for the rules being planned.
#[must_use = "the new graph is empty until the caller adds nodes"]
pub fn logical_program<'p>() -> LogicalProgram<'p> {
    LogicalProgram::default()
}
/// Pre-allocate storage for a logical program with known input, node, and emit counts.
pub fn reserve_logical(program: &mut LogicalProgram<'_>, capacity: LogicalCapacity) {
    let inner = program.as_mut();
    inner.sources.reserve_exact(usize::from(capacity.sources));
    inner.nodes.reserve_exact(usize::from(capacity.nodes));
    inner.subjects.reserve_exact(usize::from(capacity.nodes));
    inner.emits.reserve_exact(usize::from(capacity.emits));
}

/// Convert a borrowed [`PlanInput`] into an owned [`OwnedPlanInput`].
fn own_plan_input(input: PlanInput<'_>) -> OwnedPlanInput {
    match input {
        PlanInput::Frontier(place) => OwnedPlanInput::Frontier(place),
        PlanInput::Hosted(host) => OwnedPlanInput::Hosted(host),
        PlanInput::Supplied(idx) => OwnedPlanInput::Supplied(idx),
        PlanInput::Node(id) => OwnedPlanInput::Node(id),
        PlanInput::Observation(obs) => OwnedPlanInput::Observation(obs),
        PlanInput::Relation(rel) => OwnedPlanInput::Relation(rel),
        PlanInput::Catalog {
            input,
            relation,
            slot,
        } => OwnedPlanInput::Catalog {
            input,
            relation,
            slot,
        },
        PlanInput::Tree(tree) => OwnedPlanInput::Tree {
            relation: tree.relation,
            catalog: tree.catalog,
            slot: tree.slot,
            form: tree.form,
            columns: tree.columns.into(),
        },
    }
}

/// Borrow an [`OwnedPlanInput`] as a [`PlanInput`].
fn borrow_owned_input(input: &OwnedPlanInput) -> PlanInput<'_> {
    match input {
        OwnedPlanInput::Frontier(place) => PlanInput::Frontier(*place),
        OwnedPlanInput::Hosted(host) => PlanInput::Hosted(*host),
        OwnedPlanInput::Supplied(idx) => PlanInput::Supplied(*idx),
        OwnedPlanInput::Node(id) => PlanInput::Node(*id),
        OwnedPlanInput::Observation(obs) => PlanInput::Observation(*obs),
        OwnedPlanInput::Relation(rel) => PlanInput::Relation(*rel),
        OwnedPlanInput::Catalog {
            input,
            relation,
            slot,
        } => PlanInput::Catalog {
            input: *input,
            relation: *relation,
            slot: *slot,
        },
        OwnedPlanInput::Tree {
            relation,
            catalog,
            slot,
            form,
            columns,
        } => PlanInput::Tree(TreeInput {
            relation: *relation,
            catalog: *catalog,
            slot: *slot,
            form: *form,
            columns,
        }),
    }
}

/// Snapshot a borrowed [`LogicalProgram`] into an [`OwnedLogicalProgram`] so the caller can drop
/// or compact its backing `Plan` before running [`Prepare::prepare`].
#[must_use = "Pass the captured OwnedLogicalProgram into with_owned_logical to prepare it."]
pub fn capture_logical(program: &LogicalProgram<'_>) -> OwnedLogicalProgram {
    let inner = program.as_ref();
    let mut calls = Vec::with_capacity(inner.nodes.len());
    let mut node_inputs = Vec::with_capacity(inner.nodes.len());
    let mut scopes = Vec::with_capacity(inner.nodes.len());
    for node in &inner.nodes {
        calls.push(node.call.clone());
        node_inputs.push(node.inputs.0.iter().copied().map(own_plan_input).collect());
        scopes.push(node.scope);
    }
    let sources = inner
        .sources
        .iter()
        .map(|decl| OwnedDeclaredSource {
            input: own_plan_input(decl.source),
            shape: decl.shape.clone(),
        })
        .collect();
    OwnedLogicalProgram(OwnedLogicalGraph {
        calls,
        node_inputs,
        scopes,
        sources,
        emits: inner.emits.clone(),
        subjects: inner.subjects.clone(),
    })
}

/// Materialize borrowed per-node input slices referencing `owned` prior to [`build_borrowed_logical`].
#[must_use = "Pass the BorrowedPlanLists into build_borrowed_logical to construct a LogicalProgram."]
pub fn borrow_owned_lists(owned: &OwnedLogicalProgram) -> BorrowedPlanLists<'_> {
    BorrowedPlanLists(
        owned
            .0
            .node_inputs
            .iter()
            .map(|list| list.iter().map(borrow_owned_input).collect())
            .collect(),
    )
}

/// Assemble a borrowed [`LogicalProgram`] backed by `owned` and `lists` without a closure.
#[must_use = "Pass the borrowed LogicalProgram into Prepare::prepare."]
pub fn build_borrowed_logical<'p>(
    owned: &'p OwnedLogicalProgram,
    lists: &'p BorrowedPlanLists<'p>,
) -> LogicalProgram<'p> {
    let graph = &owned.0;
    let mut program = logical_program();
    reserve_logical(
        &mut program,
        LogicalCapacity {
            sources: ryo_table::table::types::Count::from(graph.sources.len()),
            nodes: ryo_table::table::types::Count::from(graph.calls.len()),
            emits: ryo_table::table::types::Count::from(graph.emits.len()),
        },
    );
    for decl in &graph.sources {
        input(
            &mut program,
            borrow_owned_input(&decl.input),
            decl.shape.clone(),
        );
    }
    for ((call, inputs), &scope) in graph.calls.iter().zip(&lists.0).zip(&graph.scopes) {
        let _id = node(
            &mut program,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs.as_slice()),
                scope,
            },
        );
    }
    for (idx, &scope) in graph.subjects.iter().enumerate() {
        if let Ok(raw) = u32::try_from(idx) {
            subject(&mut program, PlanNodeId::from(raw), scope);
        }
    }
    for emit_rec in &graph.emits {
        emit(&mut program, emit_rec.rule, emit_rec.node, emit_rec.column);
    }
    program
}
/// Register the shape supplied by a plan input.
pub fn input<'p>(program: &mut LogicalProgram<'p>, source: PlanInput<'p>, shape: Shape) {
    program
        .as_mut()
        .sources
        .push(DeclaredInput { source, shape });
}
/// Append one node and return its ordinal.
///
/// # Panics
/// Panics when the program exceeds the node identifier space.
pub fn node<'p>(program: &mut LogicalProgram<'p>, node: LogicalNode<'p>) -> PlanNodeId {
    let id = u32::try_from(program.as_ref().nodes.len());
    assert!(id.is_ok(), "operator plan node ordinal exceeds u32");
    program.as_mut().nodes.push(node);
    program.as_mut().subjects.push(SubjectScope::AllRows);
    id.unwrap_or_default().into()
}
/// Associate a rule with its emitted node and subject column.
pub fn emit(
    program: &mut LogicalProgram<'_>,
    rule: RuleOrdinal,
    node: PlanNodeId,
    column: ColumnNumber,
) {
    program
        .as_mut()
        .emits
        .push(RuleOutput { rule, node, column });
}
/// Set the admission rule for the requested node.
///
/// # Panics
/// Panics for a node that was never added to this program.
pub fn subject(program: &mut LogicalProgram<'_>, node: PlanNodeId, scope: SubjectScope) {
    *std::ops::IndexMut::index_mut(&mut program.as_mut().subjects, plan_index(node).0) = scope;
}
/// Borrow all original demands in visitation order.
#[must_use = "the caller uses these demands to supply inputs"]
pub fn demands(program: &PreparedProgram) -> &[InputDemand] {
    &program.as_ref().demands
}
/// Read the demands belonging to a single rule.
pub fn rule_demands(program: &PreparedProgram, rule: RuleOrdinal) -> &[InputDemand] {
    program
        .as_ref()
        .rule_demands
        .get(&rule)
        .map_or(&[], Vec::as_slice)
}
/// Inspect the rules refused during preparation.
#[must_use = "the caller reports the rules that failed preparation"]
pub fn refused(program: &PreparedProgram) -> &[RuleFault] {
    &program.as_ref().refused
}

/// The signed read-only selectors require an ID returned by this program's node registration.
///
/// # Panics
/// Panics when handed an ID outside the bound graph.
pub(crate) fn bound_node(program: &PreparedProgram, node: PlanNodeId) -> &BoundNode {
    std::ops::Index::index(&program.as_ref().nodes, plan_index(node).0)
}
/// Retrieve the typed call shared by evaluation and planning.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "this selector borrows the call registered for this node"]
pub fn call(program: &PreparedProgram, node: PlanNodeId) -> &OperatorCall {
    &bound_node(program, node).call
}
/// Borrow the `SelectArguments` of `node` when it is a `Select` call, avoiding `Option` in the public API.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "inspect the returned SelectCall to read SelectArguments when present"]
pub fn select_arguments(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> crate::prepare::types::SelectCall<'_> {
    if let OperatorCall::Select(select) = &bound_node(program, node).call {
        crate::prepare::types::SelectCall::Select(select)
    } else {
        crate::prepare::types::SelectCall::Other
    }
}
/// Number of bound nodes in `program`.
#[must_use = "the node count bounds valid plan node ordinals"]
pub fn node_count(program: &PreparedProgram) -> ryo_table::table::types::Count {
    ryo_table::table::types::Count::from(program.as_ref().nodes.len())
}
/// Storage scope of `node` (`PerFile` vs `CrossFile`).
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "the scope indicates whether the node lives in the per-file frame"]
pub fn scope(program: &PreparedProgram, node: PlanNodeId) -> crate::prepare::types::StepScope {
    bound_node(program, node).lifetime
}
/// Node-valued inputs in the call's written order.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "these ordinals identify the nodes consumed by this call"]
pub fn inputs(program: &PreparedProgram, node: PlanNodeId) -> &[PlanNodeId] {
    &bound_node(program, node).inputs
}
/// Every input, including borrowed native providers.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "these sources include borrowed relations as well as nodes"]
pub fn sources(program: &PreparedProgram, node: PlanNodeId) -> &[BoundSource] {
    &bound_node(program, node).sources
}
/// Pairs each direct relation producer of `node` with its catalog `Relation` identity.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
pub fn relation_inputs(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> impl Iterator<Item = crate::prepare::types::DirectRelationInput> + '_ {
    let bound = bound_node(program, node);
    bound
        .producers
        .iter()
        .zip(&bound.sources)
        .filter_map(|(producer, source)| match (producer, source) {
            (
                Producer::Relation(rel_input),
                BoundSource::Tree { relation, .. } | BoundSource::Catalog { relation, .. },
            ) => Some(crate::prepare::types::DirectRelationInput {
                input: *rel_input,
                relation: *relation,
            }),
            _ => None,
        })
}
/// Read the resolved output shape.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "the output writer uses the resolved shape"]
pub fn shape(program: &PreparedProgram, node: PlanNodeId) -> &Shape {
    &bound_node(program, node).shape
}
/// Read the screen's row and column proof for this node.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "the screen reads this summary before opening rows"]
pub fn summary(program: &PreparedProgram, node: PlanNodeId) -> &StepSummary {
    &bound_node(program, node).summary
}
/// Read the early-exit inputs for a node.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "the gate identifies the inputs required to evaluate this node"]
pub fn gate(program: &PreparedProgram, node: PlanNodeId) -> &Gate {
    &summary(program, node).gate
}
/// Read the subject restriction assigned during lowering.
///
/// # Panics
/// Panics if the node ordinal is outside this program.
#[must_use = "the caller applies this restriction when admitting rows"]
pub fn subject_scope(program: &PreparedProgram, node: PlanNodeId) -> SubjectScope {
    bound_node(program, node).scope
}

use instrumentation::Instruments;

use ryo_table::table::types::CellWord;

/// Bind an entire logical graph before asking the selected kernels for reusable records.
#[derive(Clone, Debug)]
pub struct PrepareService<K, I, Words> {
    /// Kernels used to bind or execute the prepared call.
    kernels: K,
    /// Resolve literals during planning.
    dictionaries: Words,
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<K: KernelPrepare, I, Words> OperatorShape<OperatorCall> for PrepareService<K, I, Words> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.kernels.shape_of(call, inputs)
    }
}

impl<K, I: Instruments, Words>
    crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    for PrepareService<K, I, Words>
{
    type Kit = I;

    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<K: KernelPrepare, I: Instruments, Words: ryo_symbols::intern::interface::InternServicePort>
    PrepareService<K, I, Words>
{
    /// Install one kernel owner for both schema derivation and recipe binding.
    pub fn new(kernels: K, dictionaries: Words, instruments: I) -> Self {
        Self {
            kernels,
            dictionaries,
            instruments,
        }
    }

    /// Validate the execution graph, bind row recipes, then collect the physical demands of each emitted rule.
    fn bind_program(
        &self,
        logical: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        use crate::prepare::concepts::binding::interface::BindingServicePort as _;
        use crate::prepare::concepts::demands::interface::DemandsServicePort as _;
        use crate::prepare::concepts::subgraph::interface::SubgraphServicePort as _;
        let mut graph = self.build_graph(logical, symbols)?;
        let admission_faults = self.bind_steps(&mut graph, kind_words, symbols)?;
        self.collect_demands(&mut graph, logical, &admission_faults)?;
        self.precompute_partition_subgraphs(&mut graph);
        let prefix = self.compile_program(graph.as_ref(), kind_words, symbols);
        graph.as_mut().prefix = prefix;
        Ok(graph)
    }

    /// Compile each viable kernel once while preserving row-dependent failure for the worker.
    fn bind_steps(
        &self,
        graph: &mut PreparedProgram,
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<FxHashMap<PlanNodeId, OperatorFault>, OperatorFault> {
        use crate::prepare::concepts::stop_meta::interface::StopMetaServicePort as _;
        graph.as_mut().compile_cache = Some(std::sync::Mutex::default());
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
        graph.as_mut().compile_cache = None;
        outcome?;
        let nodes = &mut graph.as_mut().nodes;
        for index in 0..nodes.len() {
            let upstream_fault = nodes.get(index).is_some_and(|node| {
                node.profile.subgraph_may_fault == crate::prepare::types::FaultRisk::Clean
                    && node.inputs.iter().any(|&up| {
                        nodes.get(plan_index(up).0).is_some_and(|upstream| {
                            upstream.profile.subgraph_may_fault
                                == crate::prepare::types::FaultRisk::MayFault
                        })
                    })
            });
            if upstream_fault && let Some(node) = nodes.get_mut(index) {
                node.profile.subgraph_may_fault = crate::prepare::types::FaultRisk::MayFault;
            }
        }
        self.populate_stop_metadata(graph);
        Ok(faults)
    }
}
impl<K: KernelPrepare, I: Instruments, Words: ryo_symbols::intern::interface::InternServicePort>
    Prepare for PrepareService<K, I, Words>
{
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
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
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(program.as_ref().nodes.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT.into(),
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        answer
    }
}

impl<K, I, Words: ryo_symbols::intern::interface::InternServicePort>
    crate::compare::concepts::select_binding::interface::SelectBindingServicePort
    for PrepareService<K, I, Words>
{
    type Words = Words;
    fn literals(&self) -> &Words {
        &self.dictionaries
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
