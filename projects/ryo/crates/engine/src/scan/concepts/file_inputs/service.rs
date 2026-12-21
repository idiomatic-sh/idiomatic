// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive worker FileInputsService pairing all 8 scoped role structs (Screen, Eval, Plan, PlanFill, Resources, Reset, Fill, LazyFill) with their port impls and FileFactCache/WordSlice trait impls in one lexical module as required by role-construction-at-root, transparent-types, and subconcept/service-operations.
//! Worker `FileInputsService`, `FileFactCache` lifecycle, and scoped `Screen`/`Eval`/`Plan` sessions.
use super::interface::{
    CacheResetServicePort, CatalogFillServicePort, FileCacheServicePort,
    FileEvalSessionServicePort, FileInputsServicePort, FilePlanServicePort,
    LazyCatalogFillServicePort,
};
use super::types::DemandedRelations;
use super::types::{
    CatalogFillRequest, CatalogSlots, FactCacheLog, FailedRelations, FileFactCache, FileInputs,
    FileResources, FillTiming, LentProvider, ProviderLoan, RelationCoverage, RelationSlot,
    RunWordsView, WordSlice,
};
use crate::completeness::types::RulePartials;
use crate::demand::interface::DemandServicePort;
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, RelationWriteServicePort as _,
};
use crate::scan::concepts::file_relations::types::FillWordState;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{PartialRead, ScanPoint};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenText,
    ScreenWord,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::iter::FilterMap;
use instrumentation::Instruments;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort as FactAccess,
};
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::{CapturePath, OpenFileBytes};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber,
};
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::{
    FactRows, HeldRows, NativeExtent, RunPhase, TextCarriage, TraversalFieldWords as FieldWords,
};
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, Count, DirectSlice, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use std::borrow::Cow;
use std::cell::{OnceCell, Ref, RefCell};
use std::vec::IntoIter;

mod cache;
mod plan;
mod screen;

impl FromIterator<TextId> for WordSlice {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = TextId>,
    {
        cache::word_slice_from_iter(iter)
    }
}

impl<S: Tables> IntoIterator for FileFactCache<S> {
    type Item = S::Table;
    type IntoIter = FilterMap<
        IntoIter<OnceCell<RelationSlot<S::Table>>>,
        fn(OnceCell<RelationSlot<S::Table>>) -> Option<S::Table>,
    >;
    fn into_iter(self) -> Self::IntoIter {
        self.slots.into_iter().filter_map(cache::slot_into_table)
    }
}

impl<S: Tables> From<Count> for FileFactCache<S> {
    fn from(relation_count: Count) -> Self {
        Self {
            slots: cache::vacant_slots(relation_count),
            log: FactCacheLog::default(),
        }
    }
}

impl<S: Tables> From<&FileFactCache<S>> for Count {
    fn from(cache: &FileFactCache<S>) -> Self {
        Self::from(cache.log.partials.len())
    }
}

impl<S: Tables> From<(&FileFactCache<S>, Relation)> for RelationCoverage {
    fn from((cache, relation): (&FileFactCache<S>, Relation)) -> Self {
        cache.log.coverage_of(relation)
    }
}

impl<S: Tables> From<&FileFactCache<S>> for FailedRelations {
    fn from(cache: &FileFactCache<S>) -> Self {
        Self(cache.log.lazy_failed_relations.clone())
    }
}

impl<S: Tables> Debug for FileFactCache<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileFactCache))
            .field(stringify!(slots), &self.slots.len())
            .field(stringify!(log), &self.log)
            .finish()
    }
}

impl<S: Tables> Debug for CatalogSlots<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CatalogSlots))
            .field(stringify!(slots), &self.slots.len())
            .field(stringify!(log), &self.log)
            .finish()
    }
}

/// Syntax, relation, demand, and instrumentation policies owned by the worker file-input service.
#[derive(Debug, Clone)]
pub(super) struct FileInputsService<R, L, D, I> {
    /// Catalog and named table translation policy.
    relations: R,
    /// Lookup for the lent syntax tree.
    lookup: L,
    /// Shared column widening and coverage policy.
    demands: D,
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}

impl<R, L, D, I: Instruments> FileInputsService<R, L, D, I> {
    /// Binds worker file-input policies.
    pub(super) fn new(relations: R, lookup: L, demands: D, instruments: I) -> Self {
        Self {
            relations,
            lookup,
            demands,
            instruments,
        }
    }
}

