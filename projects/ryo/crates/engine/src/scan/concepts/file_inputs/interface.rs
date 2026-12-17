//! Worker file inputs, slot retention and scoped catalog operations.
use super::types::{
    CatalogFillRequest, FileFactCache, LazyFillState, LentProvider, RelationCoverage, RelationSlot,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::types::PartialRead;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::Presence;
use std::cell::OnceCell;
/// The worker's syntax lookup and file fill operations.
pub trait FileInputsServicePort {
    /// Validate cell extents and translate worker words.
    type Relations: FileRelationsServicePort;
    /// Query syntax for the active file.
    type Lookup: TreeLookupServicePort;
    /// The worker's selected relation operations.
    fn relations(&self) -> &Self::Relations;
    /// The worker's selected syntax index.
    fn lookup(&self) -> &Self::Lookup;
    /// Borrow the selected worker for releases.
    type Reset<'a, W>: From<(&'a Self, &'a mut W)> + CacheResetServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    /// Borrow a claimed file and its destination.
    type Fill<'a, 'f, W, F>: From<(&'a Self, &'a mut W, &'a LentProvider<'a, 'f, F>)>
        + CatalogFillServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}
/// Fill one claimed relation into a worker slot.
pub trait CatalogFillServicePort<S: Tables> {
    /// Validate and cache a whole relation.
    /// # Errors
    /// Returns the provider or table failure recorded in the slot.
    fn fill_catalog_relation(
        &mut self,
        req: &CatalogFillRequest<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal>;
}
/// Return worker allocations to their original pool.
pub trait CacheResetServicePort<S: Tables> {
    /// Release all current slots and clear their partial states.
    fn release_all(&mut self, cache: &mut FileFactCache<S>);
    /// Release and resize for a fresh file.
    fn reset(&mut self, cache: &mut FileFactCache<S>, catalog_len: Count);
}
/// Coverage and partial reads of a file's catalog slots.
pub trait CacheServicePort<S: Tables> {
    /// Borrows the slot cell for catalog ordinal `ordinal`.
    fn slot(&self, ordinal: Count) -> Option<&OnceCell<RelationSlot<S::Table>>>;

    /// Records a catalog partial read for this file.
    fn record_partial(&self, relation: Relation, partial: PartialRead);

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure(&self, relation: Relation);

    /// Returns a snapshot of relations that suffered a hard lazy fill failure on this file.
    #[must_use = "Scope IncompleteFill refusals to rules reading the failed lazy relations."]
    fn lazy_failed_snapshot(&self) -> Vec<Relation>;

    /// Reports whether any hard lazy fill failed on this file.
    #[must_use = "Fail affected job slots when a lazy fill did not complete."]
    fn lazy_state(&self) -> LazyFillState;

    /// Returns the number of recorded partial reads without cloning.
    #[must_use = "Compare partial counts before cloning snapshots."]
    fn partials_len(&self) -> Count;

    /// Checks whether `relation` has been recorded as partial.
    #[must_use = "Avoid skipping or certifying on partial relations."]
    fn coverage(&self, relation: Relation) -> RelationCoverage;

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable(&self, relation: Relation);

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for(&self, relation: Relation, out: &mut Vec<PartialRead>) -> Presence;
}
