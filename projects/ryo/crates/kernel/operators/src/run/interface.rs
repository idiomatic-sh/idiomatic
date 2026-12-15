//! Worker data loans and kernel invocation.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber, PreparedProgram,
};
use crate::run::types::{
    FactRows, FieldWords, FileBuffers, HeldRows, NativeExtent, RunPhase, TextCarriage,
};
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_table::{
    pack_tables::interface::PackTablesServicePort as PackTables,
    table::{
        errors::TableError,
        schema::Shape,
        types::{CellWord, PackedColumn, RowCount},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
    worker_tables::interface::WorkerTablesServicePort as Tables,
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
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort> ryo_operators::Run<S> for MissingRunner {}
/// ```
pub trait Run<S: ryo_table::worker_tables::interface::WorkerTablesServicePort>: Sync {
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
pub trait PlanInputs<S: ryo_table::worker_tables::interface::WorkerTablesServicePort> {
    /// Semantic tree borrowed from the file owner.
    type TreeReader: ryo_tree::tree_lookup::interface::TreeLookupServicePort;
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
        symbols: &mut ryo_symbols::intern::types::Dictionary,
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
    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns;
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
pub use crate::run::concepts::resources::interface::{RenderRows, Resources};

/// Writes allowed while the worker retains its prepared shapes and live table handles.
/// Word-map installation is deliberately reserved for the worker's checked binding operation.
pub trait WorkerWriteServicePort {
    /// The worker's selected table implementation.
    type Store: Tables;
    /// Prepare a shape using this worker's table representation.
    fn prepare(&mut self, shape: &Shape) -> <Self::Store as Tables>::Prepared;
    /// Open a table writer with room for the expected rows.
    fn write(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        room: RowCount,
    ) -> <Self::Store as Tables>::Writer;
    /// Open an untranslated provider fill.
    fn write_filled(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
    ) -> <Self::Store as Tables>::Filler;
    /// Open a rule answer writer.
    fn write_answers(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        room: RowCount,
    ) -> <Self::Store as Tables>::AnswerWriter;
    /// Recycle a worker-owned table.
    fn release(&mut self, table: <Self::Store as PackTables>::Table);
    /// Compose ordered pieces into a population.
    ///
    /// # Errors
    /// Returns the store's refusal when columns disagree with the requested shape.
    fn population(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        packed: &[&<Self::Store as PackTables>::Packed],
    ) -> Result<<Self::Store as PackTables>::Table, TableError>;
    /// Inspect columns before packing a table.
    fn columns<'t>(
        &self,
        table: &'t <Self::Store as PackTables>::Table,
    ) -> impl TableColumns + Copy + 't + use<'t, Self>
    where
        Self::Store: 't;
    /// Pack the selected and translated columns for transport.
    ///
    /// # Errors
    /// Returns a width or length mismatch if the descriptors do not fit the table.
    fn pack(
        &mut self,
        table: &<Self::Store as PackTables>::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<<Self::Store as PackTables>::Packed, TableError>;
}