/// Scoped screening reader exposing file facts, dictionary words, and lazy fills.
pub(super) struct FileScreenReader<'a, 'f, P, S: Tables, F, W> {
    /// Owning file-inputs policy service.
    owner: &'a P,
    /// Store selected for read-only lending.
    reader_store: &'a S,
    /// Write buffer borrowed for lazy first-use fills.
    buffers: RefCell<W>,
    /// Immutable per-file inputs.
    data: FileInputs<'a, S>,
    /// Pre-sized write-once relation slots for this worker.
    slots: &'a [OnceCell<RelationSlot<S::Table>>],
    /// Contiguous partial and lazy-failure log lent for the screening pass.
    log: RefCell<&'a mut FactCacheLog>,
    /// Immutable run dictionary when lazy fills are disabled.
    borrowed_words: Option<&'a Dictionary>,
    /// Frozen run dictionary when reading only the base layer.
    frozen_words: Option<&'a FrozenDictionary>,
    /// Mutable run dictionary for lazy fills on `&self`.
    mutable_words: Option<RefCell<&'a mut Dictionary>>,
    /// Optional lent provider for lazy fills on `&self`.
    provider: Option<RefCell<LentProvider<'f, F>>>,
}

/// Scoped evaluation session binding owning file-inputs policies and an optional provider loan.
pub(super) struct FileEvalWriter<'a, P, F>
where
    P: FileInputsServicePort,
{
    /// File relations policy lent by the owning file-inputs service.
    relations: &'a P::Relations,
    /// Syntax lookup policy lent by the owning file-inputs service.
    lookup: &'a P::Lookup,
    /// Column demand policy lent by the owning file-inputs service.
    demands: &'a P::Demands,
    /// Measurement adapter lent by the owning file-inputs service.
    instruments: &'a P::Instruments,
    /// Optional language provider shared between lazy plan fills and syntax rendering.
    provider: Option<RefCell<LentProvider<'a, F>>>,
}

/// Scoped plan input reader tracking catalog demands in contiguous worker-local storage.
pub(super) struct FilePlanReader<'a, Eval, S>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
{
    /// Syntax lookup policy borrowed from the parent evaluation session.
    lookup: &'a Eval::Lookup,
    /// Borrowed parent evaluation session providing lazy catalog filling.
    eval: &'a Eval,
    /// Measurement adapter borrowed from the parent evaluation session.
    instruments: &'a Eval::Instruments,
    /// Immutable per-file plan inputs.
    data: &'a FileInputs<'a, S>,
    /// Mutable per-file fact cache lent for slot fills and coverage lookup.
    cache: &'a mut FileFactCache<S>,
    /// Contiguous list of distinct catalog relations demanded in the active frame.
    demanded_catalog: RefCell<Vec<Relation>>,
}

/// Scoped `LazyCatalogFillServicePort` writer filling a missing catalog slot from [`FileEvalWriter`].
pub(super) struct LazyCatalogFillWriter<'a, Eval, W> {
    /// Owning evaluation session holding policies and optional provider loan.
    eval: &'a Eval,
    /// Table write buffers for validating and storing the filled relation.
    buffers: &'a mut W,
}

/// Scoped `RelationFillServicePort` writer filling a missing slot from [`FilePlanReader`].
pub(super) struct FilePlanFillWriter<'a, P, W> {
    /// Plan reader holding the fact cache and demand log.
    plan: &'a mut P,
    /// Table write buffers.
    writes: W,
    /// Mutable run dictionary for interning words.
    symbols: &'a mut Dictionary,
}

/// Scoped `FileResourcesServicePort` and `RenderRowsServicePort` writer for one evaluation.
pub(super) struct FileResourcesWriter<'a, Eval> {
    /// Borrowed parent evaluation session providing file-inputs policy and optional provider loan.
    eval: &'a Eval,
    /// Read-only paths, absent word, and source bytes.
    resources: FileResources<'a>,
    /// Mutable run dictionary lent for operator word interning and rendering.
    symbols: &'a mut Dictionary,
}

/// Scoped `CacheResetServicePort` writer releasing worker allocations from `FileFactCache`.
pub(super) struct FileResetWriter<'a, P, W> {
    /// Owning file-inputs policy service.
    owner: &'a P,
    /// Table write buffers used to release pooled tables.
    buffers: &'a mut W,
}

/// Scoped `CatalogFillServicePort` writer filling whole relations on behalf of a claimed file.
pub(super) struct CatalogFillWriter<'a, 'f, P, W, F> {
    /// Owning file-inputs policy service.
    owner: &'a P,
    /// Table write buffers.
    buffers: &'a mut W,
    /// Lent language provider and per-file word state.
    provider: &'a mut LentProvider<'f, F>,
}

