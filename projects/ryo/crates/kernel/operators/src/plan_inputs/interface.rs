//! Sources of facts for evaluating one plan.
use crate::prepare::types::{BoundObservationPlace, FrontierPlace, HostedNumber, InputNumber};
use crate::relation_fill::interface::RelationFillServicePort;
use crate::run::types::{
    FactRows, HeldRows, NativeExtent, RunPhase, TextCarriage, TraversalFieldWords,
};
use crate::steps::types::RelationInput;
use crate::worker_write::interface::WorkerWriteServicePort;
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
    /// Select a scoped fill implementation. Only the supplied writer can change table storage.
    type Fill<'a, W>: RelationFillServicePort + From<(&'a mut Self, W, &'a mut Dictionary)> + 'a
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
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
    fn field_words(&self) -> TraversalFieldWords<'_>;
    /// Identify the portion of the native tree available to this relation.
    fn native_extent(&self, relation: RelationInput) -> NativeExtent;
    /// Identify kinds carrying text.
    fn text_kinds(&self) -> &[TextCarriage];
}
