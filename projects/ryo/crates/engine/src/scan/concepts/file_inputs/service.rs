//! Whole catalog relation filling (`fill_catalog_relation`), `FileFactCache` / `WordSlice`
//! operations, and `ScreenFileServicePort`, `PlanInputs`, and `Resources` implementations over
//! `FileInputsReader` and `FileResourcesReader`.
use super::constants::UNAVAILABLE_CAPABILITY;
use super::interface::{
    CacheResetServicePort, CacheServicePort, CatalogFillServicePort, FileInputsServicePort,
};
use super::types::LentProvider;
use super::types::{
    CatalogFillRequest, FileFactCache, FileInputsReader, FileResourcesReader, FillTiming,
    LazyFillState, RelationCoverage, RelationSlot, RunWordsView, WordSlice,
};
use crate::scan::concepts::catalog_snapshot::types::CapturedExtent;
use crate::scan::concepts::catalog_snapshot::types::CapturedName;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::demand::service as demand;
use crate::scan::concepts::fact_access::types::StepReader;
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, RelationWriteServicePort as _,
};
use crate::scan::concepts::file_relations::types::{CatalogFillMeta, FillWordState};
use crate::scan::constants::EMPTY_BYTES;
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
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_programs::bind::types::BoundInputView;
use std::cell::Ref;

