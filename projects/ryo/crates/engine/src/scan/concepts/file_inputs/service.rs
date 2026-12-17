//! Whole catalog relation filling (`fill_catalog_relation`), `FileFactCache` / `WordSlice`
//! operations, and `ScreenFileServicePort`, `PlanInputs`, and `Resources` implementations over
//! `FileInputsReader` and `FileResourcesReader`.
use crate::scan::constants::EMPTY_BYTES;
use crate::scan::constants::NO_NUMBERED_FILE_RENDER;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::operator_catalog::errors::RenderRefusal;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use std::path::Path;
use std::sync::Arc;

use super::constants::UNAVAILABLE_CAPABILITY;
use super::interface::{
    CacheResetServicePort, CatalogFillServicePort, FileInputsServicePort, FilePlanServicePort,
};
use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    RelationCoverage, RelationSlot, RunWordsView, WordSlice,
};
use super::types::{FailedRelations, LentProvider};
use crate::scan::concepts::catalog_snapshot::types::CapturedExtent;
use crate::scan::concepts::catalog_snapshot::types::CapturedName;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::demand::service as demand;

use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, RelationWriteServicePort as _,
};
use crate::scan::concepts::file_relations::types::{CatalogFillMeta, FillWordState};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::PartialRead;
use crate::scan::types::{FileLanguage, ScanPoint};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenText,
    ScreenWord,
};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_programs::bind::types::{BoundCutView, BoundInputView};
use std::cell::Ref;

use ryo_operators::operator_catalog::errors::FillMessage;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::steps::types::RelationInput;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{CrossingBound, RuleCut};
use ryo_programs::bind::types::InputSource;
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;

use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};

