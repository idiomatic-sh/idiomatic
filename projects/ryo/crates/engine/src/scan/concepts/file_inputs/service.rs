//! Whole catalog relation filling (`fill_catalog_relation`), `FileFactCache` / `WordSlice`
//! operations, and `ScreenFileServicePort`, `PlanInputs`, and `Resources` implementations over
//! `FileInputsReader` and `FileResourcesReader`.
use super::interface::{
    CacheResetServicePort, CatalogFillServicePort, FileInputsServicePort, FilePlanServicePort,
};
use super::types::FailedRelations;
use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    LentProvider, RelationCoverage, RelationSlot, RunWordsView, WordSlice,
};
use crate::demand::interface::DemandServicePort;
use crate::demand::types::DemandRelation;
use crate::scan::concepts::file_relations::interface::RelationWriteServicePort as _;
use crate::scan::concepts::file_relations::types::FillWordState;
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;

use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;

use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileLanguage, ScanPoint};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenText,
    ScreenWord,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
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
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::DirectSlice;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::cell::{Cell, RefCell};

use ryo_relations::catalog::types::Relation;

use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::iter::FilterMap;

use std::vec::IntoIter;
mod cache;
mod plan;

impl FromIterator<TextId> for WordSlice {
    /// Builds a vocabulary slice from interned dictionary `TextId`s.
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = TextId>,
    {
        Self(Cow::Owned(
            iter.into_iter()
                .map(|id| CellWord::from(u64::from(u32::from(id))))
                .collect(),
        ))
    }
}
impl AsRef<[CellWord]> for WordSlice {
    /// Borrows the underlying slice of vocabulary words.
    #[inline]
    fn as_ref(&self) -> &[CellWord] {
        self.0.as_ref()
    }
}

/// Keep all file borrows local to the worker that supplied them.
pub(super) struct FileInputsReader<'a, 'f, P, S: Tables, F, W = ()> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Store selected for read-only lending.
    reader_store: &'a S,
    /// State borrowed for this file only.
    data: FileInputs<'a, 'f, S, F, W>,
}
impl<'a, 'f, P, S: Tables, F, W> FileInputsReader<'a, 'f, P, S, F, W> {
    /// Bind the file loan.
    pub(super) fn with(
        policy: &'a P,
        reader_store: &'a S,
        data: FileInputs<'a, 'f, S, F, W>,
    ) -> Self {
        Self {
            policy,
            reader_store,
            data,
        }
    }
}
impl<'a, 'f, P, S: Tables, F, W> From<(&'a P, &'a S, FileInputs<'a, 'f, S, F, W>)>
    for FileInputsReader<'a, 'f, P, S, F, W>
{
    fn from((policy, reader_store, data): (&'a P, &'a S, FileInputs<'a, 'f, S, F, W>)) -> Self {
        Self::with(policy, reader_store, data)
    }
}
/// Keep all file borrows local to the worker that supplied them.
pub(super) struct FileResourcesReader<'a, 'f, P, F> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// State borrowed for this file only.
    data: FileResources<'a, 'f, F>,
}
impl<'a, 'f, P, F> FileResourcesReader<'a, 'f, P, F> {
    /// Bind the file loan.
    pub(super) fn with(policy: &'a P, data: FileResources<'a, 'f, F>) -> Self {
        Self { policy, data }
    }
}
impl<'a, 'f, P, F> From<(&'a P, FileResources<'a, 'f, F>)> for FileResourcesReader<'a, 'f, P, F> {
    fn from((policy, data): (&'a P, FileResources<'a, 'f, F>)) -> Self {
        Self::with(policy, data)
    }
}
impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, W: WorkerWriteServicePort<Store = S>>
    ScreenFileServicePort for FileInputsReader<'_, '_, Words, S, F, W>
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
        self.policy.lookup().intersects(self.data.tree, kinds)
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
        match self.data.position_words {
            Some(words) => PositionWords::Projected(words),
            None => PositionWords::NotProjected,
        }
    }

    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        self.data.read_in_part()
    }

    fn rows_known(&self, relation: Relation) -> RowsKnown {
        match self.data.complete_slot(relation).and_then(OnceCell::get) {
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
        self.screen_facts(relation)
    }
    fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if CatalogView::from((self.data.catalog, relation))
            .kinds
            .get(col_idx)
            != Some(&CellKind::Symbol)
        {
            return Facts::Unknown;
        }
        let reader = match self.data.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => Some(self.reader_store.read(table)),
            Some(RelationSlot::Absent(_)) => None,
            Some(RelationSlot::Refused(_)) | None => return Facts::Unknown,
        };
        Facts::Rows(reader.into_iter().flat_map(move |rows| {
            (0_usize..usize::from(rows.rows())).map(move |idx| {
                let cursor = rows.column(column);
                let cell = match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => {
                        let Some(&cell) = slice.get(idx) else {
                            return ScreenWord::Unknown;
                        };
                        cell
                    }
                    DirectSlice::Translated => {
                        let Ok(index) = u32::try_from(idx) else {
                            return ScreenWord::Unknown;
                        };
                        cursor.at(RowNumber::from(index))
                    }
                };
                let Ok(id) = u32::try_from(u64::from(cell)) else {
                    return ScreenWord::Unknown;
                };
                ScreenWord::Known(TextId::from(id))
            })
        }))
    }

    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        self.data.word_text(word)
    }

    fn field_words(&self) -> &[CellWord] {
        match self.data.field_words {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        }
    }

    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        match &self.data.run_words_view {
            RunWordsView::Borrowed(dict) => {
                self.policy.relations().dictionaries().find(*dict, spelling)
            }
            RunWordsView::Frozen(dict) => {
                self.policy.relations().dictionaries().find(*dict, spelling)
            }
            RunWordsView::Lazy(cell) => self
                .policy
                .relations()
                .dictionaries()
                .find(&**cell.borrow(), spelling),
        }
    }

    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        self.data.projection_domain(binding, place)
    }
}