use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::OpenFileBytes;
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
use std::path::Path;
use std::sync::Arc;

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
impl<S: Tables> CacheServicePort<S> for FileFactCache<S> {
    /// Borrows the slot cell for catalog ordinal `ordinal`.
    fn slot(&self, ordinal: Count) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        self.slots.get(usize::from(ordinal))
    }

    /// Records a catalog partial read for this file.
    fn record_partial(&self, relation: Relation, partial: PartialRead) {
        let mut rels = self.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        self.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure(&self, relation: Relation) {
        let mut failed = self.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        self.lazy_state.set(LazyFillState::Failed);
    }

    /// Returns a snapshot of relations that suffered a hard lazy fill failure on this file.
    fn lazy_failed_snapshot(&self) -> Vec<Relation> {
        self.lazy_failed_relations.borrow().clone()
    }

    /// Reports whether any hard lazy fill failed on this file.
    fn lazy_state(&self) -> LazyFillState {
        self.lazy_state.get()
    }

    /// Returns the number of recorded partial reads without cloning.
    fn partials_len(&self) -> Count {
        Count::from(self.partials.borrow().len())
    }

    /// Checks whether `relation` has been recorded as partial.
    fn coverage(&self, relation: Relation) -> RelationCoverage {
        if self.partial_relations.borrow().contains(&relation) {
            RelationCoverage::Partial
        } else {
            RelationCoverage::Complete
        }
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable(&self, relation: Relation) {
        self.record_partial(
            relation,
            PartialRead::catalog(
                relation,
                PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
                Missing::Any,
            ),
        );
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for(&self, relation: Relation, out: &mut Vec<PartialRead>) -> Presence {
        if self.coverage(relation) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for item in self.partials.borrow().iter() {
            if item.catalog_relation() == Some(relation) && !out.contains(item) {
                out.push(item.clone());
                added = Presence::Present;
            }
        }
        added
    }
}
/// Stores an empty `RelationSlot::Absent` table for `prepared` inside `slot_cell`.
fn store_absent_slot<S>(
    buffers: &mut impl WorkerWriteServicePort<Store = S>,
    prepared: &S::Prepared,
    slot_cell: &OnceCell<RelationSlot<S::Table>>,
) where
    S: Tables,
{
    let empty = buffers.write(prepared, RowCount::from(0_usize)).finish();
    let _set = slot_cell.set(RelationSlot::Absent(empty));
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

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, W: WorkerWriteServicePort<Store = S>>
    ScreenFileServicePort for FileInputsReader<'_, '_, S, F, Words, W>
{
    type Reader<'a>
        = S::Reader<'a>
    where
        Self: 'a;

    fn path(&self) -> SourcePath<'_> {
        self.path
    }

    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(<&[u8]>::from(self.source))
    }

    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.catalog_words.lookup().intersects(self.tree, kinds)
    }

    fn tree(&self) -> &FileColumns {
        self.tree
    }

    fn parse(&self) -> ParseRecovery {
        self.parse
    }

    fn complete(&self) -> Completeness {
        self.completeness
    }

    fn words(&self) -> PositionWords<'_> {
        match self.position_words {
            Some(words) => PositionWords::Projected(words),
            None => PositionWords::NotProjected,
        }
    }

    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        let partials = self.cache.partial_relations.borrow();
        if partials.is_empty() {
            Cow::Borrowed(&[])
        } else {
            Cow::Owned(partials.clone())
        }
    }

    fn rows_known(&self, relation: Relation) -> RowsKnown {
        match self.complete_slot(relation).and_then(OnceCell::get) {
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
        let Some(slot) = self.complete_slot(relation) else {
            return Facts::Unknown;
        };
        if slot.get().is_none()
            && !self.walk.project_supplied.contains(&relation)
            && let (Some(provider), Some(buffers_cell), RunWordsView::Lazy(words_cell)) = (
                self.provider.as_ref(),
                self.lazy_buffers,
                &self.run_words_view,
            )
        {
            let req = CatalogFillRequest {
                catalog: self.catalog,
                relation,
                demand: &demand::full_columns(self.catalog, relation),
                facts: self.cache,
                timing: FillTiming::Lazy,
            };
            let _res = Words::Fill::from((
                self.catalog_words,
                &mut *buffers_cell.borrow_mut(),
                provider,
            ))
            .fill_catalog_relation(&req, &mut words_cell.borrow_mut());
        }
        if self.cache.coverage(relation) == RelationCoverage::Partial {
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
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if CatalogView::from((self.catalog, relation))
            .kinds
            .get(col_idx)
            != Some(&CellKind::Symbol)
        {
            return Facts::Unknown;
        }
        let reader = match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => Some(self.reader_store.read(table)),
            Some(RelationSlot::Absent(_)) => None,
            Some(RelationSlot::Refused(_)) | None => return Facts::Unknown,
        };
        Facts::Rows(reader.into_iter().flat_map(move |rows| {
            (0_usize..usize::from(rows.rows())).filter_map(move |idx| {
                let cursor = rows.column(column);
                let cell = match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => *slice.get(idx)?,
                    DirectSlice::Translated => {
                        let Ok(index) = u32::try_from(idx) else {
                            return None;
                        };
                        cursor.at(RowNumber::from(index))
                    }
                };
                let Ok(id) = u32::try_from(u64::from(cell)) else {
                    return None;
                };
                Some(ScreenWord::Known(TextId::from(id)))
            })
        }))
    }

    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Frozen(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Lazy(cell) => {
                ScreenText::Lent(Ref::map(cell.borrow(), |dict| &dict[word]))
            }
        }
    }

    fn field_words(&self) -> &[CellWord] {
        match self.field_words {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        }
    }

    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => self
                .catalog_words
                .relations()
                .dictionaries()
                .find(*dict, spelling),
            RunWordsView::Frozen(dict) => self
                .catalog_words
                .relations()
                .dictionaries()
                .find(*dict, spelling),
            RunWordsView::Lazy(cell) => self
                .catalog_words
                .relations()
                .dictionaries()
                .find(&**cell.borrow(), spelling),
        }
    }

    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        if let RuleCut::Split(cut) =
            ryo_programs::bind::types::BoundCutView::from((self.bound, binding)).0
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
    FileInputsReader<'_, '_, S, F, Words, W>
{
    /// Borrows the slot for `relation` when it is not recorded as partial.
    fn complete_slot(&self, relation: Relation) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        (self.cache.coverage(relation) != RelationCoverage::Partial)
            .then(|| {
                self.cache
                    .slot(CatalogView::from((self.catalog, relation)).number)
            })
            .flatten()
    }

    /// Resolves `number` through the active binding's declared `HostSource`s so distinct
    /// suppliers sharing a [`HostedNumber`] in the same load never collide.
    fn hosted_entry(&self, number: HostedNumber) -> Option<&Result<S::Table, FileRefusal>> {
        let source = self.binding_hosted.iter().find(|src| src.table == number)?;
        self.hosted.get(source)
    }

    /// Records that this binding demanded catalog `relation` via `PlanInputs::facts` or `fill`.
    fn record_demanded_catalog(&self, relation: Relation) {
        let mut demanded = self.demanded_catalog.borrow_mut();
        if !demanded.contains(&relation) {
            demanded.push(relation);
        }
    }

    /// Takes the catalog relations demanded during this evaluation pass.
    #[must_use = "Attribute catalog partial reads only for relations actually demanded."]
    pub(crate) fn take_demanded_catalog(&self) -> Vec<Relation> {
        std::mem::take(&mut *self.demanded_catalog.borrow_mut())
    }
}

