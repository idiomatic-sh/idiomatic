//! Whole catalog relation filling (`fill_catalog_relation`), `FileFactCache` / `WordSlice`
//! operations, and `ScreenFile`, `PlanInputs`, and `Resources` implementations over
//! `FileInputs` and `FileResources`.

use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    RelationCoverage, RelationSlot, RunWordsView, WordSlice,
};
use crate::scan::concepts::demand::service::{
    full_columns, resolve_whole_demand, safe_whole_demand,
};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::fact_access::types::StepRenderer;
use crate::scan::concepts::file_relations::service::RelationWords;
use crate::scan::concepts::file_relations::types::{CatalogFillMeta, FillWordState};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::constants::EMPTY_BYTES;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileLanguage;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenWord,
    WordMatch, WordScan,
};
use instrumentation::Instruments;
use ryo_language::{ByteSlice, FactAnswer, FillExtent, SourcePath, UNAVAILABLE_CAPABILITY};
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    BoundObservationPlace, CapturePath, Demand, FactRows, FieldWords, FileBuffers, FillMessage,
    FrontierPlace, HeldRows, HostedNumber, InputNumber, NativeExtent, OpenFileBytes, OperatorFault,
    PlanInputs, RelationInput, Resources, RunPhase, TextCarriage,
};
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{CrossingBound, RuleCut};
use ryo_programs::InputSource;
use ryo_relations::{
    catalog::types::{Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading},
    description::types::RelationName,
    row_writer::types::Missing,
    terms::types::AbsenceCause,
};
use ryo_symbols::{
    intern::types::Dictionary,
    lookup::types::{TextBytes, TextId, TextLookup},
};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::FileColumns;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::path::Path;
use std::sync::Arc;

impl WordSlice {
    /// Builds a vocabulary slice from interned dictionary `TextId`s.
    #[must_use = "Keep the WordSlice to lend kind or field words to operators and screen."]
    pub(crate) fn from_ids(ids: impl IntoIterator<Item = TextId>) -> Self {
        Self(Cow::Owned(
            ids.into_iter()
                .map(|id| CellWord::from(u64::from(u32::from(id))))
                .collect(),
        ))
    }

    /// Borrows the underlying slice of vocabulary words.
    #[inline]
    #[must_use = "Pass the vocabulary word slice to Bind, PlanInputs, or ScreenFile."]
    pub(crate) fn as_slice(&self) -> &[CellWord] {
        self.0.as_ref()
    }
}

impl<S: Tables> FileFactCache<S> {
    /// Creates an empty cache sized to `relation_count` catalog slots.
    #[must_use = "Keep the FileFactCache for the duration of one file visit."]
    pub(crate) fn new(relation_count: Count) -> Self {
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

    /// Borrows the slot cell for catalog ordinal `ordinal`.
    pub(crate) fn slot(&self, ordinal: Count) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        self.slots.get(usize::from(ordinal))
    }