/// A query's relation demand bound to the session writer, inputs, and mutable run dictionary.
pub(super) struct CatalogWriter<'a, Inputs, W> {
    /// The active file and its outstanding demands.
    inputs: &'a mut Inputs,
    /// Exclusive write capability for this fill.
    writes: W,
    /// Run dictionary receiving the translated spellings.
    words: &'a mut Dictionary,
}

impl<'a, Inputs, W> CatalogWriter<'a, Inputs, W> {
    /// Borrow the resources already selected by this evaluation.
    pub(super) fn with(inputs: &'a mut Inputs, writes: W, words: &'a mut Dictionary) -> Self {
        Self {
            inputs,
            writes,
            words,
        }
    }
}
impl<'a, Inputs, W> From<(&'a mut Inputs, W, &'a mut Dictionary)> for CatalogWriter<'a, Inputs, W> {
    fn from((inputs, writes, words): (&'a mut Inputs, W, &'a mut Dictionary)) -> Self {
        Self::with(inputs, writes, words)
    }
}

impl<
    S: Tables,
    F: FactAccess,
    Words: FileInputsServicePort,
    Loan,
    W: WorkerWriteServicePort<Store = S>,
> RelationFillServicePort for CatalogWriter<'_, FileInputsReader<'_, '_, Words, S, F, Loan>, W>
{
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        let Self {
            inputs,
            writes: mut writer,
            words: symbols,
        } = self;
        let buffers = &mut writer;
        let Some(due) = inputs.data.requested_fill(relation)? else {
            return Ok(());
        };
        let rel = due.relation;
        let slot_cell = due.slot;
        let Some(provider) = inputs.data.provider.as_ref() else {
            if inputs.data.file_language != FileLanguage::Unclaimed
                && !inputs.data.walk.absent_coverage.contains(&rel)
            {
                inputs.policy.record_unavailable(inputs.data.cache, rel);
            }
            let empty_shape = Shape::from(Vec::new());
            let shape = CatalogView::from((inputs.data.catalog, rel))
                .shape
                .unwrap_or(&empty_shape);
            let prepared = buffers.prepare(shape);
            let empty = buffers.write(&prepared, RowCount::from(0_usize)).finish();
            let _set = slot_cell.set(RelationSlot::Absent(empty));
            return Ok(());
        };
        let req = CatalogFillRequest {
            catalog: inputs.data.catalog,
            relation: rel,
            demand: &inputs.policy.demands().resolve_whole_demand(
                inputs.data.bound,
                DemandRelation::from((inputs.data.catalog, rel)),
                demand,
            ),
            facts: inputs.data.cache,
            timing: FillTiming::Lazy,
        };
        Words::Fill::from((inputs.policy, buffers, provider))
            .fill_catalog_relation(&req, symbols)
            .map_err(|err| plan::record_refusal(inputs.data.refusal_out, &err))
    }
}

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, Loan> PlanInputs<S>
    for FileInputsReader<'_, '_, Words, S, F, Loan>
{
    type TreeReader = Words::Lookup;
    fn tree_reader(&self) -> &Self::TreeReader {
        self.policy.lookup()
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        self.data.facts(relation)
    }

    type Fill<'job, W>
        = CatalogWriter<'job, Self, W>
    where
        Self: 'job,
        W: WorkerWriteServicePort<Store = S> + 'job;

    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(place.input))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        self.data.hosted(number)
    }

    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(number))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }

    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(u32::from(place.input).into())
    }

    fn tree(&self) -> &FileColumns {
        self.data.tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(u64::from(u32::from(self.data.file))))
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
        self.data.native_extent(relation)
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        self.data.text_kinds
    }
}

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort> FilePlanServicePort
    for FileInputsReader<'_, '_, Words, S, F>
{
    fn take_demanded_catalog(&self) -> Vec<Relation> {
        self.data.demanded_catalog.take()
    }
}
impl<Words: FileInputsServicePort, F: FactAccess> Resources
    for FileResourcesReader<'_, '_, Words, F>
{
    type Render<'a>
        = &'a mut Self
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        self.data.path(file)
    }
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        self.data.capture_path(file)
    }
    fn absent_word(&self) -> TextId {
        self.data.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        self
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(<&[u8]>::from(self.data.source))
    }

    fn words(&self) -> &Dictionary {
        self.data.symbols
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.policy
            .relations()
            .dictionaries()
            .intern(self.data.symbols, text)
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.policy
            .relations()
            .dictionaries()
            .find(&*self.data.symbols, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.data.symbols
    }
}