/// Tuple of borrowed arguments opening [`FileScreenReader`].
type ScreenFromArgs<'a, 'f, P, S, F, W> = (
    &'a P,
    &'a S,
    W,
    FileInputs<'a, S>,
    &'a mut FileFactCache<S>,
    RunWordsView<'a>,
    ProviderLoan<'f, F>,
);

impl<'a, 'f, P, S: Tables, F, W> FileScreenReader<'a, 'f, P, S, F, W> {
    /// Opens a scoped screening reader over `data`, `cache`, `run_words`, and `provider`.
    pub(super) fn with(
        owner: &'a P,
        reader_store: &'a S,
        buffers: W,
        data: FileInputs<'a, S>,
        cache: &'a mut FileFactCache<S>,
        run_words: RunWordsView<'a>,
        provider: ProviderLoan<'f, F>,
    ) -> Self {
        let (borrowed_words, frozen_words, mutable_words) = match run_words {
            RunWordsView::Borrowed(dict) => (Some(dict), None, None),
            RunWordsView::Frozen(dict) => (None, Some(dict), None),
            RunWordsView::Mutable(dict) => (None, None, Some(RefCell::new(dict))),
        };
        let provider = match provider {
            ProviderLoan::Lent(lent) => Some(RefCell::new(lent)),
            ProviderLoan::Absent => None,
        };
        Self {
            owner,
            reader_store,
            buffers: RefCell::new(buffers),
            data,
            slots: &cache.slots,
            log: RefCell::new(&mut cache.log),
            borrowed_words,
            frozen_words,
            mutable_words,
            provider,
        }
    }
}

impl<'a, 'f, P, S: Tables, F, W> From<ScreenFromArgs<'a, 'f, P, S, F, W>>
    for FileScreenReader<'a, 'f, P, S, F, W>
{
    fn from(args: ScreenFromArgs<'a, 'f, P, S, F, W>) -> Self {
        Self::with(args.0, args.1, args.2, args.3, args.4, args.5, args.6)
    }
}

impl<'a, P, F> FileEvalWriter<'a, P, F>
where
    P: FileInputsServicePort,
{
    /// Binds file-inputs sub-policies and optional provider loan for evaluation.
    pub(super) fn new<I>(
        relations: &'a P::Relations,
        lookup: &'a P::Lookup,
        demands: &'a P::Demands,
        instruments: &'a I,
        provider: ProviderLoan<'a, F>,
    ) -> Self
    where
        I: Instruments,
        P: FileInputsServicePort<Instruments = I>,
    {
        let provider = match provider {
            ProviderLoan::Lent(lent) => Some(RefCell::new(lent)),
            ProviderLoan::Absent => None,
        };
        Self {
            relations,
            lookup,
            demands,
            instruments,
            provider,
        }
    }
}

impl<'a, P, F> From<(&'a P, ProviderLoan<'a, F>)> for FileEvalWriter<'a, P, F>
where
    P: FileInputsServicePort,
{
    fn from((owner, provider): (&'a P, ProviderLoan<'a, F>)) -> Self {
        Self::new(
            owner.relations(),
            owner.lookup(),
            owner.demands(),
            owner.instruments(),
            provider,
        )
    }
}

impl<'a, Eval, S> FilePlanReader<'a, Eval, S>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
{
    /// Binds syntax lookup, parent evaluation session, instruments, plan inputs, and per-file fact cache.
    pub(super) fn new<I>(
        lookup: &'a Eval::Lookup,
        eval: &'a Eval,
        instruments: &'a I,
        data: &'a FileInputs<'a, S>,
        cache: &'a mut FileFactCache<S>,
    ) -> Self
    where
        I: Instruments,
        Eval: FileEvalSessionServicePort<Instruments = I>,
    {
        Self {
            lookup,
            eval,
            instruments,
            data,
            cache,
            demanded_catalog: RefCell::new(Vec::new()),
        }
    }
}

impl<'a, Eval, S> From<(&'a Eval, &'a FileInputs<'a, S>, &'a mut FileFactCache<S>)>
    for FilePlanReader<'a, Eval, S>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
{
    fn from(
        (eval, data, cache): (&'a Eval, &'a FileInputs<'a, S>, &'a mut FileFactCache<S>),
    ) -> Self {
        Self::new(eval.lookup(), eval, eval.instruments(), data, cache)
    }
}

impl<'a, Eval, W> LazyCatalogFillWriter<'a, Eval, W> {
    /// Binds evaluation session and table write buffers for lazy catalog filling.
    pub(super) const fn with(eval: &'a Eval, buffers: &'a mut W) -> Self {
        Self { eval, buffers }
    }
}

