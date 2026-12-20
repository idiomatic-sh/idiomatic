//! Worker file inputs, slot retention and scoped catalog operations.
use super::types::DemandedRelations;
use super::types::{
    CatalogFillRequest, CatalogSlots, FileFactCache, FileInputs, FileResources, LentProvider,
    ProviderLoan, RunWordsView,
};
use crate::completeness::types::RulePartials;
use crate::demand::interface::DemandServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::types::PartialRead;
use crate::screen::interface::ScreenFileServicePort;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::Presence;

/// The worker's syntax lookup and file fill operations.
pub trait FileInputsServicePort: FileCacheServicePort {
    /// Bind the owning service and optional language provider loan into an evaluation session.
    type Eval<'a, F>: From<(&'a Self, ProviderLoan<'a, F>)>
        + FileEvalSessionServicePort<Instruments = Self::Instruments>
    where
        Self: 'a,
        F: FactAccess + 'a;

    /// Screen the file with a scoped writer and run dictionary available for first demand.
    type Screen<'a, 'f, S, F, W>: From<(
            &'a Self,
            &'a S,
            W,
            FileInputs<'a, S>,
            &'a mut FileFactCache<S>,
            RunWordsView<'a>,
            ProviderLoan<'f, F>,
        )> + ScreenFileServicePort
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;

    /// Measurement observer configured for file inputs and screening adapters.
    type Instruments: Instruments;
    /// Borrows the instrumentation observer configured on this service.
    fn instruments(&self) -> &Self::Instruments;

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
    type Fill<'a, 'f, W, F>: From<(&'a Self, &'a mut W, &'a mut LentProvider<'f, F>)>
        + CatalogFillServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}

/// Scoped plan inputs and render resources sharing one borrowed file loan.
pub trait FileEvalSessionServicePort {
    /// Syntax lookup policy exposed to scoped plan readers.
    type Lookup: TreeLookupServicePort;
    /// Borrows the syntax lookup policy for this evaluation session.
    fn lookup(&self) -> &Self::Lookup;
    /// Measurement adapter configured for this evaluation session.
    type Instruments: Instruments;
    /// Borrows the measurement adapter configured for this evaluation session.
    fn instruments(&self) -> &Self::Instruments;
    /// Plan input reader for operator evaluation.
    type Plan<'a, S>: From<(&'a Self, &'a FileInputs<'a, S>, &'a mut FileFactCache<S>)>
        + PlanInputsServicePort<S>
        + FilePlanServicePort<S, Instruments = Self::Instruments>
    where
        Self: 'a,
        S: Tables + 'a;
    /// Render and dictionary resources sharing the same file loan.
    type Resources<'a>: From<(&'a Self, FileResources<'a>, &'a mut Dictionary)>
        + FileResourcesServicePort
    where
        Self: 'a;
    /// Lazy catalog filler borrowing the session provider loan and table write buffers.
    type LazyFill<'a, W>: From<(&'a Self, &'a mut W)> + LazyCatalogFillServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;

    /// Opens a scoped plan-input reader over `inputs` and `cache`.
    fn plan<'a, S>(
        &'a self,
        inputs: &'a FileInputs<'a, S>,
        cache: &'a mut FileFactCache<S>,
    ) -> Self::Plan<'a, S>
    where
        S: Tables;

    /// Opens a scoped file-resources and render writer over `resources` and `symbols`.
    fn resources<'a>(
        &'a self,
        resources: FileResources<'a>,
        symbols: &'a mut Dictionary,
    ) -> Self::Resources<'a>;
}

/// Fill one claimed relation lazily from an evaluation session's borrowed language loan.
pub trait LazyCatalogFillServicePort<S: Tables> {
    /// Fills `req.relation` from the lent provider when present; returns `Presence::Absent` when
    /// no language provider is lent for this file.
    ///
    /// # Errors
    /// Returns the provider or table failure recorded in the slot.
    fn fill_lazy_relation(
        &mut self,
        req: &CatalogFillRequest<'_>,
        bound: &BoundPrograms,
        facts: CatalogSlots<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<Presence, FileRefusal>;
}

/// Fill one claimed relation into a worker slot.
pub trait CatalogFillServicePort<S: Tables> {
    /// Validate and cache a whole relation.
    /// # Errors
    /// Returns the provider or table failure recorded in the slot.
    fn fill_catalog_relation(
        &mut self,
        req: &CatalogFillRequest<'_>,
        facts: CatalogSlots<'_, S>,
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
pub trait FilePlanServicePort<S: Tables> {
    /// Measurement adapter configured for this plan reader.
    type Instruments: Instruments;
    /// Borrows the measurement adapter configured for this plan reader.
    fn instruments(&self) -> &Self::Instruments;
    /// Drain demands recorded since the previous check.
    fn take_demanded_catalog(&mut self) -> DemandedRelations;
    /// Borrows the session fact cache for inspecting newly recorded partials.
    fn fact_cache(&self) -> &FileFactCache<S>;
}

/// Track unavailable and partially observed catalog relations.
pub trait FileCacheServicePort {
    /// Records a catalog partial read for this file.
    fn record_partial<S>(
        &self,
        cache: &mut FileFactCache<S>,
        relation: Relation,
        partial: PartialRead,
    ) where
        S: Tables;

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S>(&self, cache: &mut FileFactCache<S>, relation: Relation)
    where
        S: Tables;

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S>(&self, cache: &mut FileFactCache<S>, relation: Relation)
    where
        S: Tables;

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for<S>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut RulePartials,
    ) -> Presence
    where
        S: Tables;
}
