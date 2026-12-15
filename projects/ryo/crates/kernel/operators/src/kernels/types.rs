//! Prepared ordinals and the live loans for evaluating one operator.
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use instrumentation::CountAmount;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Immutable operator-specific record shared through the prepared graph.
///
/// The recipe's constructor belongs to the kernel that prepared it.
///
/// ```compile_fail,E0423
/// use ryo_operators::kernels::types::PreparedStep;
/// fn forged() -> PreparedStep { PreparedStep(todo!()) }
/// ```
///
/// Borrowing a recipe for a read cannot replace the owner's value.
///
/// ```compile_fail,E0594
/// use ryo_operators::kernels::types::PreparedStep;
/// fn overwrite(view: &PreparedStep, other: PreparedStep) { *view = other; }
/// ```
#[derive(Debug)]
pub struct PreparedStep(StepRecipe);

impl AsRef<StepRecipe> for PreparedStep {
    fn as_ref(&self) -> &StepRecipe {
        &self.0
    }
}

impl AsMut<StepRecipe> for PreparedStep {
    fn as_mut(&mut self) -> &mut StepRecipe {
        &mut self.0
    }
}

impl From<StepRecipe> for PreparedStep {
    fn from(value: StepRecipe) -> Self {
        Self(value)
    }
}

/// One operation's plan, data loans, and output state.
pub struct KernelRun<'r, S: Tables> {
    /// Immutable graph supplying calls and schemas.
    pub(crate) program: &'r PreparedProgram,
    /// Currently executing node.
    pub(crate) node: PlanNodeId,
    /// Worker state and store used by this invocation.
    pub(crate) buffers: &'r mut FileBuffers<S>,
    /// Explicitly scoped cells omitted by restricted as-of execution.
    pub(crate) excluded: Option<&'r [CellWord]>,
    /// Stable handles for a gated source and the partner of a paired read.
    pub(crate) frame_slots: &'r [OnceCell<S::Table>; 2],
    /// Reader retained when the frame already opened that input to decide emptiness.
    pub(crate) primary_reader: Option<S::Reader<'r>>,
    /// Input rows observed by the kernel.
    pub(crate) rows_in: CountAmount,
    /// Result awaiting publication in the worker frame.
    pub(crate) output: NodeTable<TableHandle<S::Table>>,
}

/// Publication and accounting retained even when execution was refused.
#[derive(Debug)]
pub struct KernelOutcome<T> {
    /// Completion status.
    pub(crate) answer: Result<(), OperatorFault>,
    /// Number of input rows actually visited.
    pub(crate) rows_in: CountAmount,
    /// Publication consumed by the driver.
    pub(crate) output: NodeTable<TableHandle<T>>,
}

/// Transfer a replacement kernel's table to the driver. An absent result cannot be published.
impl<T> From<(CountAmount, NodeTable<T>)> for KernelOutcome<T> {
    fn from((rows_in, result): (CountAmount, NodeTable<T>)) -> Self {
        let (answer, output) = match result {
            NodeTable::Absent => (Err(OperatorFault::NotRun), NodeTable::Absent),
            NodeTable::Empty => (Ok(()), NodeTable::Empty),
            NodeTable::Materialized(table) => {
                (Ok(()), NodeTable::Materialized(TableHandle::Owned(table)))
            }
        };
        Self {
            answer,
            rows_in,
            output,
        }
    }
}

/// Allow routing workers to measure completion without borrowing the owned table.
impl<T> AsRef<Result<(), OperatorFault>> for KernelOutcome<T> {
    fn as_ref(&self) -> &Result<(), OperatorFault> {
        &self.answer
    }
}

impl<T> From<OperatorFault> for KernelOutcome<T> {
    fn from(fault: OperatorFault) -> Self {
        Self {
            answer: Err(fault),
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        }
    }
}

/// Borrowed resources and result slot for one call through the kernel port.
pub(crate) struct Evaluation<'r, D, S: Tables, P, R> {
    /// Recursive evaluator serving upstream requests.
    pub driver: &'r D,
    /// Immutable graph supplying calls and schemas.
    pub program: &'r PreparedProgram,
    /// Currently executing node.
    pub node: PlanNodeId,
    /// Worker state and store used by this invocation.
    pub buffers: &'r mut FileBuffers<S>,
    /// File, tree and provider sources lent by the caller.
    pub inputs: &'r mut P,
    /// Worker-owned dictionary, renderer and source reader.
    pub resources: &'r mut R,
    /// Explicitly scoped cells omitted by restricted as-of execution.
    pub excluded: Option<&'r [CellWord]>,
    /// Stable handles for a gated source and the partner of a paired read.
    pub frame_slots: &'r [OnceCell<S::Table>; 2],
    /// Reader retained when the frame already opened that input to decide emptiness.
    pub primary_reader: Option<S::Reader<'r>>,
    /// Input rows observed by the kernel.
    pub rows_in: CountAmount,
    /// Result awaiting publication in the worker frame.
    pub output: NodeTable<TableHandle<S::Table>>,
}