impl<'a, Eval, W> From<(&'a Eval, &'a mut W)> for LazyCatalogFillWriter<'a, Eval, W> {
    fn from((eval, buffers): (&'a Eval, &'a mut W)) -> Self {
        Self::with(eval, buffers)
    }
}

impl<'a, Eval> FileResourcesWriter<'a, Eval> {
    /// Binds parent evaluation session, read-only resources, and mutable run dictionary.
    pub(super) const fn with(
        eval: &'a Eval,
        resources: FileResources<'a>,
        symbols: &'a mut Dictionary,
    ) -> Self {
        Self {
            eval,
            resources,
            symbols,
        }
    }
}

impl<'a, Eval> From<(&'a Eval, FileResources<'a>, &'a mut Dictionary)>
    for FileResourcesWriter<'a, Eval>
{
    fn from((eval, resources, symbols): (&'a Eval, FileResources<'a>, &'a mut Dictionary)) -> Self {
        Self::with(eval, resources, symbols)
    }
}

impl<'a, P, W> FilePlanFillWriter<'a, P, W> {
    /// Binds plan reader, table write buffers, and mutable run dictionary for lazy slot fills.
    pub(super) const fn with(plan: &'a mut P, writes: W, symbols: &'a mut Dictionary) -> Self {
        Self {
            plan,
            writes,
            symbols,
        }
    }
}

impl<'a, P, W> From<(&'a mut P, W, &'a mut Dictionary)> for FilePlanFillWriter<'a, P, W> {
    fn from((plan, writes, symbols): (&'a mut P, W, &'a mut Dictionary)) -> Self {
        Self::with(plan, writes, symbols)
    }
}

impl<'a, P, W> FileResetWriter<'a, P, W> {
    /// Binds owning file-inputs policy and table write buffers for cache release and reset.
    pub(super) const fn with(owner: &'a P, buffers: &'a mut W) -> Self {
        Self { owner, buffers }
    }
}

impl<'a, P, W> From<(&'a P, &'a mut W)> for FileResetWriter<'a, P, W> {
    fn from((owner, buffers): (&'a P, &'a mut W)) -> Self {
        Self::with(owner, buffers)
    }
}

impl<'a, 'f, P, W, F> CatalogFillWriter<'a, 'f, P, W, F> {
    /// Binds owning file-inputs policy, table write buffers, and lent language provider.
    pub(super) const fn with(
        owner: &'a P,
        buffers: &'a mut W,
        provider: &'a mut LentProvider<'f, F>,
    ) -> Self {
        Self {
            owner,
            buffers,
            provider,
        }
    }
}

impl<'a, 'f, P, W, F> From<(&'a P, &'a mut W, &'a mut LentProvider<'f, F>)>
    for CatalogFillWriter<'a, 'f, P, W, F>
{
    fn from((owner, buffers, provider): (&'a P, &'a mut W, &'a mut LentProvider<'f, F>)) -> Self {
        Self::with(owner, buffers, provider)
    }
}

impl<R: FileRelationsServicePort, L: TreeLookupServicePort, D: DemandServicePort, I: Instruments>
    FileInputsServicePort for FileInputsService<R, L, D, I>
{
    type Eval<'a, F>
        = FileEvalWriter<'a, Self, F>
    where
        Self: 'a,
        F: FactAccess + 'a;
    type Screen<'a, 'f, S, F, W>
        = FileScreenReader<'a, 'f, Self, S, F, W>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    type Relations = R;
    type Lookup = L;
    type Demands = D;
    type Instruments = I;
    fn demands(&self) -> &D {
        &self.demands
    }
    fn relations(&self) -> &R {
        &self.relations
    }
    fn lookup(&self) -> &L {
        &self.lookup
    }
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Reset<'a, W>
        = FileResetWriter<'a, Self, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    type Fill<'a, 'f, W, F>
        = CatalogFillWriter<'a, 'f, Self, W, F>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}

impl<R: FileRelationsServicePort, L, D, I: Instruments> FileCacheServicePort
    for FileInputsService<R, L, D, I>
{
    fn record_partial<S>(
        &self,
        cache: &mut FileFactCache<S>,
        relation: Relation,
        partial: PartialRead,
    ) where
        S: Tables,
    {
        cache.log.record_partial(relation, partial);
    }
    fn record_lazy_failure<S>(&self, cache: &mut FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
        cache.log.record_lazy_failure(relation);
    }
    fn record_unavailable<S>(&self, cache: &mut FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
        cache.log.record_unavailable(relation);
    }
    fn extend_partials_for<S>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut RulePartials,
    ) -> Presence
    where
        S: Tables,
    {
        if RelationCoverage::from((cache, relation)) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        cache.log.extend_partials_for(relation, &mut out.0)
    }
}

