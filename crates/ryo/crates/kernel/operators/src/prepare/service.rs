//! Assemble logical graphs and read the immutable results of binding.
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::interface::Prepare;
use crate::prepare::types::BoundNode;
use crate::prepare::types::{
    BoundSource, DeclaredInput, Gate, InputDemand, LogicalNode, LogicalProgram, PlanInput,
    PreparedProgram, RuleFault, RuleOrdinal, RuleOutput, StepSummary, SubjectScope,
};

use ryo_table::{ColumnNumber, Shape};

use super::concepts::demands::service::plan_index;

/// Open a fresh graph for the rules being planned.
#[must_use = "the new graph is empty until the caller adds nodes"]
pub fn logical_program<'p>() -> LogicalProgram<'p> {
    LogicalProgram::default()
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
use ryo_symbols::Intern;
use ryo_table::CellWord;

/// Bind an entire logical graph before asking the selected kernels for reusable records.
#[derive(Clone, Debug)]
pub struct PrepareService<K, I> {
    /// Kernels used to bind or execute the prepared call.
    kernels: K,
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<K: KernelPrepare, I: Instruments> PrepareService<K, I> {
    /// Install kernel preparation and the observer at composition time.
    pub fn new(kernels: K, instruments: I) -> Self {
        Self {
            kernels,
            instruments,
        }
    }
}
impl<K: KernelPrepare, I: Instruments> Prepare for PrepareService<K, I> {
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut impl Intern,
    ) -> Result<PreparedProgram, OperatorFault> {
        let start = self
            .instruments
            .enter(crate::prepare::constants::PREPARE.into());
        let answer = crate::prepare::concepts::binding::service::program(
            program,
            kind_words,
            symbols,
            &|graph, id, shapes, words, syms| self.kernels.prepare(graph, id, shapes, words, syms),
        );
        let count = answer
            .as_ref()
            .map_or(0, |graph| graph.as_ref().nodes.len());
        self.instruments.leave(
            start,
            &[
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN,
                    value: u64::try_from(program.as_ref().nodes.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT,
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        answer
    }
}
