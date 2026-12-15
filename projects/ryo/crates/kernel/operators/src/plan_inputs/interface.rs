//! Sources of facts for evaluating one plan.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber,
};
use crate::run::types::{
    FactRows, FieldWords, FileBuffers, HeldRows, NativeExtent, RunPhase, TextCarriage,
};
use crate::steps::types::RelationInput;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;

/// The rows a run reads besides its own nodes', which the engine holds for the open file.
pub trait PlanInputsServicePort<S: WorkerTablesServicePort> {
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