impl<P, S, F, W> FileScreenReader<'_, '_, P, S, F, W>
where
    P: FileInputsServicePort,
    S: Tables,
    F: FactAccess,
    W: WorkerWriteServicePort<Store = S>,
{
    /// Lazily fills `relation` through `P::Fill` when its slot is vacant and a provider is lent.
    fn lazy_fill_screen_slot(&self, relation: Relation) -> Presence {
        let (Some(provider_cell), Some(words_cell)) =
            (self.provider.as_ref(), self.mutable_words.as_ref())
        else {
            return Presence::Present;
        };
        let Ok(mut words) = words_cell.try_borrow_mut() else {
            return Presence::Absent;
        };
        if screen::vacant_slot(self.slots, self.data.catalog, relation).is_some() {
            let demand = self
                .owner
                .demands()
                .full_columns((self.data.catalog, relation).into());
            let req = CatalogFillRequest {
                catalog: self.data.catalog,
                relation,
                demand: &demand,
                timing: FillTiming::Lazy,
            };
            let mut buffers = self.buffers.borrow_mut();
            let mut provider = provider_cell.borrow_mut();
            let mut log = self.log.borrow_mut();
            let _ignored = P::Fill::from((self.owner, &mut *buffers, &mut *provider))
                .fill_catalog_relation(
                    &req,
                    CatalogSlots {
                        slots: self.slots,
                        log: &mut log,
                    },
                    &mut words,
                );
        }
        Presence::Present
    }
}

impl<R, L, D, I, S, F, W> ScreenFileServicePort
    for FileScreenReader<'_, '_, FileInputsService<R, L, D, I>, S, F, W>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
    W: WorkerWriteServicePort<Store = S>,
{
    type Reader<'a>
        = S::Reader<'a>
    where
        Self: 'a;

    fn path(&self) -> SourcePath<'_> {
        self.data.path
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(<&[u8]>::from(self.data.source))
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.owner.lookup.intersects(self.data.tree, kinds)
    }
    fn tree(&self) -> &FileColumns {
        self.data.tree
    }
    fn parse(&self) -> ParseRecovery {
        self.data.parse
    }
    fn complete(&self) -> Completeness {
        self.data.completeness
    }
    fn words(&self) -> PositionWords<'_> {
        self.data.position_words
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        screen::read_in_part(&self.log.borrow())
    }
    fn rows_known(&self, relation: Relation) -> RowsKnown {
        match screen::complete_slot(self.slots, self.data.catalog, &self.log.borrow(), relation)
            .and_then(OnceCell::get)
        {
            Some(RelationSlot::Table(table)) => {
                if usize::from(self.reader_store.read(table).rows()) == 0_usize {
                    RowsKnown::NoRows
                } else {
                    RowsKnown::Rows
                }
            }
            Some(RelationSlot::Absent(_)) => RowsKnown::NoRows,
            Some(RelationSlot::Refused(_)) | None => RowsKnown::Unknown,
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        let Some(slot) =
            screen::complete_slot(self.slots, self.data.catalog, &self.log.borrow(), relation)
        else {
            return Facts::Unknown;
        };
        if slot.get().is_none()
            && !self.data.walk.project_supplied.contains(&relation)
            && self.lazy_fill_screen_slot(relation) == Presence::Absent
        {
            return Facts::Unknown;
        }
        if self.log.borrow().coverage_of(relation) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        match slot.get() {
            Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                Facts::Rows(self.reader_store.read(table))
            }
            Some(RelationSlot::Refused(_)) | None => Facts::Unknown,
        }
    }
    fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        if screen::is_symbol_column(self.data.catalog, relation, column) == Presence::Absent {
            return Facts::Unknown;
        }
        let reader = match screen::complete_slot(
            self.slots,
            self.data.catalog,
            &self.log.borrow(),
            relation,
        )
        .and_then(OnceCell::get)
        {
            Some(RelationSlot::Table(table)) => Some(self.reader_store.read(table)),
            Some(RelationSlot::Absent(_)) => None,
            Some(RelationSlot::Refused(_)) | None => return Facts::Unknown,
        };
        Facts::Rows(reader.into_iter().flat_map(move |rows| {
            (0_usize..usize::from(rows.rows())).map(move |idx| {
                let cursor = rows.column(column);
                let cell = match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => match slice.get(idx) {
                        Some(&cell) => cell,
                        None => return ScreenWord::Unknown,
                    },
                    DirectSlice::Translated => match u32::try_from(idx) {
                        Ok(index) => cursor.at(RowNumber::from(index)),
                        Err(_) => return ScreenWord::Unknown,
                    },
                };
                screen::decode_screen_word(cell)
            })
        }))
    }
    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        if let Some(dict) = self.borrowed_words {
            ScreenText::Direct(&dict[word])
        } else if let Some(dict) = self.frozen_words {
            ScreenText::Direct(&dict[word])
        } else if let Some(cell) = self.mutable_words.as_ref() {
            ScreenText::Lent(Ref::map(cell.borrow(), |dict| &dict[word]))
        } else {
            ScreenText::Direct(&[])
        }
    }
    fn field_words(&self) -> &[CellWord] {
        match self.data.field_words {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        }
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        let dictionaries = self.owner.relations.dictionaries();
        if let Some(dict) = self.borrowed_words {
            dictionaries.find(dict, spelling)
        } else if let Some(dict) = self.frozen_words {
            dictionaries.find(dict, spelling)
        } else if let Some(cell) = self.mutable_words.as_ref() {
            dictionaries.find(&**cell.borrow(), spelling)
        } else {
            TextLookup::Missing
        }
    }
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        screen::projection_domain_for(self.data.bound, binding, place)
    }
}

