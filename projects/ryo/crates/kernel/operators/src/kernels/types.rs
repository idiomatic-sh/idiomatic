//! Prepared ordinals and the live loans for evaluating one operator.
use crate::compare::types::Scalar;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use instrumentation::CountAmount;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Independent decisions about which rows can match and whether to use an index.
#[derive(Clone, Debug)]
pub struct SelectionPolicies<Planner, Access> {
    /// Identify the best candidate source from the predicate.
    pub planner: Planner,
    /// Select a scan or probe given that candidate and the admission status.
    pub access: Access,
}

/// Immutable operator-specific record shared through the prepared graph.
///
/// The recipe's constructor belongs to the kernel that prepared it.
///
/// ```compile_fail,E0423
/// use ryo_operators::kernels::types::PreparedStep;
/// fn forged() -> PreparedStep { PreparedStep(todo!()) }
/// ```
///
/// Owning the step does not grant mutable access to its internal recipe.
///
/// ```compile_fail,E0599
/// use ryo_operators::kernels::types::PreparedStep;
/// fn edit(step: &mut PreparedStep) { let _ = step.as_mut(); }
/// ```
#[derive(Debug)]
pub struct PreparedStep(pub(crate) StepRecipe);

impl AsRef<StepRecipe> for PreparedStep {
    fn as_ref(&self) -> &StepRecipe {
        &self.0
    }
}

/// One operation's plan, data loans, and output state.
pub struct KernelRun<'r, S: Tables> {
    /// Immutable graph supplying calls and schemas.
    pub(crate) program: &'r PreparedProgram,
    /// Currently executing node.
    pub(crate) node: PlanNodeId,
    /// Explicitly scoped cells omitted by restricted as-of execution.
    pub(crate) excluded: Option<&'r [CellWord]>,
    /// Stable handles for a gated source and the partner of a paired read.
    pub(crate) frame_slots: &'r [OnceCell<S::Table>; 2],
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
pub struct Evaluation<'r, D, S: Tables, P, R> {
    /// Recursive evaluator serving upstream requests.
    pub(crate) driver: &'r D,
    /// Immutable graph supplying calls and schemas.
    pub(crate) program: &'r PreparedProgram,
    /// Currently executing node.
    pub(crate) node: PlanNodeId,
    /// Worker state and store used by this invocation.
    pub(crate) buffers: &'r mut FileBuffers<S>,
    /// File, tree and provider sources lent by the caller.
    pub(crate) inputs: &'r mut P,
    /// Worker-owned dictionary, renderer and source reader.
    pub(crate) resources: &'r mut R,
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

/// A predicate borrowed from the current bound step for a physical access choice.
#[derive(Clone, Copy, Debug)]
pub struct BoundCondition<'a>(pub(crate) &'a Scalar);

impl<'a> From<&'a Scalar> for BoundCondition<'a> {
    fn from(value: &'a Scalar) -> Self {
        Self(value)
    }
}

impl<D, S: Tables, P, R> AsRef<PreparedProgram> for Evaluation<'_, D, S, P, R> {
    fn as_ref(&self) -> &PreparedProgram {
        self.program
    }
}
impl<D, S: Tables, P, R> From<&Evaluation<'_, D, S, P, R>> for PlanNodeId {
    fn from(run: &Evaluation<'_, D, S, P, R>) -> Self {
        run.node
    }
}

/// File ports and plan bound to a single operation.
pub(crate) struct DispatchFrame<'a, D, S: Tables, P, R> {
    /// Recursive execution of earlier steps.
    pub(crate) driver: &'a D,
    /// File-local inputs.
    pub(crate) inputs: &'a mut P,
    /// File-local rendering and symbol resources.
    pub(crate) resources: &'a mut R,
    /// Reusable storage for the worker.
    pub(crate) buffers: &'a mut FileBuffers<S>,
    /// A source reader already opened by the driver to check emptiness.
    pub(crate) primary_reader: Option<S::Reader<'a>>,
    /// Plan and publication state retained through execution.
    pub(crate) run: KernelRun<'a, S>,
}
/// Native execution policy bound to one dispatch.
pub(super) struct KernelLoanService<'a, K, D, S: Tables, P, R> {
    /// Selected worker.
    pub(super) worker: &'a K,
    /// Exclusive execution state.
    pub(super) frame: DispatchFrame<'a, D, S, P, R>,
}
