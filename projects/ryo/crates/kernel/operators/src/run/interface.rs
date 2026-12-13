//! Worker data loans and kernel invocation.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber, PlanNodeId,
    PreparedProgram, RelationInput,
};
use crate::run::types::{
    FactRows, FieldWords, FileBuffers, HeldRows, NativeExtent, RunPhase, TextCarriage,
};
/// Evaluate a prepared graph with worker-local buffers.
///
/// The catalog and evaluator own the concrete kernel operations. Implementors provide the public call.
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::span_bounds;
/// ```
///
/// ```compile_fail,E0046
/// struct MissingRunner;
/// impl<S: ryo_table::Tables> ryo_operators::Run<S> for MissingRunner {}
/// ```
pub trait Run<S: Tables>: Sync {
    /// Make the requested node with the worker’s current inputs, or return its fault.
    ///
    /// # Errors
    /// Returns the evaluation fault when a provider or the requested kernel cannot supply its rows.
    fn run<Worker>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S, Instruments = Worker>,
        resources: &mut impl Resources<Instruments = Worker>,
    ) -> Result<(), OperatorFault>
    where
        Worker: instrumentation::Instruments;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding<Worker>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[ryo_table::CellWord],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S, Instruments = Worker>,
        resources: &mut impl Resources<Instruments = Worker>,
    ) -> Result<(), OperatorFault>
    where
        Worker: instrumentation::Instruments;
}
/// The rows a run reads besides its own nodes', which the engine holds for the open file.
pub trait PlanInputs<S: Tables> {
    /// Measurements selected for this worker’s symbol dictionary.
    type Instruments: instrumentation::Instruments;
    /// Semantic tree borrowed from the file owner.
    type Tree: ryo_tree::TreeRead;
    /// Borrow the relation rows or return their original failure.
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table>;
    /// Fill the given relation on its first demanded read.
    ///
    /// # Errors
    /// Returns the provider fault if it cannot populate the demanded rows.
    fn fill(
        &mut self,
        relation: RelationInput,
        demand: &Demand,
        buffers: &mut FileBuffers<S>,
        symbols: &mut ryo_symbols::Dictionary<Self::Instruments>,
    ) -> Result<(), OperatorFault>;
    /// Read the rows handed off for this frontier.
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table>;
    /// Read rows from a declared host input.
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table>;
    /// Read rows supplied by the invocation.
    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table>;
    /// Read a rule’s bound observation.
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table>;
    /// Borrow the open file’s semantic tree.
    fn tree(&self) -> &Self::Tree;
    /// Report the current file or cross-file phase.
    fn phase(&self) -> RunPhase<'_>;
    /// Borrow the dictionary words identifying kinds.
    fn kind_words(&self) -> &[ryo_table::CellWord];
    /// Read the field names available in this file.
    fn field_words(&self) -> FieldWords<'_>;
    /// Identify the portion of the native tree available to this relation.
    fn native_extent(&self, relation: RelationInput) -> NativeExtent;
    /// Identify kinds carrying text.
    fn text_kinds(&self) -> &[TextCarriage];
}
pub use crate::run::concepts::resources::interface::{RenderRows, Resources};

pub(crate) use crate::run::concepts::publication::interface::Publication;
pub(crate) use crate::run::concepts::run_bindings::interface::RunBindings;
pub use crate::run::concepts::worker_factory::interface::WorkerFactory;
pub use crate::run::concepts::worker_fills::interface::WorkerFills;
pub use crate::run::concepts::worker_frame::interface::WorkerFrame;
pub(crate) use crate::run::concepts::worker_memo::interface::WorkerMemo;
pub use crate::run::concepts::worker_results::interface::WorkerResults;
pub use crate::run::concepts::worker_tables::interface::WorkerTables;
use ryo_table::Tables;