impl<P, F> FileEvalSessionServicePort for FileEvalWriter<'_, P, F>
where
    P: FileInputsServicePort,
    F: FactAccess,
{
    type Lookup = P::Lookup;
    fn lookup(&self) -> &Self::Lookup {
        self.lookup
    }
    type Instruments = P::Instruments;
    fn instruments(&self) -> &Self::Instruments {
        self.instruments
    }
    type Plan<'a, S>
        = FilePlanReader<'a, Self, S>
    where
        Self: 'a,
        S: Tables + 'a;
    type Resources<'a>
        = FileResourcesWriter<'a, Self>
    where
        Self: 'a;
    type LazyFill<'a, W>
        = LazyCatalogFillWriter<'a, Self, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;

    fn plan<'a, S>(
        &'a self,
        inputs: &'a FileInputs<'a, S>,
        cache: &'a mut FileFactCache<S>,
    ) -> Self::Plan<'a, S>
    where
        S: Tables,
    {
        Self::Plan::from((self, inputs, cache))
    }

    fn resources<'a>(
        &'a self,
        resources: FileResources<'a>,
        symbols: &'a mut Dictionary,
    ) -> Self::Resources<'a> {
        Self::Resources::from((self, resources, symbols))
    }
}

impl<R, L, D, I: Instruments, W: WorkerWriteServicePort<Store = S>, S: Tables>
    CacheResetServicePort<S> for FileResetWriter<'_, FileInputsService<R, L, D, I>, W>
{
    fn release_all(&mut self, cache: &mut FileFactCache<S>) {
        for cell in &mut cache.slots {
            if let Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) = cell.take() {
                self.buffers.release(table);
            }
        }
        cache.log.clear();
    }

    fn reset(&mut self, cache: &mut FileFactCache<S>, catalog_len: Count) {
        self.owner
            .instruments
            .measure(ScanPoint::ScanResetFacts.into(), || {
                self.release_all(cache);
                cache
                    .slots
                    .resize_with(usize::from(catalog_len), OnceCell::new);
            });
    }
}

impl<R, L, D, I, W, S, F> CatalogFillServicePort<S>
    for CatalogFillWriter<'_, '_, FileInputsService<R, L, D, I>, W, F>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
    F: FactAccess,
{
    fn fill_catalog_relation(
        &mut self,
        req: &CatalogFillRequest<'_>,
        facts: CatalogSlots<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        let Some(cell) = cache::catalog_slot(facts.slots, req)? else {
            return Ok(());
        };
        let fallback = Shape::from(Vec::new());
        let shape = cache::relation_shape(req.catalog, req.relation, &fallback);
        let prepared = self.buffers.prepare(shape);
        let mut filler = self.buffers.write_filled(&prepared);
        let safe = self
            .owner
            .demands
            .safe_whole_demand((req.catalog, req.relation).into(), req.demand);
        let LentProvider {
            facts: provider_facts,
            file_words,
            language,
            bounds,
            reserved,
            word_cache,
        } = &mut *self.provider;
        let answer = F::Fill::from((&mut **provider_facts, &mut filler)).fill(
            req.relation,
            &safe,
            file_words,
        );
        if cache::record_fill_answer(facts.log, req.relation, answer) == Presence::Absent {
            drop(filler);
            let empty = self
                .buffers
                .write(&prepared, RowCount::from(0_usize))
                .finish();
            let _set = cell.set(RelationSlot::Absent(empty));
            return Ok(());
        }
        let meta = cache::catalog_fill_meta(language, req.relation, *bounds, reserved);
        let file_dict: &Dictionary = file_words;
        let validated = FillWriterServicePort::filled(filler)
            .map_err(|error| FileRefusal::Fill {
                relation: cache::catalog_name(req),
                error,
            })
            .and_then(|slot| {
                R::Write::from((&self.owner.relations, &mut *self.buffers))
                    .validate_and_bind_catalog_fill(
                        req.catalog,
                        &meta,
                        &slot,
                        &mut FillWordState {
                            file_dict,
                            run_dict: run_words,
                            word_cache,
                        },
                    )
            });
        cache::finish_fill_slot(facts.log, req, cell, validated)
    }
}

