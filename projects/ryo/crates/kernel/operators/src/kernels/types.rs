//! Prepared ordinals and the live loans for evaluating one operator.
pub use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::PreparedProgram;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use instrumentation::CountAmount;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// One recursive pull through the same worker and its injected kernel driver.
pub struct KernelRun<'r, D, S: Tables, P, R>(Evaluation<'r, D, S, P, R>);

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

impl<'r, D, S: Tables, P, R> From<Evaluation<'r, D, S, P, R>> for KernelRun<'r, D, S, P, R> {
    fn from(value: Evaluation<'r, D, S, P, R>) -> Self {
        Self(value)
    }
}

impl<'r, D, S: Tables, P, R> From<KernelRun<'r, D, S, P, R>> for Evaluation<'r, D, S, P, R> {
    fn from(value: KernelRun<'r, D, S, P, R>) -> Self {
        value.0
    }
}

impl<'r, D, S: Tables, P, R> AsRef<Evaluation<'r, D, S, P, R>> for KernelRun<'r, D, S, P, R> {
    fn as_ref(&self) -> &Evaluation<'r, D, S, P, R> {
        &self.0
    }
}

impl<'r, D, S: Tables, P, R> AsMut<Evaluation<'r, D, S, P, R>> for KernelRun<'r, D, S, P, R> {
    fn as_mut(&mut self) -> &mut Evaluation<'r, D, S, P, R> {
        &mut self.0
    }
}

/// Replace exactly one operation, dispatching every other call to the primary kernel set.
#[derive(Clone, Debug)]
pub struct Swapped<K, X>(Replacements<K, X>);

/// Kernel selection held by the composition service.
#[derive(Clone, Debug)]
pub(super) struct Replacements<K, X> {
    /// Kernel driver for all other operator names.
    pub primary: K,
    /// Operator identity associated with this binding or replacement.
    pub name: OperatorName,
    /// Kernel driver for the selected operator name.
    pub replacement: X,
}

impl<K, X> From<Replacements<K, X>> for Swapped<K, X> {
    fn from(value: Replacements<K, X>) -> Self {
        Self(value)
    }
}

impl<K, X> AsRef<Replacements<K, X>> for Swapped<K, X> {
    fn as_ref(&self) -> &Replacements<K, X> {
        &self.0
    }
}