impl<P: FileInputsServicePort, F: FactAccess> RenderRows
    for &mut FileResourcesReader<'_, '_, P, F>
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(move |request| {
            let outcome = self.data.render(request)?;
            if let RenderOutcome::Rendered(id) = outcome {
                let file_words = self.data.file_words.ok_or_else(plan::no_renderer)?.borrow();
                let spelling = TextBytes::from(&file_words[id]);
                return Ok(RenderOutcome::Rendered(
                    self.policy
                        .relations()
                        .dictionaries()
                        .intern(self.data.symbols, spelling),
                ));
            }
            Ok(outcome)
        })
    }
}
/// Syntax and file word operations shared by all input views.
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
    /// Bind worker policies.
    pub(super) fn new(relations: R, lookup: L, demands: D, instruments: I) -> Self {
        Self {
            relations,
            lookup,
            demands,
            instruments,
        }
    }
}
impl<R: FileRelationsServicePort, L: TreeLookupServicePort, D: DemandServicePort, I: Instruments>
    FileInputsServicePort for FileInputsService<R, L, D, I>
{
    type Plan<'a, 'f, S, F>
        = FileInputsReader<'a, 'f, Self, S, F>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a;
    type Screen<'a, 'f, S, F, W>
        = FileInputsReader<'a, 'f, Self, S, F, W>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    type Resources<'a, 'f, F>
        = FileResourcesReader<'a, 'f, Self, F>
    where
        Self: 'a,
        F: FactAccess + 'f,
        'f: 'a;
    type Relations = R;
    type Lookup = L;
    type Demands = D;
    fn demands(&self) -> &D {
        &self.demands
    }
    fn relations(&self) -> &R {
        &self.relations
    }
    fn lookup(&self) -> &L {
        &self.lookup
    }
    type Reset<'a, W>
        = ResetWriter<'a, Self, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    type Fill<'a, 'f, W, F>
        = FileFillWriter<'a, 'f, Self, W, F>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}