impl<P, F, W, S> LazyCatalogFillServicePort<S>
    for LazyCatalogFillWriter<'_, FileEvalWriter<'_, P, F>, W>
where
    P: FileInputsServicePort,
    F: FactAccess,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
{
    fn fill_lazy_relation(
        &mut self,
        req: &CatalogFillRequest<'_>,
        bound: &BoundPrograms,
        facts: CatalogSlots<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<Presence, FileRefusal> {
        let Some(provider_cell) = self.eval.provider.as_ref() else {
            return Ok(Presence::Absent);
        };
        let resolved_demand = self.eval.demands.resolve_whole_demand(
            bound,
            (req.catalog, req.relation).into(),
            req.demand,
        );
        let Some(cell) = cache::catalog_slot(facts.slots, req)? else {
            return Ok(Presence::Present);
        };
        let fallback = Shape::from(Vec::new());
        let shape = cache::relation_shape(req.catalog, req.relation, &fallback);
        let prepared = self.buffers.prepare(shape);
        let mut filler = self.buffers.write_filled(&prepared);
        let safe = self
            .eval
            .demands
            .safe_whole_demand((req.catalog, req.relation).into(), &resolved_demand);
        let mut provider = provider_cell.borrow_mut();
        let LentProvider {
            facts: provider_facts,
            file_words,
            language,
            bounds,
            reserved,
            word_cache,
        } = &mut *provider;
        let answer = F::Fill::from((&mut **provider_facts, &mut filler)).fill(
            req.relation,
            &safe,
            file_words,
        );
        if cache::record_fill_answer(facts.log, req.relation, answer) == Presence::Absent {
            drop(filler);
            let empty = self
                .buffers
                .write(&prepared, RowCount::from(0_usize))
                .finish();
            let _set = cell.set(RelationSlot::Absent(empty));
            return Ok(Presence::Present);
        }
        let meta = cache::catalog_fill_meta(language, req.relation, *bounds, reserved);
        let file_dict: &Dictionary = file_words;
        let validated = FillWriterServicePort::filled(filler)
            .map_err(|error| FileRefusal::Fill {
                relation: cache::catalog_name(req),
                error,
            })
            .and_then(|slot| {
                <P::Relations as FileRelationsServicePort>::Write::from((
                    self.eval.relations,
                    &mut *self.buffers,
                ))
                .validate_and_bind_catalog_fill(
                    req.catalog,
                    &meta,
                    &slot,
                    &mut FillWordState {
                        file_dict,
                        run_dict: run_words,
                        word_cache,
                    },
                )
            });
        cache::finish_fill_slot(facts.log, req, cell, validated)?;
        Ok(Presence::Present)
    }
}

impl<Eval, S, W> RelationFillServicePort for FilePlanFillWriter<'_, FilePlanReader<'_, Eval, S>, W>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
    W: WorkerWriteServicePort<Store = S>,
{
    fn fill(mut self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        let mut demanded = self.plan.demanded_catalog.borrow_mut();
        let Some(due) =
            self.plan
                .data
                .requested_fill(relation, &self.plan.cache.slots, &mut demanded)?
        else {
            return Ok(());
        };
        drop(demanded);
        let rel = due.relation;
        let req = CatalogFillRequest {
            catalog: self.plan.data.catalog,
            relation: rel,
            demand,
            timing: FillTiming::Lazy,
        };
        let filled = Eval::LazyFill::from((self.plan.eval, &mut self.writes))
            .fill_lazy_relation(
                &req,
                self.plan.data.bound,
                (&mut *self.plan.cache).into(),
                self.symbols,
            )
            .map_err(|err| cache::record_refusal(self.plan.data.refusal_out, &err))?;
        if filled == Presence::Absent {
            cache::record_unavailable_if_claimed(
                &mut self.plan.cache.log,
                self.plan.data.file_language,
                self.plan.data.walk,
                rel,
            );
            let fallback = Shape::from(Vec::new());
            let prepared = self.writes.prepare(cache::relation_shape(
                self.plan.data.catalog,
                rel,
                &fallback,
            ));
            let empty = self
                .writes
                .write(&prepared, RowCount::from(0_usize))
                .finish();
            if let Some(cell) = self.plan.cache.slots.get(usize::from(due.ordinal)) {
                let _set = cell.set(RelationSlot::Absent(empty));
            }
        }
        Ok(())
    }
}

impl<Eval, S> PlanInputs<S> for FilePlanReader<'_, Eval, S>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
{
    type TreeReader = Eval::Lookup;

    fn tree_reader(&self) -> &Self::TreeReader {
        self.lookup
    }
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        self.data.facts(
            relation,
            &self.cache.slots,
            &mut self.demanded_catalog.borrow_mut(),
        )
    }
    type Fill<'job, W>
        = FilePlanFillWriter<'job, Self, W>
    where
        Self: 'job,
        W: WorkerWriteServicePort<Store = S> + 'job;
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table> {
        plan::withheld_input(Count::from(usize::from(place.input)))
    }
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.data.hosted_entry(number) {
            Some(Ok(table)) => HeldRows::Held(table.clone()),
            Some(Err(_)) | None => HeldRows::Withheld(u32::from(number).into()),
        }
    }
    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        plan::withheld_input(Count::from(usize::from(number)))
    }
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(u32::from(place.input).into())
    }
    fn tree(&self) -> &FileColumns {
        self.data.tree
    }
    fn phase(&self) -> RunPhase<'_> {
        plan::file_phase(self.data.file)
    }
    fn kind_words(&self) -> &[CellWord] {
        self.data.kind_words
    }
    fn field_words(&self) -> FieldWords<'_> {
        match self.data.field_words {
            FieldWords::Fixed(words) => FieldWords::Fixed(words),
            FieldWords::File(words) => FieldWords::File(words),
        }
    }
    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        self.data.native_extent(relation, &self.cache.slots)
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        self.data.text_kinds
    }
}

