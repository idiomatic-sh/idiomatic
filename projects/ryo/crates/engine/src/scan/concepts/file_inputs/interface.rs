//! Worker file inputs, slot retention and scoped catalog operations.
use super::types::{CatalogFillRequest, FileFactCache, FileInputs, FileResources, LentProvider};
use crate::demand::interface::DemandServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::types::PartialRead;
use crate::screen::interface::ScreenFileServicePort;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::Presence;

/// The worker's syntax lookup and file fill operations.
pub trait FileInputsServicePort: FileCacheServicePort {
    /// Read a worker's retained plan inputs.
    type Plan<'a, 'f, S, F>: From<(&'a Self, &'a S, FileInputs<'a, 'f, S, F>)>
        + PlanInputsServicePort<S>
        + FilePlanServicePort
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a;
    /// Screen the same view with a scoped writer available for first demand.
    type Screen<'a, 'f, S, F, W>: From<(&'a Self, &'a S, FileInputs<'a, 'f, S, F, W>)>
        + ScreenFileServicePort
        + PlanInputsServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    /// Translate rendered file words into the same run dictionary.
    type Resources<'a, 'f, F>: From<(&'a Self, FileResources<'a, 'f, F>)> + FileResourcesServicePort
    where
        Self: 'a,
        F: FactAccess + 'f,
        'f: 'a;

    /// Validate cell extents and translate worker words.
    type Relations: FileRelationsServicePort;
    /// Query syntax for the active file.
    type Lookup: TreeLookupServicePort;
    /// Column policy shared by operators and worker fills.
    type Demands: DemandServicePort;
    /// Select the same policy on every fill path.
    fn demands(&self) -> &Self::Demands;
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

/// Catalog evidence observed by this evaluation.
pub trait FilePlanServicePort {
    /// Drain demands before checking for newly partial reads.
    fn take_demanded_catalog(&self) -> Vec<Relation>;
}

/// Track unavailable and partially observed catalog relations.
pub trait FileCacheServicePort {
    /// Records a catalog partial read for this file.
    fn record_partial<S>(&self, cache: &FileFactCache<S>, relation: Relation, partial: PartialRead)
    where
        S: Tables;

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables;

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables;

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for<S>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence
    where
        S: Tables;
}