/// A query's relation demand bound to the session writer, inputs, and mutable run dictionary.
pub(crate) struct CatalogWriter<'a, Inputs, W>(&'a mut Inputs, W, &'a mut Dictionary);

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

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort, W: WorkerWriteServicePort<Store = S>>
    RelationFillServicePort for CatalogWriter<'_, FileInputsReader<'_, '_, S, F, Words>, W>
{
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        let Self(inputs, mut writer, symbols) = self;
        let buffers = &mut writer;
        let InputSource::Filled(rel) = BoundInputView::from((inputs.bound, relation)).0 else {
            return Ok(());
        };
        inputs.record_demanded_catalog(rel);
        let ordinal = CatalogView::from((inputs.catalog, rel)).number;
        let Some(slot_cell) = inputs.cache.slot(ordinal) else {
            return Err(OperatorFault::MissingInput);
        };
        if slot_cell.get().is_some() {
            return Ok(());
        }
        if CatalogView::from((inputs.catalog, rel))
            .engine_kind
            .is_some()
            || CatalogView::from((inputs.catalog, rel)).scope == RowScope::Project
            || inputs.walk.project_supplied.contains(&rel)
        {
            return Err(OperatorFault::MissingInput);
        }
        let Some(provider) = inputs.provider.as_ref() else {
            if inputs.file_language != FileLanguage::Unclaimed
                && !inputs.walk.absent_coverage.contains(&rel)
            {
                inputs.cache.record_unavailable(rel);
            }
            let empty_shape = Shape::from(Vec::new());
            let shape = CatalogView::from((inputs.catalog, rel))
                .shape
                .unwrap_or(&empty_shape);
            let prepared = buffers.prepare(shape);
            store_absent_slot(buffers, &prepared, slot_cell);
            return Ok(());
        };
        let req = CatalogFillRequest {
            catalog: inputs.catalog,
            relation: rel,
            demand: &demand::resolve_whole_demand(inputs.bound, inputs.catalog, rel, demand),
            facts: inputs.cache,
            timing: FillTiming::Lazy,
        };
        Words::Fill::from((inputs.catalog_words, buffers, provider))
            .fill_catalog_relation(&req, symbols)
            .map_err(|err| record_refusal(inputs.refusal_out, &err))
    }
}