impl<Eval, S> FilePlanServicePort<S> for FilePlanReader<'_, Eval, S>
where
    Eval: FileEvalSessionServicePort,
    S: Tables,
{
    type Instruments = Eval::Instruments;
    fn instruments(&self) -> &Self::Instruments {
        self.instruments
    }
    fn take_demanded_catalog(&mut self) -> DemandedRelations {
        DemandedRelations(core::mem::take(self.demanded_catalog.get_mut()))
    }
    fn fact_cache(&self) -> &FileFactCache<S> {
        self.cache
    }
}

impl<P, F> Resources for FileResourcesWriter<'_, FileEvalWriter<'_, P, F>>
where
    P: FileInputsServicePort,
    F: FactAccess,
{
    type Render<'a>
        = &'a mut Self
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        plan::lookup_path(self.resources.paths, file)
    }
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        plan::resolve_capture_path(self.resources.paths, file)
    }
    fn absent_word(&self) -> TextId {
        self.resources.absent
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        self
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(<&[u8]>::from(self.resources.source))
    }
    fn words(&self) -> &Dictionary {
        self.symbols
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.eval
            .relations
            .dictionaries()
            .intern(self.symbols, text)
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.eval
            .relations
            .dictionaries()
            .find(&*self.symbols, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.symbols
    }
}

impl<P, F> RenderRows for &mut FileResourcesWriter<'_, FileEvalWriter<'_, P, F>>
where
    P: FileInputsServicePort,
    F: FactAccess,
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        let relations = self.eval.relations;
        let provider_opt = self.eval.provider.as_ref();
        let symbols = &mut *self.symbols;
        requests.map(move |request| {
            let Some(provider_cell) = provider_opt else {
                return Err(plan::no_renderer());
            };
            let mut provider = provider_cell.borrow_mut();
            let LentProvider {
                facts, file_words, ..
            } = &mut *provider;
            let outcome = facts
                .render(request, file_words)
                .map_err(plan::render_refused)?;
            if let RenderOutcome::Rendered(id) = outcome {
                let spelling = TextBytes::from(&file_words[id]);
                return Ok(RenderOutcome::Rendered(
                    relations.dictionaries().intern(symbols, spelling),
                ));
            }
            Ok(outcome)
        })
    }
}