/// A worker lending its vacant slots back to the pool.
pub(super) struct ResetWriter<'a, P, W> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Exclusive loan of the worker’s table writer.
    buffers: &'a mut W,
}
impl<'a, P, W> ResetWriter<'a, P, W> {
    /// Borrow only the resources used by this session.
    pub(super) fn with(policy: &'a P, buffers: &'a mut W) -> Self {
        Self { policy, buffers }
    }
}
impl<'a, P, W> From<(&'a P, &'a mut W)> for ResetWriter<'a, P, W> {
    fn from((policy, buffers): (&'a P, &'a mut W)) -> Self {
        Self::with(policy, buffers)
    }
}
impl<
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
> CacheResetServicePort<S> for ResetWriter<'_, FileInputsService<R, L, D, I>, W>
{
    fn release_all(&mut self, cache: &mut FileFactCache<S>) {
        for cell in &mut cache.slots {
            if let Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) = cell.take() {
                self.buffers.release(table);
            }
        }
        cache.partial_relations.borrow_mut().clear();
        cache.partials.borrow_mut().clear();
        cache.lazy_failed_relations.borrow_mut().clear();
        cache.lazy_state.set(LazyFillState::Clean);
    }

    fn reset(&mut self, cache: &mut FileFactCache<S>, catalog_len: Count) {
        let kit = &self.policy.instruments;
        kit.measure(ScanPoint::ScanResetFacts.into(), || {
            self.release_all(cache);
            *cache = FileFactCache::from(catalog_len);
        });
    }
}
/// A scoped provider with its destination worker.
pub(super) struct FileFillWriter<'a, 'f, P, W, F> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Exclusive loan of the worker’s table writer.
    buffers: &'a mut W,
    /// Language facts lent for this file.
    provider: &'a LentProvider<'a, 'f, F>,
}
impl<'a, 'f, P, W, F> FileFillWriter<'a, 'f, P, W, F> {
    /// Borrow only the resources used by this session.
    pub(super) fn with(
        policy: &'a P,
        buffers: &'a mut W,
        provider: &'a LentProvider<'a, 'f, F>,
    ) -> Self {
        Self {
            policy,
            buffers,
            provider,
        }
    }
}
impl<'a, 'f, P, W, F> From<(&'a P, &'a mut W, &'a LentProvider<'a, 'f, F>)>
    for FileFillWriter<'a, 'f, P, W, F>
{
    fn from((policy, buffers, provider): (&'a P, &'a mut W, &'a LentProvider<'a, 'f, F>)) -> Self {
        Self::with(policy, buffers, provider)
    }
}
impl<S: Tables> IntoIterator for FileFactCache<S> {
    type Item = S::Table;
    type IntoIter = FilterMap<
        IntoIter<OnceCell<RelationSlot<S::Table>>>,
        fn(OnceCell<RelationSlot<S::Table>>) -> Option<S::Table>,
    >;
    fn into_iter(self) -> Self::IntoIter {
        self.slots
            .into_iter()
            .filter_map(|slot| match slot.into_inner() {
                Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => Some(table),
                Some(RelationSlot::Refused(_)) | None => None,
            })
    }
}

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, W: WorkerWriteServicePort<Store = S>>
    FileInputsReader<'_, '_, Words, S, F, W>
{
    /// Fill an eligible catalog slot on demand and lend only complete rows.
    fn screen_facts(&self, relation: Relation) -> Facts<S::Reader<'_>> {
        let Some(slot) = self.data.complete_slot(relation) else {
            return Facts::Unknown;
        };
        if slot.get().is_none()
            && !self.data.walk.project_supplied.contains(&relation)
            && let (Some(provider), Some(buffers_cell), RunWordsView::Lazy(words_cell)) = (
                self.data.provider.as_ref(),
                self.data.lazy_buffers,
                &self.data.run_words_view,
            )
        {
            let req = CatalogFillRequest {
                catalog: self.data.catalog,
                relation,
                demand: &self
                    .policy
                    .demands()
                    .full_columns(DemandRelation::from((self.data.catalog, relation))),
                facts: self.data.cache,
                timing: FillTiming::Lazy,
            };
            // An outstanding text loan must not be invalidated by dictionary growth.
            let Ok(mut words) = words_cell.try_borrow_mut() else {
                return Facts::Unknown;
            };
            let _res = Words::Fill::from((self.policy, &mut *buffers_cell.borrow_mut(), provider))
                .fill_catalog_relation(&req, &mut words);
        }
        if RelationCoverage::from((self.data.cache, relation)) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        match slot.get() {
            Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                Facts::Rows(self.reader_store.read(table))
            }
            Some(RelationSlot::Refused(_)) | None => Facts::Unknown,
        }
    }
}
impl<S: Tables> From<Count> for FileFactCache<S> {
    /// Creates an empty cache sized to `relation_count` catalog slots.
    fn from(relation_count: Count) -> Self {
        Self {
            slots: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(relation_count))
                .collect(),
            partial_relations: RefCell::new(Vec::new()),
            partials: RefCell::new(Vec::new()),
            lazy_failed_relations: RefCell::new(Vec::new()),
            lazy_state: Cell::new(LazyFillState::Clean),
        }
    }
}