    /// Records a catalog partial read for this file.
    pub(crate) fn record_partial(&self, relation: Relation, partial: PartialRead) {
        let mut rels = self.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        self.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    pub(crate) fn record_lazy_failure(&self, relation: Relation) {
        let mut failed = self.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        self.lazy_state.set(LazyFillState::Failed);
    }

    /// Returns a snapshot of relations that suffered a hard lazy fill failure on this file.
    #[must_use = "Scope IncompleteFill refusals to rules reading the failed lazy relations."]
    pub(crate) fn lazy_failed_snapshot(&self) -> Vec<Relation> {
        self.lazy_failed_relations.borrow().clone()
    }

    /// Reports whether any hard lazy fill failed on this file.
    #[must_use = "Fail affected job slots when a lazy fill did not complete."]
    pub(crate) fn lazy_state(&self) -> LazyFillState {
        self.lazy_state.get()
    }

    /// Returns the number of recorded partial reads without cloning.
    #[must_use = "Compare partial counts before cloning snapshots."]
    pub(crate) fn partials_len(&self) -> Count {
        Count::from(self.partials.borrow().len())
    }

    /// Checks whether `relation` has been recorded as partial.
    #[must_use = "Avoid skipping or certifying on partial relations."]
    pub(crate) fn coverage(&self, relation: Relation) -> RelationCoverage {
        if self.partial_relations.borrow().contains(&relation) {
            RelationCoverage::Partial
        } else {
            RelationCoverage::Complete
        }
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    pub(crate) fn record_unavailable(&self, relation: Relation) {
        self.record_partial(
            relation,
            PartialRead::catalog(
                relation,
                PartialCause::from(<&str>::from(UNAVAILABLE_CAPABILITY).to_owned()),
                Missing::Any,
            ),
        );
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    pub(crate) fn extend_partials_for(
        &self,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> ryo_tree::tree_read::types::Presence {
        if self.coverage(relation) != RelationCoverage::Partial {
            return ryo_tree::tree_read::types::Presence::Absent;
        }
        let mut added = ryo_tree::tree_read::types::Presence::Absent;
        for item in self.partials.borrow().iter() {
            if item.catalog_relation() == Some(relation) && !out.contains(item) {
                out.push(item.clone());
                added = ryo_tree::tree_read::types::Presence::Present;
            }
        }
        added
    }

    /// Releases every cached table handle back to `buffers` at file end.
    pub(crate) fn release_all(&mut self, buffers: &mut FileBuffers<S>) {
        for cell in &mut self.slots {
            if let Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) = cell.take() {
                buffers.writes().release(table);
            }
        }
        self.partial_relations.borrow_mut().clear();
        self.partials.borrow_mut().clear();
        self.lazy_failed_relations.borrow_mut().clear();
        self.lazy_state.set(LazyFillState::Clean);
    }
}

/// Stores an empty `RelationSlot::Absent` table for `prepared` inside `slot_cell`.
fn store_absent_slot<S>(
    buffers: &mut FileBuffers<S>,
    prepared: &S::Prepared,
    slot_cell: &OnceCell<RelationSlot<S::Table>>,
) where
    S: Tables,
{
    let empty = buffers
        .writes()
        .write(prepared, RowCount::from(0_usize))
        .finish();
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

impl<
    S: Tables,
    F: FactAccess,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> ScreenFile for FileInputs<'_, '_, S, F, CatalogWords<D, Tab, Lookup>>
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

    fn intersects(
        &self,
        kinds: &ryo_tree::tree_read::types::KindsPresent,
    ) -> ryo_tree::tree_read::types::Presence {
        self.catalog_words.lookup.intersects(self.tree, kinds)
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
                demand: &full_columns(self.catalog, relation),
                provider,
                facts: self.cache,
                timing: FillTiming::Lazy,
            };
            let _res = self.catalog_words.fill_catalog_relation::<S, F>(
                &req,
                &mut buffers_cell.borrow_mut(),
                &mut words_cell.borrow_mut(),
            );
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

    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if self.catalog.kinds(relation).get(col_idx) != Some(&CellKind::Symbol) {
            return WordScan::Unknown;
        }
        let reader = match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => self.reader_store.read(table),
            Some(RelationSlot::Absent(_)) => return WordScan::NoneMatched,
            Some(RelationSlot::Refused(_)) | None => return WordScan::Unknown,
        };
        let (cursor, rows) = (reader.column(column), usize::from(reader.rows()));
        let mut hit = |cell: CellWord| {
            u32::try_from(u64::from(cell))
                .is_ok_and(|id| test(ScreenWord::Known(TextId::from(id))) == WordMatch::Matches)
        };
        let found = match cursor.direct_slice() {
            DirectSlice::Contiguous(slice) => slice.iter().take(rows).any(|&cell| hit(cell)),
            DirectSlice::Translated => (0_usize..rows)
                .any(|idx| hit(cursor.at(RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX))))),
        };
        if found {
            WordScan::Matched
        } else {
            WordScan::NoneMatched
        }
    }

    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => test(TextBytes::from(&dict[word])),
            RunWordsView::Frozen(dict) => test(TextBytes::from(&dict[word])),
            RunWordsView::Lazy(cell) => test(TextBytes::from(&cell.borrow()[word])),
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
                .relations
                .dictionaries
                .find(*dict, spelling),
            RunWordsView::Frozen(dict) => self
                .catalog_words
                .relations
                .dictionaries
                .find(*dict, spelling),
            RunWordsView::Lazy(cell) => self
                .catalog_words
                .relations
                .dictionaries
                .find(&**cell.borrow(), spelling),
        }
    }

    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        if let RuleCut::Split(cut) = ryo_programs::bound_cut(self.bound, binding)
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