impl FromIterator<TextId> for WordSlice {
    /// Builds a vocabulary slice from interned dictionary `TextId`s.
    fn from_iter<T: IntoIterator<Item = TextId>>(ids: T) -> Self {
        Self(Cow::Owned(
            ids.into_iter()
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
impl<S: Tables> AsRef<[OnceCell<RelationSlot<S::Table>>]> for FileFactCache<S> {
    fn as_ref(&self) -> &[OnceCell<RelationSlot<S::Table>>] {
        &self.slots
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
/// Stashes the first typed [`FileRefusal`] in `out` and wraps its text as `OperatorFault::Fill`.
fn record_refusal(
    out: Option<&RefCell<Option<FileRefusal>>>,
    refusal: &FileRefusal,
) -> OperatorFault {
    if let Some(slot) = out {
        let mut guard = slot.borrow_mut();
        if guard.is_none() {
            *guard = Some(refusal.clone());
        }
    }
    OperatorFault::Fill(FillMessage::from(refusal.to_string()))
}

/// Keep all file borrows local to the worker that supplied them.
pub(super) struct FileInputsReader<'a, 'f, P, S: Tables, F, W = ()> {
    policy: &'a P,
    data: FileInputs<'a, 'f, S, F, W>,
}
impl<'a, 'f, P, S: Tables, F, W> FileInputsReader<'a, 'f, P, S, F, W> {
    pub(super) fn with(policy: &'a P, data: FileInputs<'a, 'f, S, F, W>) -> Self {
        Self { policy, data }
    }
}
impl<'a, 'f, P, S: Tables, F, W> From<(&'a P, FileInputs<'a, 'f, S, F, W>)>
    for FileInputsReader<'a, 'f, P, S, F, W>
{
    fn from((policy, data): (&'a P, FileInputs<'a, 'f, S, F, W>)) -> Self {
        Self::with(policy, data)
    }
}
/// Keep all file borrows local to the worker that supplied them.
pub(super) struct FileResourcesReader<'a, 'f, P, F> {
    policy: &'a P,
    data: FileResources<'a, 'f, F>,
}
impl<'a, 'f, P, F> FileResourcesReader<'a, 'f, P, F> {
    pub(super) fn with(policy: &'a P, data: FileResources<'a, 'f, F>) -> Self {
        Self { policy, data }
    }
}
impl<'a, 'f, P, F> From<(&'a P, FileResources<'a, 'f, F>)> for FileResourcesReader<'a, 'f, P, F> {
    fn from((policy, data): (&'a P, FileResources<'a, 'f, F>)) -> Self {
        Self::with(policy, data)
    }
}
impl<
    S: Tables,
    F: FactAccess,
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
> ScreenFileServicePort for FileInputsReader<'_, '_, FileInputsService<R, L, I>, S, F, W>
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
        let partials = self.data.cache.partial_relations.borrow();
        if partials.is_empty() {
            Cow::Borrowed(&[])
        } else {
            Cow::Owned(partials.clone())
        }
    }

    fn rows_known(&self, relation: Relation) -> RowsKnown {
        match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => {
                if usize::from(self.data.reader_store.read(table).rows()) == 0_usize {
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
        let Some(slot) = self.complete_slot(relation) else {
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
                demand: &demand::full_columns(self.data.catalog, relation),
                facts: self.data.cache,
                timing: FillTiming::Lazy,
            };
            let _res = <FileInputsService<R, L, I> as FileInputsServicePort>::Fill::from((
                self.policy,
                &mut *buffers_cell.borrow_mut(),
                provider,
            ))
            .fill_catalog_relation(&req, &mut words_cell.borrow_mut());
        }
        if RelationCoverage::from((self.data.cache, relation)) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        match slot.get() {
            Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                Facts::Rows(self.data.reader_store.read(table))
            }
            Some(RelationSlot::Refused(_)) | None => Facts::Unknown,
        }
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
        let reader = match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => Some(self.data.reader_store.read(table)),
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
        match &self.data.run_words_view {
            RunWordsView::Borrowed(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Frozen(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Lazy(cell) => {
                ScreenText::Lent(Ref::map(cell.borrow(), |dict| &dict[word]))
            }
        }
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
        if let RuleCut::Split(cut) = BoundCutView::from((self.data.bound, binding)).0
            && let Some(crossing) = cut.crossing.get(usize::from(place.input))
            && matches!(
                crossing.bound,
                CrossingBound::KeyedBy { .. }
                    | CrossingBound::Reachable(_)
                    | CrossingBound::BelowAncestorDomain(_)
            )
        {
            DomainDemand::Needed
        } else {
            DomainDemand::Unneeded
        }
    }
}

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, W>
    FileInputsReader<'_, '_, Words, S, F, W>
{
    /// Borrows the slot for `relation` when it is not recorded as partial.
    fn complete_slot(&self, relation: Relation) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        (RelationCoverage::from((self.data.cache, relation)) != RelationCoverage::Partial)
            .then(|| {
                self.data.cache.as_ref().get(usize::from(
                    CatalogView::from((self.data.catalog, relation)).number,
                ))
            })
            .flatten()
    }

    /// Resolves `number` through the active binding's declared `HostSource`s so distinct
    /// suppliers sharing a [`HostedNumber`] in the same load never collide.
    fn hosted_entry(&self, number: HostedNumber) -> Option<&Result<S::Table, FileRefusal>> {
        let source = self
            .data
            .binding_hosted
            .iter()
            .find(|src| src.table == number)?;
        self.data.hosted.get(source)
    }

    /// Records that this binding demanded catalog `relation` via `PlanInputs::facts` or `fill`.
    fn record_demanded_catalog(&self, relation: Relation) {
        let mut demanded = self.data.demanded_catalog.borrow_mut();
        if !demanded.contains(&relation) {
            demanded.push(relation);
        }
    }
}
/// A query's relation demand bound to the session writer, inputs, and mutable run dictionary.
pub(super) struct CatalogWriter<'a, Inputs, W>(&'a mut Inputs, W, &'a mut Dictionary);

impl<'a, Inputs, W> CatalogWriter<'a, Inputs, W> {
    /// Borrow the resources already selected by this evaluation.
    pub(super) fn with(inputs: &'a mut Inputs, writes: W, words: &'a mut Dictionary) -> Self {
        Self(inputs, writes, words)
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
        let Self(inputs, mut writer, symbols) = self;
        let buffers = &mut writer;
        let InputSource::Filled(rel) = BoundInputView::from((inputs.data.bound, relation)).0 else {
            return Ok(());
        };
        inputs.record_demanded_catalog(rel);
        let ordinal = CatalogView::from((inputs.data.catalog, rel)).number;
        let Some(slot_cell) = inputs.data.cache.as_ref().get(usize::from(ordinal)) else {
            return Err(OperatorFault::MissingInput);
        };
        if slot_cell.get().is_some() {
            return Ok(());
        }
        if CatalogView::from((inputs.data.catalog, rel))
            .engine_kind
            .is_some()
            || CatalogView::from((inputs.data.catalog, rel)).scope == RowScope::Project
            || inputs.data.walk.project_supplied.contains(&rel)
        {
            return Err(OperatorFault::MissingInput);
        }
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
            demand: &demand::resolve_whole_demand(
                inputs.data.bound,
                inputs.data.catalog,
                rel,
                demand,
            ),
            facts: inputs.data.cache,
            timing: FillTiming::Lazy,
        };
        Words::Fill::from((inputs.policy, buffers, provider))
            .fill_catalog_relation(&req, symbols)
            .map_err(|err| record_refusal(inputs.data.refusal_out, &err))
    }
}

impl<
    S: Tables,
    F: FactAccess,
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    I: Instruments,
    Loan,
> PlanInputs<S> for FileInputsReader<'_, '_, FileInputsService<R, L, I>, S, F, Loan>
{
    type TreeReader = L;
    fn tree_reader(&self) -> &L {
        self.policy.lookup()
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match BoundInputView::from((self.data.bound, relation)).0 {
            InputSource::Filled(rel) => {
                self.record_demanded_catalog(rel);
                let ordinal = CatalogView::from((self.data.catalog, rel)).number;
                match self
                    .data
                    .cache
                    .as_ref()
                    .get(usize::from(ordinal))
                    .and_then(OnceCell::get)
                {
                    Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                        FactRows::Lent(table.clone())
                    }
                    Some(RelationSlot::Refused(err)) => {
                        FactRows::Refused(record_refusal(self.data.refusal_out, err))
                    }
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Named(name) => {
                if let Some(entry) = self
                    .data
                    .named_errors
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    return FactRows::Refused(record_refusal(self.data.refusal_out, &entry.value));
                }
                match self
                    .data
                    .named_tables
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    Some(entry) => FactRows::Lent(entry.value.clone()),
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Project(name) => match self
                .data
                .project_tables
                .iter()
                .find(|entry| entry.relation == name)
            {
                Some(entry) => FactRows::Lent(entry.value.clone()),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Hosted(number) => match self.hosted_entry(number) {
                Some(Ok(table)) => FactRows::Lent(table.clone()),
                Some(Err(err)) => FactRows::Refused(record_refusal(self.data.refusal_out, err)),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Absent => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    type Fill<'a, W>
        = CatalogWriter<'a, Self, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;

    fn frontier(&self, _place: FrontierPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(0_u32.into())
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted_entry(number) {
            Some(Ok(table)) => HeldRows::Held(table.clone()),
            Some(Err(_)) | None => HeldRows::Withheld(u32::from(number).into()),
        }
    }

    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(number))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }

    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(0_u32.into())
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
        let resolve_tree_extent =
            |rel: Relation| match CatalogView::from((self.data.catalog, rel)).tree_reading {
                TreeReading::Nodes
                | TreeReading::Edges
                | TreeReading::Places
                | TreeReading::TokenLinks => {
                    match CatalogView::from((self.data.catalog, rel)).fact_form {
                        Some(FactForm::NodeTable(_)) => {
                            let expansions = if self.data.walk.expansions_included.contains(&rel) {
                                Expansions::Included
                            } else {
                                Expansions::Excluded
                            };
                            match CapturedExtent::from((self.data.catalog, rel, expansions)).0 {
                                NodeExtent::Own => NativeExtent::Own,
                                NodeExtent::Embedded => NativeExtent::Whole,
                            }
                        }
                        Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
                    }
                }
                TreeReading::Filled => NativeExtent::Filled,
            };
        match BoundInputView::from((self.data.bound, relation)).0 {
            InputSource::Absent => match self.data.walk.input_relations.get(&relation).copied() {
                Some(rel) => resolve_tree_extent(rel),
                None => {
                    if self.data.walk.expansions_included.iter().any(|&rel| {
                        matches!(
                            CatalogView::from((self.data.catalog, rel)).fact_form,
                            Some(FactForm::NodeTable(_))
                        ) && CapturedExtent::from((self.data.catalog, rel, Expansions::Included)).0
                            == NodeExtent::Embedded
                    }) {
                        NativeExtent::Whole
                    } else {
                        NativeExtent::Own
                    }
                }
            },
            InputSource::Named(_) | InputSource::Project(_) | InputSource::Hosted(_) => {
                NativeExtent::Filled
            }
            InputSource::Filled(rel) => {
                let ordinal = CatalogView::from((self.data.catalog, rel)).number;
                if matches!(
                    self.data
                        .cache
                        .as_ref()
                        .get(usize::from(ordinal))
                        .and_then(OnceCell::get),
                    Some(RelationSlot::Table(_))
                ) {
                    return NativeExtent::Filled;
                }
                resolve_tree_extent(rel)
            }
        }
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        self.data.text_kinds
    }
}

impl<S: Tables, F: FactAccess, P> FilePlanServicePort for FileInputsReader<'_, '_, P, S, F> {
    fn take_demanded_catalog(&self) -> Vec<Relation> {
        self.data.demanded_catalog.take()
    }
}
impl<R: FileRelationsServicePort, L: TreeLookupServicePort, I: Instruments, F: FactAccess> Resources
    for FileResourcesReader<'_, '_, FileInputsService<R, L, I>, F>
{
    type Render<'a>
        = &'a mut Self
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        match self.data.paths.get(idx) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        let Some(path) = self.data.paths.get(idx) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(CapturePath::from(owned))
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
            .relations
            .dictionaries()
            .intern(self.data.symbols, text)
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.policy
            .relations
            .dictionaries()
            .find(&*self.data.symbols, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.data.symbols
    }
}

impl<P:FileInputsServicePort,F:FactAccess>
    RenderRows for &mut FileResourcesReader<'_, '_, P, F>
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(move |request| {
            let (Some(facts_cell), Some(file_words_cell)) = (self.data.facts, self.data.file_words)
            else {
                return Err(OperatorFault::RenderRefused {
                    refusal: RenderRefusal::from(NO_NUMBERED_FILE_RENDER.to_owned()),
                });
            };
            let raw_outcome = {
                let mut facts = facts_cell.borrow_mut();
                let mut file_words = file_words_cell.borrow_mut();
                facts.render(request, &mut file_words)
            };
            let outcome = match raw_outcome {
                Ok(RenderOutcome::NotApplicable) => RenderOutcome::NotApplicable,
                Ok(RenderOutcome::Unsupported(reason)) => RenderOutcome::Unsupported(reason),
                Ok(RenderOutcome::Rendered(file_id)) => {
                    let run_id = {
                        let file_words = file_words_cell.borrow();
                        let spelling = TextBytes::from(&file_words[file_id]);
                        self.policy
                            .relations()
                            .dictionaries()
                            .intern(self.data.symbols, spelling)
                    };
                    RenderOutcome::Rendered(run_id)
                }
                Err(walk_err) => {
                    return Err(OperatorFault::RenderRefused {
                        refusal: RenderRefusal::from(walk_err.to_string()),
                    });
                }
            };
            Ok(outcome)
        })
    }
}
/// Syntax and file word operations shared by all input views.
#[derive(Debug, Clone)]
pub(super) struct FileInputsService<R, L, I> {
    relations: R,
    lookup: L,
    instruments: I,
}
impl<R: FileRelationsServicePort, L: TreeLookupServicePort, I: Instruments>
    FileInputsService<R, L, I>
{
    pub(super) fn new(relations: R, lookup: L, instruments: I) -> Self {
        Self {
            relations,
            lookup,
            instruments,
        }
    }
}
impl<R: FileRelationsServicePort, L: TreeLookupServicePort, I: Instruments> FileInputsServicePort
    for FileInputsService<R, L, I>
{
    /// Records a catalog partial read for this file.
    fn record_partial<S: Tables>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        partial: PartialRead,
    ) {
        let mut rels = cache.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        cache.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S: Tables>(&self, cache: &FileFactCache<S>, relation: Relation) {
        let mut failed = cache.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        cache.lazy_state.set(LazyFillState::Failed);
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S: Tables>(&self, cache: &FileFactCache<S>, relation: Relation) {
        self.record_partial(
            cache,
            relation,
            PartialRead::catalog(
                relation,
                PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
                Missing::Any,
            ),
        );
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for<S: Tables>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence {
        if RelationCoverage::from((cache, relation)) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for item in cache.partials.borrow().iter() {
            if item.catalog_relation() == Some(relation) && !out.contains(item) {
                out.push(item.clone());
                added = Presence::Present;
            }
        }
        added
    }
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
        = FileWriter<'a, 'f, Self, W, F>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}
/// A worker lending its vacant slots back to the pool.
pub(super) struct ResetWriter<'a, P, W> {
    policy: &'a P,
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
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
> CacheResetServicePort<S> for ResetWriter<'_, FileInputsService<R, L, I>, W>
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
pub(super) struct FileWriter<'a, 'f, P, W, F> {
    policy: &'a P,
    buffers: &'a mut W,
    provider: &'a LentProvider<'a, 'f, F>,
}
impl<'a, 'f, P, W, F> FileWriter<'a, 'f, P, W, F> {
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
    for FileWriter<'a, 'f, P, W, F>
{
    fn from((policy, buffers, provider): (&'a P, &'a mut W, &'a LentProvider<'a, 'f, F>)) -> Self {
        Self::with(policy, buffers, provider)
    }
}
impl<
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
    F: FactAccess,
> CatalogFillServicePort<S> for FileWriter<'_, '_, FileInputsService<R, L, I>, W, F>
{
    /// Performs one whole synchronous fill of `req.relation` into `req.facts`, validating extents and
    /// binding symbol words on the first nonempty `Symbol` column.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] when filling or extent validation fails.
    fn fill_catalog_relation(
        &mut self,
        req: &CatalogFillRequest<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        let ordinal = CatalogView::from((req.catalog, req.relation)).number;
        let Some(slot_cell) = req.facts.as_ref().get(usize::from(ordinal)) else {
            return Err(FileRefusal::Operator(OperatorFault::MissingInput));
        };
        if let Some(existing) = slot_cell.get() {
            return match existing {
                RelationSlot::Table(_) | RelationSlot::Absent(_) => Ok(()),
                RelationSlot::Refused(err) => Err(err.clone()),
            };
        }
        let empty_shape = Shape::from(Vec::new());
        let shape = CatalogView::from((req.catalog, req.relation))
            .shape
            .unwrap_or(&empty_shape);
        let buffers = &mut *self.buffers;
        let prepared = buffers.prepare(shape);
        let mut filler = buffers.write_filled(&prepared);
        let safe = demand::safe_whole_demand(req.catalog, req.relation, req.demand);
        let answer = F::Fill::from((&mut **self.provider.facts.borrow_mut(), &mut filler)).fill(
            req.relation,
            &safe,
            &mut self.provider.file_words.borrow_mut(),
        );
        let rel_name = CapturedName::from((req.catalog, req.relation))
            .0
            .unwrap_or_else(|| RelationName::from(String::new()));
        match answer {
            FactAnswer::Refused(cause) => {
                if cause == AbsenceCause::NotYetRead {
                    self.policy.record_unavailable(req.facts, req.relation);
                }
                drop(filler);
                let empty = buffers.write(&prepared, RowCount::from(0_usize)).finish();
                let _set = slot_cell.set(RelationSlot::Absent(empty));
                return Ok(());
            }
            FactAnswer::Partial(partial_rows) => {
                self.policy.record_partial(
                    req.facts,
                    req.relation,
                    PartialRead::catalog(
                        req.relation,
                        PartialCause::from(partial_rows.cause.as_ref().to_owned()),
                        partial_rows.missing,
                    ),
                );
            }
            FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {}
        }
        let fail = |refusal: FileRefusal| -> Result<(), FileRefusal> {
            if req.timing == FillTiming::Lazy {
                self.policy.record_lazy_failure(req.facts, req.relation);
            }
            let _set = slot_cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        };
        let validated = match FillWriterServicePort::filled(filler) {
            Ok(slot) => slot,
            Err(error) => {
                return fail(FileRefusal::Fill {
                    relation: rel_name,
                    error,
                });
            }
        };
        let file_words = self.provider.file_words.borrow();
        let mut word_cache = self.provider.word_cache.borrow_mut();
        let meta = CatalogFillMeta {
            language: self.provider.language,
            relation: req.relation,
            bounds: self.provider.bounds,
            reserved: self.provider.reserved,
        };
        let mut word_state = FillWordState {
            file_dict: &file_words,
            run_dict: run_words,
            word_cache: &mut word_cache,
        };
        match R::Write::from((&self.policy.relations, &mut *self.buffers))
            .validate_and_bind_catalog_fill(req.catalog, &meta, &validated, &mut word_state)
        {
            Ok(table) => {
                let _set = slot_cell.set(RelationSlot::Table(table));
                Ok(())
            }
            Err(refusal) => fail(refusal),
        }
    }
}
