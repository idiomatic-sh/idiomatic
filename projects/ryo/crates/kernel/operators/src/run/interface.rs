//! Worker data loans and kernel invocation.
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber, PreparedProgram,
};
pub use crate::run::concepts::resources::interface::{RenderRows, Resources};
use crate::run::types::{
    FactRows, FieldWords, FileBuffers, HeldRows, NativeExtent, RunPhase, TextCarriage,
};
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;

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
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort> ryo_operators::run::interface::RunServicePort<S> for MissingRunner {}
/// ```
pub trait RunServicePort<S: WorkerTablesServicePort>: Sync {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Make the requested node with the worker’s current inputs, or return its fault.
    ///
    /// # Errors
    /// Returns the evaluation fault when a provider or the requested kernel cannot supply its rows.
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>;
}
/// The rows a run reads besides its own nodes', which the engine holds for the open file.
pub trait PlanInputs<S: WorkerTablesServicePort> {
    /// Semantic tree borrowed from the file owner.
    type TreeReader: TreeLookupServicePort;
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
        symbols: &mut Dictionary,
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
    fn tree(&self) -> &FileColumns;
    /// Bound syntax lookup for these columns.
    fn tree_reader(&self) -> &Self::TreeReader;
    /// Report the current file or cross-file phase.
    fn phase(&self) -> RunPhase<'_>;
    /// Borrow the dictionary words identifying kinds.
    fn kind_words(&self) -> &[CellWord];
    /// Read the field names available in this file.
    fn field_words(&self) -> FieldWords<'_>;
    /// Identify the portion of the native tree available to this relation.
    fn native_extent(&self, relation: RelationInput) -> NativeExtent;
    /// Identify kinds carrying text.
    fn text_kinds(&self) -> &[TextCarriage];
}
