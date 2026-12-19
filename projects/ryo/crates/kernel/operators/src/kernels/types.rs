//! Selected policies and live loans for evaluating one operator.
use crate::compare::types::{AnswerBank, Scalar};
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::collections::operators::select::types::{SelectPlan, Selection};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::{FileBuffers, NodeTable, TableHandle, WorkerStorage};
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

/// Allow routing workers to measure completion without borrowing the owned table.
impl<T> AsRef<Result<(), OperatorFault>> for KernelOutcome<T> {
    fn as_ref(&self) -> &Result<(), OperatorFault> {
        &self.answer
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
pub struct BoundCondition<'a> {
    /// Bound scalar predicate expression.
    pub(crate) scalar: &'a Scalar,
    /// Optional precomputed access summary when borrowed from a prepared `Selection`.
    pub(crate) plan: Option<&'a SelectPlan>,
}

impl<'a> From<&'a Scalar> for BoundCondition<'a> {
    fn from(value: &'a Scalar) -> Self {
        Self {
            scalar: value,
            plan: None,
        }
    }
}

impl<'a> From<&'a Selection> for BoundCondition<'a> {
    fn from(value: &'a Selection) -> Self {
        Self {
            scalar: &value.condition,
            plan: Some(value.plan.as_ref()),
        }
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
    pub(crate) buffers: FrameLoan<&'a mut FileBuffers<S>>,
    /// A source reader already opened by the driver to check emptiness.
    pub(crate) primary_reader: Option<S::Reader<'a>>,
    /// Plan and publication state retained through execution.
    pub(crate) run: KernelRun<'a, S>,
}

/// Borrowed worker scratch passed into `select` and sorted-band evaluation.
#[derive(Debug)]
pub struct SelectScratch<'a> {
    /// Deduplication table for single-source distinct projections.
    pub(crate) seen: &'a mut DistinctRows,
    /// Lock-free 2-bit answer pages owned by the worker.
    pub(crate) answers: &'a mut AnswerBank,
}

impl<'a, T, P> From<&'a mut WorkerStorage<T, P>> for SelectScratch<'a> {
    fn from(storage: &'a mut WorkerStorage<T, P>) -> Self {
        Self {
            seen: &mut storage.projected,
            answers: &mut storage.answers,
        }
    }
}