impl<
    S: Tables,
    F: FactAccess,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> FileInputs<'_, '_, S, F, CatalogWords<D, Tab, Lookup>>
{
    /// Borrows the slot for `relation` when it is not recorded as partial.
    fn complete_slot(&self, relation: Relation) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        (self.cache.coverage(relation) != RelationCoverage::Partial)
            .then(|| self.cache.slot(self.catalog.number_of(relation)))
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

impl<
    S: Tables,
    F: FactAccess,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> PlanInputs<S> for FileInputs<'_, '_, S, F, CatalogWords<D, Tab, Lookup>>
{
    type TreeReader = Lookup;
    fn tree_reader(&self) -> &Lookup {
        &self.catalog_words.lookup
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match ryo_programs::input(self.bound, relation) {
            InputSource::Filled(rel) => {
                self.record_demanded_catalog(rel);
                let ordinal = self.catalog.number_of(rel);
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

    fn fill(
        &mut self,
        relation: RelationInput,
        demand: &Demand,
        buffers: &mut FileBuffers<S>,
        symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        let InputSource::Filled(rel) = ryo_programs::input(self.bound, relation) else {
            return Ok(());
        };
        self.record_demanded_catalog(rel);
        let ordinal = self.catalog.number_of(rel);
        let Some(slot_cell) = self.cache.slot(ordinal) else {
            return Err(OperatorFault::MissingInput);
        };
        if slot_cell.get().is_some() {
            return Ok(());
        }
        if self.catalog.engine_kind(rel).is_some()
            || self.catalog.scope_of(rel) == RowScope::Project
            || self.walk.project_supplied.contains(&rel)
        {
            return Err(OperatorFault::MissingInput);
        }
        let Some(provider) = self.provider.as_ref() else {
            if self.file_language != FileLanguage::Unclaimed
                && !self.walk.absent_coverage.contains(&rel)
            {
                self.cache.record_unavailable(rel);
            }
            let empty_shape = Shape::from(Vec::new());
            let shape = self.catalog.shape(rel).unwrap_or(&empty_shape);
            let prepared = buffers.writes().prepare(shape);
            store_absent_slot(buffers, &prepared, slot_cell);
            return Ok(());
        };
        let req = CatalogFillRequest {
            catalog: self.catalog,
            relation: rel,
            demand: &resolve_whole_demand(self.bound, self.catalog, rel, demand),
            provider,
            facts: self.cache,
            timing: FillTiming::Lazy,
        };
        self.catalog_words
            .fill_catalog_relation::<S, F>(&req, buffers, symbols)
            .map_err(|err| record_refusal(self.refusal_out, &err))
    }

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
        let resolve_tree_extent = |rel: Relation| match self.catalog.tree_reading(rel) {
            TreeReading::Nodes
            | TreeReading::Edges
            | TreeReading::Places
            | TreeReading::TokenLinks => match self.catalog.fact_form(rel) {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if self.walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match self.catalog.effective_extent(rel, expansions) {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            },
            TreeReading::Filled => NativeExtent::Filled,
        };
        match ryo_programs::input(self.bound, relation) {
            InputSource::Absent => match self.walk.input_relations.get(&relation).copied() {
                Some(rel) => resolve_tree_extent(rel),
                None => {
                    if self.walk.expansions_included.iter().any(|&rel| {
                        matches!(self.catalog.fact_form(rel), Some(FactForm::NodeTable(_)))
                            && self.catalog.effective_extent(rel, Expansions::Included)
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
                let ordinal = self.catalog.number_of(rel);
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

impl<'f, D: ryo_symbols::intern::interface::InternServicePort, F: FactAccess> Resources
    for FileResources<'_, 'f, F, D>
{
    type Render<'a>
        = StepRenderer<'a, 'f, F, D>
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
        Ok(ryo_operators::capture_path(owned))
    }

    fn absent_word(&self) -> TextId {
        self.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        StepRenderer {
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

/// Owns the transition between files sharing a worker's fact buffers.
#[derive(Debug)]
pub(crate) struct FactCacheReset<I> {
    /// Recorder chosen by the screening pass.
    instruments: I,
}

impl<I: Instruments> FactCacheReset<I> {
    /// Bind the recorder at scan construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Release the previous tables and size an empty cache for the current catalog.
    pub(crate) fn reset<S>(
        &self,
        cache: &mut FileFactCache<S>,
        buffers: &mut FileBuffers<S>,
        catalog_len: Count,
    ) where
        S: Tables,
    {
        self.instruments
            .measure(crate::scan::types::ScanPoint::ScanResetFacts.into(), || {
                cache.release_all(buffers);
                *cache = FileFactCache::new(catalog_len);
            });
    }
}

/// Bind spelling translation for this worker's file relations.
#[derive(Debug)]
pub(crate) struct CatalogWords<D, Tab, Lookup> {
    /// Translate catalog words.
    pub(crate) relations: RelationWords<D, Tab>,
    /// Syntax operations for this file.
    pub(crate) lookup: Lookup,
}
impl<
    D: ryo_symbols::intern::interface::InternServicePort,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> CatalogWords<D, Tab, Lookup>
{
    /// Install the selected dictionary operations once.
    pub(crate) fn new(dictionaries: D, table: Tab, lookup: Lookup) -> Self {
        Self {
            relations: RelationWords::new(dictionaries, table),
            lookup,
        }
    }
    /// Validates a completed catalog filler, binds its words, and stores the table or refusal in `slot_cell`.
    fn validate_and_store_slot<S, F>(
        &self,
        req: &CatalogFillRequest<'_, '_, S, F>,
        rel_name: RelationName,
        filler: S::Filler,
        slot_cell: &OnceCell<RelationSlot<S::Table>>,
        buffers: &mut FileBuffers<S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal>
    where
        S: Tables,
        F: FactAccess,
    {
        let fail = |refusal: FileRefusal| -> Result<(), FileRefusal> {
            if req.timing == FillTiming::Lazy {
                req.facts.record_lazy_failure(req.relation);
            }
            let _set = slot_cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        };
        let validated =
            match ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler) {
                Ok(slot) => slot,
                Err(error) => {
                    return fail(FileRefusal::Fill {
                        relation: rel_name,
                        error,
                    });
                }
            };
        let file_words = req.provider.file_words.borrow();
        let mut word_cache = req.provider.word_cache.borrow_mut();
        let meta = CatalogFillMeta {
            language: req.provider.language,
            relation: req.relation,
            bounds: req.provider.bounds,
            reserved: req.provider.reserved,
        };
        let mut word_state = FillWordState {
            file_dict: &file_words,
            run_dict: run_words,
            word_cache: &mut word_cache,
        };
        match self.relations.validate_and_bind_catalog_fill(
            req.catalog,
            &meta,
            &validated,
            &mut word_state,
            buffers,
        ) {
            Ok(table) => {
                let _set = slot_cell.set(RelationSlot::Table(table));
                Ok(())
            }
            Err(refusal) => fail(refusal),
        }
    }
    /// Performs one whole synchronous fill of `req.relation` into `req.facts`, validating extents and
    /// binding symbol words on the first nonempty `Symbol` column.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] when filling or extent validation fails.
    pub(crate) fn fill_catalog_relation<S, F>(
        &self,
        req: &CatalogFillRequest<'_, '_, S, F>,
        buffers: &mut FileBuffers<S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal>
    where
        S: Tables,
        F: FactAccess,
    {
        let ordinal = req.catalog.number_of(req.relation);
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
        let shape = req.catalog.shape(req.relation).unwrap_or(&empty_shape);
        let prepared = buffers.writes().prepare(shape);
        let mut filler = buffers.writes().write_filled(&prepared);
        let safe = safe_whole_demand(req.catalog, req.relation, req.demand);
        let answer = req.provider.facts.borrow_mut().fill(
            req.relation,
            &safe,
            &mut req.provider.file_words.borrow_mut(),
            &mut filler,
        );
        let rel_name = req
            .catalog
            .name(req.relation)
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
                self.validate_and_store_slot::<S, F>(
                    req, rel_name, filler, slot_cell, buffers, run_words,
                )
            }
            FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => self
                .validate_and_store_slot::<S, F>(
                    req, rel_name, filler, slot_cell, buffers, run_words,
                ),
        }
    }
}