impl<S: Tables, F: FactAccess, Words: FileInputsServicePort> PlanInputs<S>
    for FileInputsReader<'_, '_, S, F, Words>
{
    type TreeReader = Words::Lookup;
    fn tree_reader(&self) -> &Words::Lookup {
        self.catalog_words.lookup()
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Filled(rel) => {
                self.record_demanded_catalog(rel);
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                match self.cache.slot(ordinal).and_then(OnceCell::get) {
                    Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                        FactRows::Lent(table.clone())
                    }
                    Some(RelationSlot::Refused(err)) => {
                        FactRows::Refused(record_refusal(self.refusal_out, err))
                    }
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Named(name) => {
                if let Some(entry) = self
                    .named_errors
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    return FactRows::Refused(record_refusal(self.refusal_out, &entry.value));
                }
                match self
                    .named_tables
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    Some(entry) => FactRows::Lent(entry.value.clone()),
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Project(name) => match self
                .project_tables
                .iter()
                .find(|entry| entry.relation == name)
            {
                Some(entry) => FactRows::Lent(entry.value.clone()),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Hosted(number) => match self.hosted_entry(number) {
                Some(Ok(table)) => FactRows::Lent(table.clone()),
                Some(Err(err)) => FactRows::Refused(record_refusal(self.refusal_out, err)),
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
        self.tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(u64::from(u32::from(self.file))))
    }

    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }

    fn field_words(&self) -> FieldWords<'_> {
        match self.field_words {
            FieldWords::Fixed(words) => FieldWords::Fixed(words),
            FieldWords::File(words) => FieldWords::File(words),
        }
    }

    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        let resolve_tree_extent = |rel: Relation| match CatalogView::from((self.catalog, rel))
            .tree_reading
        {
            TreeReading::Nodes
            | TreeReading::Edges
            | TreeReading::Places
            | TreeReading::TokenLinks => match CatalogView::from((self.catalog, rel)).fact_form {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if self.walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match CapturedExtent::from((self.catalog, rel, expansions)).0 {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            },
            TreeReading::Filled => NativeExtent::Filled,
        };
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Absent => match self.walk.input_relations.get(&relation).copied() {
                Some(rel) => resolve_tree_extent(rel),
                None => {
                    if self.walk.expansions_included.iter().any(|&rel| {
                        matches!(
                            CatalogView::from((self.catalog, rel)).fact_form,
                            Some(FactForm::NodeTable(_))
                        ) && CapturedExtent::from((self.catalog, rel, Expansions::Included)).0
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
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                if matches!(
                    self.cache.slot(ordinal).and_then(OnceCell::get),
                    Some(RelationSlot::Table(_))
                ) {
                    return NativeExtent::Filled;
                }
                resolve_tree_extent(rel)
            }
        }
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        self.text_kinds
    }
}

impl<'f, D: InternServicePort, F: FactAccess> Resources for FileResourcesReader<'_, 'f, F, D> {
    type Render<'a>
        = StepReader<'a, 'f, F, D>
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        match self.paths.get(idx) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        let Some(path) = self.paths.get(idx) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(CapturePath::from(owned))
    }

    fn absent_word(&self) -> TextId {
        self.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        StepReader {
            dictionaries: self.dictionaries,
            run_words: self.symbols,
            facts: self.facts,
            file_words: self.file_words,
        }
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(<&[u8]>::from(self.source))
    }

    fn words(&self) -> &Dictionary {
        self.symbols
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(self.symbols, text)
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&*self.symbols, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.symbols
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
impl<'a, P, W> From<(&'a P, &'a mut W)> for ResetWriter<'a, P, W> {
    fn from((policy, buffers): (&'a P, &'a mut W)) -> Self {
        Self { policy, buffers }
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
impl<'a, 'f, P, W, F> From<(&'a P, &'a mut W, &'a LentProvider<'a, 'f, F>)>
    for FileWriter<'a, 'f, P, W, F>
{
    fn from((policy, buffers, provider): (&'a P, &'a mut W, &'a LentProvider<'a, 'f, F>)) -> Self {
        Self {
            policy,
            buffers,
            provider,
        }
    }
}
impl<
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
    F: FactAccess,
> FileWriter<'_, '_, FileInputsService<R, L, I>, W, F>
{
    /// Validates a completed catalog filler, binds its words, and stores the table or refusal in `slot_cell`.
    fn validate_and_store_slot(
        &mut self,
        req: &CatalogFillRequest<'_, S>,
        rel_name: RelationName,
        filler: S::Filler,
        slot_cell: &OnceCell<RelationSlot<S::Table>>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        let fail = |refusal: FileRefusal| -> Result<(), FileRefusal> {
            if req.timing == FillTiming::Lazy {
                req.facts.record_lazy_failure(req.relation);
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
        let Some(slot_cell) = req.facts.slot(ordinal) else {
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
                    req.facts.record_unavailable(req.relation);
                }
                drop(filler);
                store_absent_slot(buffers, &prepared, slot_cell);
                Ok(())
            }
            FactAnswer::Partial(partial_rows) => {
                req.facts.record_partial(
                    req.relation,
                    PartialRead::catalog(
                        req.relation,
                        PartialCause::from(partial_rows.cause.as_ref().to_owned()),
                        partial_rows.missing,
                    ),
                );
                self.validate_and_store_slot(req, rel_name, filler, slot_cell, run_words)
            }
            FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {
                self.validate_and_store_slot(req, rel_name, filler, slot_cell, run_words)
            }
        }
    }
}