impl<S: Tables> From<&FileFactCache<S>> for FailedRelations {
    fn from(cache: &FileFactCache<S>) -> Self {
        Self(cache.lazy_failed_relations.borrow().clone())
    }
}
impl<S: Tables> From<&FileFactCache<S>> for LazyFillState {
    fn from(cache: &FileFactCache<S>) -> Self {
        cache.lazy_state.get()
    }
}
impl<S: Tables> From<&FileFactCache<S>> for Count {
    fn from(cache: &FileFactCache<S>) -> Self {
        Self::from(cache.partials.borrow().len())
    }
}
impl<S: Tables> From<(&FileFactCache<S>, Relation)> for RelationCoverage {
    fn from((cache, relation): (&FileFactCache<S>, Relation)) -> Self {
        if cache.partial_relations.borrow().contains(&relation) {
            Self::Partial
        } else {
            Self::Complete
        }
    }
}
impl<S: Tables> Debug for FileFactCache<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileFactCache))
            .field(stringify!(slots), &self.slots.len())
            .field(stringify!(lazy_state), &self.lazy_state)
            .finish_non_exhaustive()
    }
}

impl<
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
    F: FactAccess,
> CatalogFillServicePort<S> for FileFillWriter<'_, '_, FileInputsService<R, L, D, I>, W, F>
{
    fn fill_catalog_relation(
        &mut self,
        req: &CatalogFillRequest<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        let Some(cell) = req.vacant()? else {
            return Ok(());
        };
        let fallback = Shape::from(Vec::new());
        let shape = CatalogView::from((req.catalog, req.relation))
            .shape
            .unwrap_or(&fallback);
        let prepared = self.buffers.prepare(shape);
        let mut filler = self.buffers.write_filled(&prepared);
        let safe = self.policy.demands.safe_whole_demand(
            DemandRelation::from((req.catalog, req.relation)),
            req.demand,
        );
        let provider = self.provider;
        let answer = F::Fill::from((&mut **provider.facts.borrow_mut(), &mut filler)).fill(
            req.relation,
            &safe,
            &mut provider.file_words.borrow_mut(),
        );
        if self.policy.record_answer(req, answer) == Presence::Absent {
            drop(filler);
            let empty = self
                .buffers
                .write(&prepared, RowCount::from(0_usize))
                .finish();
            let _set = cell.set(RelationSlot::Absent(empty));
            return Ok(());
        }
        let answer = FillWriterServicePort::filled(filler)
            .map_err(|error| FileRefusal::Fill {
                relation: req.name(),
                error,
            })
            .and_then(|slot| {
                R::Write::from((&self.policy.relations, &mut *self.buffers))
                    .validate_and_bind_catalog_fill(
                        req.catalog,
                        &provider.bounds_for(req.relation),
                        &slot,
                        &mut FillWordState {
                            file_dict: &provider.file_words.borrow(),
                            run_dict: run_words,
                            word_cache: &mut provider.word_cache.borrow_mut(),
                        },
                    )
            });
        self.policy.finish(req, cell, answer)
    }
}
