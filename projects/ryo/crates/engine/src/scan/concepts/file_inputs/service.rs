// ignore: idiomatic.arch/file-length - Cohesive file-input and fact-cache coordinator combining FileInputsService, catalog relation filling, FileFactCache lifecycle, ScreenFileServicePort, PlanInputsServicePort, and FileResourcesServicePort.
//! Whole catalog relation filling (`fill_catalog_relation`), `FileFactCache` operations,
//! and `ScreenFileServicePort`, `PlanInputs`, and `Resources` implementations over unified `FileInputsService`.
use super::constants::UNAVAILABLE_CAPABILITY;
use super::interface::{
    CacheResetServicePort, CatalogFillServicePort, FileCacheServicePort,
    FileEvalSessionServicePort, FileInputsServicePort, FilePlanServicePort,
};
use super::types::{
    AppendNode, CatalogFillRequest, FailedRelations, FileEvalParts, FileEvalState, FileFactCache,
    FileInputs, FilePlanState, FileResources, FileResourcesState, FileScreenState, FillTarget,
    FillTiming, LazyFillState, LentProvider, ProviderLoan, RefusalSlot, RelationCoverage,
    RelationSlot, RunWordsView, WordSlice,
};
use crate::demand::interface::DemandServicePort;
use crate::scan::concepts::catalog_snapshot::types::{CapturedExtent, CapturedName, CatalogView};
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, RelationWriteServicePort as _,
};
use crate::scan::concepts::file_relations::types::{CatalogFillMeta, FillWordState};
use crate::scan::constants::{EMPTY_BYTES, NO_NUMBERED_FILE_RENDER};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::{FileLanguage, PartialRead, PartialRelation, ScanPoint};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenText,
    ScreenWord,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort as FactAccess,
};
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::{CapturePath, OpenFileBytes};
use ryo_operators::operator_catalog::errors::{FillMessage, OperatorFault, RenderRefusal};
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
use ryo_plan::partition::types::{CrossingBound, RuleCut};
use ryo_programs::bind::types::{BoundCutView, BoundInputView, InputSource};
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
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
use std::cell::{OnceCell, Ref, RefCell};
use std::iter::FilterMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::vec::IntoIter;

/// Append `item` to a write-once linked log.
fn append_item<T>(head: &OnceCell<Box<AppendNode<T>>>, item: T) {
    let mut cursor = head;
    while let Some(node) = cursor.get() {
        cursor = &node.next;
    }
    let _set = cursor.set(Box::new(AppendNode {
        item,
        next: OnceCell::new(),
    }));
}

/// Append `item` to a write-once linked log only if no equal item is already present.
fn append_unique<T>(head: &OnceCell<Box<AppendNode<T>>>, item: T)
where
    T: PartialEq,
{
    let mut cursor = head;
    while let Some(node) = cursor.get() {
        if node.item == item {
            return;
        }
        cursor = &node.next;
    }
    let _set = cursor.set(Box::new(AppendNode {
        item,
        next: OnceCell::new(),
    }));
}

/// Collect clones of every item in a write-once linked log in insertion order.
fn log_to_vec<T>(head: &OnceCell<Box<AppendNode<T>>>) -> Vec<T>
where
    T: Clone,
{
    let mut out = Vec::new();
    let mut cursor = head.get();
    while let Some(node) = cursor {
        out.push(node.item.clone());
        cursor = node.next.get();
    }
    out
}

/// Stashes the first typed [`FileRefusal`] in `out` and wraps its text as `OperatorFault::Fill`.
fn record_refusal(out: RefusalSlot<'_>, refusal: &FileRefusal) -> OperatorFault {
    if let RefusalSlot::Capture(slot) = out {
        let _set = slot.set(refusal.clone());
    }
    OperatorFault::Fill(FillMessage::from(refusal.to_string()))
}

/// Report the missing language model when rendering was requested.
fn no_renderer() -> OperatorFault {
    OperatorFault::RenderRefused {
        refusal: RenderRefusal::from(NO_NUMBERED_FILE_RENDER.to_owned()),
    }
}

/// Borrow the path spelling for a file cell.
fn lookup_path<'a>(paths: &'a [SourcePath<'a>], file: CellWord) -> TextBytes<'a> {
    let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
    match paths.get(idx) {
        Some(path) => TextBytes::from(path.as_ref().as_bytes()),
        None => TextBytes::from(EMPTY_BYTES),
    }
}

/// Resolve a captured path, rejecting out-of-range file cells.
fn resolve_capture_path(
    paths: &[SourcePath<'_>],
    file: CellWord,
) -> Result<CapturePath, OperatorFault> {
    let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
    let Some(path) = paths.get(idx) else {
        return Err(OperatorFault::UnboundCaptureFile);
    };
    let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
    Ok(CapturePath::from(owned))
}

impl<S> CatalogFillRequest<'_, S>
where
    S: Tables,
{
    /// A filled slot needs no more work. Preserve a refusal across requests.
    fn vacant(&self) -> Result<Option<&OnceCell<RelationSlot<S::Table>>>, FileRefusal> {
        let ordinal = CatalogView::from((self.catalog, self.relation)).number;
        let Some(slot) = self.facts.slots.get(usize::from(ordinal)) else {
            return Err(FileRefusal::Operator(OperatorFault::MissingInput));
        };
        match slot.get() {
            Some(RelationSlot::Table(_) | RelationSlot::Absent(_)) => Ok(None),
            Some(RelationSlot::Refused(err)) => Err(err.clone()),
            None => Ok(Some(slot)),
        }
    }

    /// Report the declared name on a rejected table.
    fn name(&self) -> RelationName {
        CapturedName::from((self.catalog, self.relation))
            .0
            .unwrap_or_else(|| RelationName::from(String::new()))
    }
}

impl<S> FileInputs<'_, S>
where
    S: Tables,
{
    /// Select a vacant slot when the input can be produced locally.
    fn requested_fill(
        &self,
        relation: RelationInput,
        demanded: &OnceCell<Box<AppendNode<Relation>>>,
    ) -> Result<Option<FillTarget<'_, S::Table>>, OperatorFault> {
        let InputSource::Filled(rel) = BoundInputView::from((self.bound, relation)).0 else {
            return Ok(None);
        };
        append_unique(demanded, rel);
        let ordinal = CatalogView::from((self.catalog, rel)).number;
        let Some(slot_cell) = self.cache.slots.get(usize::from(ordinal)) else {
            return Err(OperatorFault::MissingInput);
        };
        if slot_cell.get().is_some() {
            return Ok(None);
        }
        if CatalogView::from((self.catalog, rel)).engine_kind.is_some()
            || CatalogView::from((self.catalog, rel)).scope == RowScope::Project
            || self.walk.project_supplied.contains(&rel)
        {
            return Err(OperatorFault::MissingInput);
        }
        Ok(Some(FillTarget {
            relation: rel,
            slot: slot_cell,
        }))
    }

    /// Classify the tree extent after accounting for materialized facts.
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
                    self.cache
                        .slots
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

    /// Read an input and remember refusals for the calling rule.
    fn facts(
        &self,
        relation: RelationInput,
        demanded: &OnceCell<Box<AppendNode<Relation>>>,
    ) -> FactRows<S::Table> {
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Filled(rel) => {
                append_unique(demanded, rel);
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                match self
                    .cache
                    .slots
                    .get(usize::from(ordinal))
                    .and_then(OnceCell::get)
                {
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

    /// Resolve the host table or withhold its missing supplier.
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted_entry(number) {
            Some(Ok(table)) => HeldRows::Held(table.clone()),
            Some(Err(_)) | None => HeldRows::Withheld(u32::from(number).into()),
        }
    }

    /// Borrows the slot for `relation` when it is not recorded as partial.
    fn complete_slot(&self, relation: Relation) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        (RelationCoverage::from((self.cache, relation)) != RelationCoverage::Partial)
            .then(|| {
                self.cache.slots.get(usize::from(
                    CatalogView::from((self.catalog, relation)).number,
                ))
            })
            .flatten()
    }

    /// Resolves `number` through the active binding's declared `HostSource`s.
    fn hosted_entry(&self, number: HostedNumber) -> Option<&Result<S::Table, FileRefusal>> {
        let source = self.binding_hosted.iter().find(|src| src.table == number)?;
        self.hosted.get(source)
    }

    /// Restrict projection to the domain proved by the binding.
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        if let Ok(RuleCut::Split(cut)) = BoundCutView::from((self.bound, binding)).0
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

    /// Expose the catalog relations with incomplete evidence.
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        if self.cache.partial_relations.get().is_none() {
            Cow::Borrowed(&[])
        } else {
            Cow::Owned(log_to_vec(&self.cache.partial_relations))
        }
    }
}

/// Retained worker-level file-input policies.
#[derive(Debug, Clone)]
pub(super) struct FileInputsPolicies<R, L, D, I> {
    /// Catalog and named table translation policy.
    relations: R,
    /// Lookup for the lent syntax tree.
    lookup: L,
    /// Shared column widening and coverage policy.
    demands: D,
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}

impl<R, L, D, I> FileInputsPolicies<R, L, D, I> {
    /// Bundle the worker file-input policies once at component root.
    pub(super) fn with(relations: R, lookup: L, demands: D, instruments: I) -> Self {
        Self {
            relations,
            lookup,
            demands,
            instruments,
        }
    }
}

/// Syntax and file word operations shared by all input views.
#[derive(Debug, Clone)]
pub(super) struct FileInputsService<P, State = ()> {
    /// Retained file-input collaborators and instrumentation.
    policies: P,
    /// Idle `()` on root service, or scoped session/reader/writer state.
    state: State,
}

impl<P> AsRef<P> for FileInputsService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

impl<R, L, D, I> FileInputsService<FileInputsPolicies<R, L, D, I>>
where
    I: Instruments,
{
    /// Bind worker policies.
    pub(super) fn new(relations: R, lookup: L, demands: D, instruments: I) -> Self {
        Self {
            policies: FileInputsPolicies::with(relations, lookup, demands, instruments),
            state: (),
        }
    }
}

impl<R, L, D, I> FileCacheServicePort for FileInputsService<FileInputsPolicies<R, L, D, I>> {
    /// Records a catalog partial read for this file.
    fn record_partial<S>(&self, cache: &FileFactCache<S>, relation: Relation, partial: PartialRead)
    where
        S: Tables,
    {
        append_unique(&cache.partial_relations, relation);
        append_item(&cache.partials, partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
        append_unique(&cache.lazy_failed_relations, relation);
        cache.lazy_failed.store(true, Ordering::Relaxed);
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
        self.record_partial(
            cache,
            relation,
            PartialRead {
                relation: relation.into(),
                cause: PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
                lacking: Missing::Any,
            },
        );
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for<S>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence
    where
        S: Tables,
    {
        if RelationCoverage::from((cache, relation)) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        let target_rel: PartialRelation = relation.into();
        let mut added = Presence::Absent;
        let mut cursor = cache.partials.get();
        while let Some(node) = cursor {
            let item = &node.item;
            if item.relation == target_rel && !out.contains(item) {
                out.push(item.clone());
                added = Presence::Present;
            }
            cursor = node.next.get();
        }
        added
    }
}

impl<R, L, D, I> FileInputsServicePort for FileInputsService<FileInputsPolicies<R, L, D, I>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
{
    type Eval<'a, 'f, S, F>
        = FileInputsService<&'a FileInputsPolicies<R, L, D, I>, FileEvalState<'a, 'f, S, F>>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a;
    type Screen<'a, 'f, S, F, W>
        = FileInputsService<&'a FileInputsPolicies<R, L, D, I>, FileScreenState<'a, 'f, S, F, W>>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FactAccess + 'f,
        'f: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    type Relations = R;
    type Lookup = L;
    type Demands = D;
    fn demands(&self) -> &D {
        &self.policies.demands
    }
    fn relations(&self) -> &R {
        &self.policies.relations
    }
    fn lookup(&self) -> &L {
        &self.policies.lookup
    }
    type Reset<'a, W>
        = FileInputsService<&'a FileInputsPolicies<R, L, D, I>, &'a mut W>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    type Fill<'a, 'f, W, F>
        = FileInputsService<
        &'a FileInputsPolicies<R, L, D, I>,
        (&'a mut W, &'a mut LentProvider<'f, F>),
    >
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'f,
        'f: 'a;
}

impl<'a, 'f, Owner, P, S, F, W>
    From<(
        &'a Owner,
        &'a S,
        W,
        FileInputs<'a, S>,
        RunWordsView<'a>,
        ProviderLoan<'f, F>,
    )> for FileInputsService<&'a P, FileScreenState<'a, 'f, S, F, W>>
where
    Owner: AsRef<P>,
    S: Tables,
{
    fn from(
        (policy, reader_store, buffers, data, run_words, provider): (
            &'a Owner,
            &'a S,
            W,
            FileInputs<'a, S>,
            RunWordsView<'a>,
            ProviderLoan<'f, F>,
        ),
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
            policies: policy.as_ref(),
            state: FileScreenState {
                reader_store,
                buffers: RefCell::new(buffers),
                data,
                borrowed_words,
                frozen_words,
                mutable_words,
                provider,
            },
        }
    }
}

impl<R, L, D, I, S, F, W>
    FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, FileScreenState<'_, '_, S, F, W>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
    W: WorkerWriteServicePort<Store = S>,
{
    /// Fill an eligible catalog slot on demand and lend only complete rows.
    fn screen_facts(&self, relation: Relation) -> Facts<S::Reader<'_>> {
        let Some(slot) = self.state.data.complete_slot(relation) else {
            return Facts::Unknown;
        };
        if slot.get().is_none()
            && !self.state.data.walk.project_supplied.contains(&relation)
            && let (Some(provider_cell), Some(words_cell)) = (
                self.state.provider.as_ref(),
                self.state.mutable_words.as_ref(),
            )
        {
            let req = CatalogFillRequest {
                catalog: self.state.data.catalog,
                relation,
                demand: &self
                    .policies
                    .demands
                    .full_columns((self.state.data.catalog, relation).into()),
                facts: self.state.data.cache,
                timing: FillTiming::Lazy,
            };
            // An outstanding text loan must not be invalidated by dictionary growth.
            let Ok(mut words) = words_cell.try_borrow_mut() else {
                return Facts::Unknown;
            };
            let mut buffers = self.state.buffers.borrow_mut();
            let mut provider = provider_cell.borrow_mut();
            let _res = CatalogFillServicePort::fill_catalog_relation(
                &mut FileInputsService {
                    policies: self.policies,
                    state: (&mut *buffers, &mut *provider),
                },
                &req,
                &mut words,
            );
        }
        if RelationCoverage::from((self.state.data.cache, relation)) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        match slot.get() {
            Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                Facts::Rows(self.state.reader_store.read(table))
            }
            Some(RelationSlot::Refused(_)) | None => Facts::Unknown,
        }
    }

    /// Project symbol cells from a filled table column into [`ScreenWord`]s.
    fn screen_word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if CatalogView::from((self.state.data.catalog, relation))
            .kinds
            .get(col_idx)
            != Some(&CellKind::Symbol)
        {
            return Facts::Unknown;
        }
        let reader = match self
            .state
            .data
            .complete_slot(relation)
            .and_then(OnceCell::get)
        {
            Some(RelationSlot::Table(table)) => Some(self.state.reader_store.read(table)),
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
}

impl<R, L, D, I, S, F, W> ScreenFileServicePort
    for FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, FileScreenState<'_, '_, S, F, W>>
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
        self.state.data.path
    }

    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(<&[u8]>::from(self.state.data.source))
    }

    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.policies.lookup.intersects(self.state.data.tree, kinds)
    }

    fn tree(&self) -> &FileColumns {
        self.state.data.tree
    }

    fn parse(&self) -> ParseRecovery {
        self.state.data.parse
    }

    fn complete(&self) -> Completeness {
        self.state.data.completeness
    }

    fn words(&self) -> PositionWords<'_> {
        self.state.data.position_words
    }

    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        self.state.data.read_in_part()
    }

    fn rows_known(&self, relation: Relation) -> RowsKnown {
        match self
            .state
            .data
            .complete_slot(relation)
            .and_then(OnceCell::get)
        {
            Some(RelationSlot::Table(table)) => {
                if usize::from(self.state.reader_store.read(table).rows()) == 0_usize {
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
        self.screen_word_column(relation, column)
    }

    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        if let Some(dict) = self.state.borrowed_words {
            ScreenText::Direct(&dict[word])
        } else if let Some(dict) = self.state.frozen_words {
            ScreenText::Direct(&dict[word])
        } else if let Some(cell) = self.state.mutable_words.as_ref() {
            ScreenText::Lent(Ref::map(cell.borrow(), |dict| &dict[word]))
        } else {
            ScreenText::Direct(&[])
        }
    }

    fn field_words(&self) -> &[CellWord] {
        match self.state.data.field_words {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        }
    }

    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        if let Some(dict) = self.state.borrowed_words {
            self.policies.relations.dictionaries().find(dict, spelling)
        } else if let Some(dict) = self.state.frozen_words {
            self.policies.relations.dictionaries().find(dict, spelling)
        } else if let Some(cell) = self.state.mutable_words.as_ref() {
            self.policies
                .relations
                .dictionaries()
                .find(&**cell.borrow(), spelling)
        } else {
            TextLookup::Missing
        }
    }

    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand {
        self.state.data.projection_domain(binding, place)
    }
}

impl<'a, 'f, Owner, P, S, F>
    From<(
        &'a Owner,
        FileInputs<'a, S>,
        FileResources<'a>,
        ProviderLoan<'f, F>,
    )> for FileInputsService<&'a P, FileEvalState<'a, 'f, S, F>>
where
    Owner: AsRef<P>,
    S: Tables,
{
    fn from(
        (policy, data, resources, provider): (
            &'a Owner,
            FileInputs<'a, S>,
            FileResources<'a>,
            ProviderLoan<'f, F>,
        ),
    ) -> Self {
        let provider = match provider {
            ProviderLoan::Lent(lent) => Some(RefCell::new(lent)),
            ProviderLoan::Absent => None,
        };
        Self {
            policies: policy.as_ref(),
            state: FileEvalState {
                data,
                resources,
                provider,
            },
        }
    }
}

impl<'p, 'f, R, L, D, I, S, F> FileEvalSessionServicePort<S>
    for FileInputsService<&'p FileInputsPolicies<R, L, D, I>, FileEvalState<'p, 'f, S, F>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
{
    type Plan<'a>
        = FileInputsService<&'p FileInputsPolicies<R, L, D, I>, FilePlanState<'a, 'f, S, F>>
    where
        Self: 'a;
    type Resources<'a>
        = FileInputsService<&'p FileInputsPolicies<R, L, D, I>, FileResourcesState<'a, 'f, F>>
    where
        Self: 'a;

    fn split(&mut self) -> FileEvalParts<Self::Plan<'_>, Self::Resources<'_>> {
        let plan = FileInputsService {
            policies: self.policies,
            state: FilePlanState {
                data: &self.state.data,
                provider: self.state.provider.as_ref(),
                demanded_catalog: OnceCell::new(),
            },
        };
        let resources = FileInputsService {
            policies: self.policies,
            state: FileResourcesState {
                symbols: self.state.resources.symbols,
                paths: self.state.resources.paths,
                absent: self.state.resources.absent,
                source: self.state.resources.source,
                provider: self.state.provider.as_ref(),
            },
        };
        FileEvalParts { plan, resources }
    }
}

impl<'a, Inputs, W> From<(&'a mut Inputs, W, &'a mut Dictionary)>
    for FileInputsService<&'a mut Inputs, (W, &'a mut Dictionary)>
{
    fn from((inputs, writes, words): (&'a mut Inputs, W, &'a mut Dictionary)) -> Self {
        Self {
            policies: inputs,
            state: (writes, words),
        }
    }
}

impl<R, L, D, I, S, F, W> RelationFillServicePort
    for FileInputsService<
        &mut FileInputsService<&FileInputsPolicies<R, L, D, I>, FilePlanState<'_, '_, S, F>>,
        (W, &mut Dictionary),
    >
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
    W: WorkerWriteServicePort<Store = S>,
{
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        let Self {
            policies: inputs,
            state: (mut writer, symbols),
        } = self;
        let Some(due) = inputs
            .state
            .data
            .requested_fill(relation, &inputs.state.demanded_catalog)?
        else {
            return Ok(());
        };
        let rel = due.relation;
        let slot_cell = due.slot;
        let Some(provider_cell) = inputs.state.provider else {
            if inputs.state.data.file_language != FileLanguage::Unclaimed
                && !inputs.state.data.walk.absent_coverage.contains(&rel)
            {
                record_unavailable_fact(inputs.state.data.cache, rel);
            }
            let empty_shape = Shape::from(Vec::new());
            let shape = CatalogView::from((inputs.state.data.catalog, rel))
                .shape
                .unwrap_or(&empty_shape);
            let prepared = writer.prepare(shape);
            let empty = writer.write(&prepared, RowCount::from(0_usize)).finish();
            let _set = slot_cell.set(RelationSlot::Absent(empty));
            return Ok(());
        };
        let req = CatalogFillRequest {
            catalog: inputs.state.data.catalog,
            relation: rel,
            demand: &inputs.policies.demands.resolve_whole_demand(
                inputs.state.data.bound,
                (inputs.state.data.catalog, rel).into(),
                demand,
            ),
            facts: inputs.state.data.cache,
            timing: FillTiming::Lazy,
        };
        let mut provider = provider_cell.borrow_mut();
        CatalogFillServicePort::fill_catalog_relation(
            &mut FileInputsService {
                policies: inputs.policies,
                state: (&mut writer, &mut *provider),
            },
            &req,
            symbols,
        )
        .map_err(|err| record_refusal(inputs.state.data.refusal_out, &err))
    }
}

impl<R, L, D, I, S, F> PlanInputs<S>
    for FileInputsService<&FileInputsPolicies<R, L, D, I>, FilePlanState<'_, '_, S, F>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
{
    type TreeReader = L;
    fn tree_reader(&self) -> &Self::TreeReader {
        &self.policies.lookup
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        self.state
            .data
            .facts(relation, &self.state.demanded_catalog)
    }

    type Fill<'job, W>
        = FileInputsService<&'job mut Self, (W, &'job mut Dictionary)>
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
        self.state.data.hosted(number)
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
        self.state.data.tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(u64::from(u32::from(self.state.data.file))))
    }

    fn kind_words(&self) -> &[CellWord] {
        self.state.data.kind_words
    }

    fn field_words(&self) -> FieldWords<'_> {
        match self.state.data.field_words {
            FieldWords::Fixed(words) => FieldWords::Fixed(words),
            FieldWords::File(words) => FieldWords::File(words),
        }
    }

    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        self.state.data.native_extent(relation)
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        self.state.data.text_kinds
    }
}

impl<R, L, D, I, S, F> FilePlanServicePort
    for FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, FilePlanState<'_, '_, S, F>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    S: Tables,
    F: FactAccess,
{
    fn take_demanded_catalog(&self) -> Vec<Relation> {
        log_to_vec(&self.state.demanded_catalog)
    }
}

impl<R, L, D, I, F> Resources
    for FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, FileResourcesState<'_, '_, F>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    F: FactAccess,
{
    type Render<'a>
        = &'a mut Self
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        lookup_path(self.state.paths, file)
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        resolve_capture_path(self.state.paths, file)
    }

    fn absent_word(&self) -> TextId {
        self.state.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        self
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(<&[u8]>::from(self.state.source))
    }

    fn words(&self) -> &Dictionary {
        self.state.symbols
    }

    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.policies
            .relations
            .dictionaries()
            .intern(self.state.symbols, text)
    }

    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.policies
            .relations
            .dictionaries()
            .find(&*self.state.symbols, text)
    }

    fn symbols(&mut self) -> &mut Dictionary {
        self.state.symbols
    }
}

impl<R, L, D, I, F> RenderRows
    for &mut FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, FileResourcesState<'_, '_, F>>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    F: FactAccess,
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        let policies = self.policies;
        let state = &mut self.state;
        requests.map(move |request| {
            let Some(provider_cell) = state.provider else {
                return Err(no_renderer());
            };
            let mut provider = provider_cell.borrow_mut();
            let LentProvider {
                facts, file_words, ..
            } = &mut *provider;
            let outcome = facts.render(request, file_words).map_err(|failure| {
                OperatorFault::RenderRefused {
                    refusal: RenderRefusal::from(failure.to_string()),
                }
            })?;
            if let RenderOutcome::Rendered(id) = outcome {
                let spelling = TextBytes::from(&file_words[id]);
                return Ok(RenderOutcome::Rendered(
                    policies
                        .relations
                        .dictionaries()
                        .intern(state.symbols, spelling),
                ));
            }
            Ok(outcome)
        })
    }
}

impl<'a, Owner, P, W> From<(&'a Owner, &'a mut W)> for FileInputsService<&'a P, &'a mut W>
where
    Owner: AsRef<P>,
{
    fn from((policy, buffers): (&'a Owner, &'a mut W)) -> Self {
        Self {
            policies: policy.as_ref(),
            state: buffers,
        }
    }
}

impl<R, L, D, I, W, S> CacheResetServicePort<S>
    for FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, &mut W>
where
    R: FileRelationsServicePort,
    L: TreeLookupServicePort,
    D: DemandServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
{
    fn release_all(&mut self, cache: &mut FileFactCache<S>) {
        for cell in &mut cache.slots {
            if let Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) = cell.take() {
                self.state.release(table);
            }
        }
        drop(cache.partial_relations.take());
        drop(cache.partials.take());
        drop(cache.lazy_failed_relations.take());
        cache.lazy_failed.store(false, Ordering::Relaxed);
    }

    fn reset(&mut self, cache: &mut FileFactCache<S>, catalog_len: Count) {
        self.policies
            .instruments
            .measure(ScanPoint::ScanResetFacts.into(), || {
                self.release_all(cache);
                *cache = FileFactCache::from(catalog_len);
            });
    }
}

impl<'a, 'f, Owner, P, W, F> From<(&'a Owner, &'a mut W, &'a mut LentProvider<'f, F>)>
    for FileInputsService<&'a P, (&'a mut W, &'a mut LentProvider<'f, F>)>
where
    Owner: AsRef<P>,
{
    fn from(
        (policy, buffers, provider): (&'a Owner, &'a mut W, &'a mut LentProvider<'f, F>),
    ) -> Self {
        Self {
            policies: policy.as_ref(),
            state: (buffers, provider),
        }
    }
}

impl<R, L, D, I, W, S, F> CatalogFillServicePort<S>
    for FileInputsService<&'_ FileInputsPolicies<R, L, D, I>, (&mut W, &mut LentProvider<'_, F>)>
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
        req: &CatalogFillRequest<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        let Some(cell) = req.vacant()? else {
            return Ok(());
        };
        let (buffers, provider) = (&mut *self.state.0, &mut *self.state.1);
        let fallback = Shape::from(Vec::new());
        let shape = CatalogView::from((req.catalog, req.relation))
            .shape
            .unwrap_or(&fallback);
        let prepared = buffers.prepare(shape);
        let mut filler = buffers.write_filled(&prepared);
        let safe = self
            .policies
            .demands
            .safe_whole_demand((req.catalog, req.relation).into(), req.demand);
        let answer = F::Fill::from((&mut *provider.facts, &mut filler)).fill(
            req.relation,
            &safe,
            provider.file_words,
        );
        if record_fill_answer(req, answer) == Presence::Absent {
            drop(filler);
            let empty = buffers.write(&prepared, RowCount::from(0_usize)).finish();
            let _set = cell.set(RelationSlot::Absent(empty));
            return Ok(());
        }
        let meta = CatalogFillMeta {
            language: provider.language,
            relation: req.relation,
            bounds: provider.bounds,
            reserved: provider.reserved,
        };
        let file_dict: &Dictionary = provider.file_words;
        let word_cache = &mut *provider.word_cache;
        let validated = FillWriterServicePort::filled(filler)
            .map_err(|error| FileRefusal::Fill {
                relation: req.name(),
                error,
            })
            .and_then(|slot| {
                R::Write::from((&self.policies.relations, &mut *buffers))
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
        finish_fill_slot(req, cell, validated)
    }
}

/// Records an unavailable-capability partial read into `cache` for `relation`.
fn record_unavailable_fact<S>(cache: &FileFactCache<S>, relation: Relation)
where
    S: Tables,
{
    append_unique(&cache.partial_relations, relation);
    append_item(
        &cache.partials,
        PartialRead {
            relation: relation.into(),
            cause: PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
            lacking: Missing::Any,
        },
    );
}

/// Records missing or partial provider rows for `req` into `req.facts`.
fn record_fill_answer<S>(req: &CatalogFillRequest<'_, S>, answer: FactAnswer) -> Presence
where
    S: Tables,
{
    match answer {
        FactAnswer::Refused(cause) => {
            if cause == AbsenceCause::NotYetRead {
                record_unavailable_fact(req.facts, req.relation);
            }
            return Presence::Absent;
        }
        FactAnswer::Partial(rows) => {
            append_unique(&req.facts.partial_relations, req.relation);
            append_item(
                &req.facts.partials,
                PartialRead {
                    relation: req.relation.into(),
                    cause: PartialCause::from(rows.cause.as_ref().to_owned()),
                    lacking: rows.missing,
                },
            );
        }
        FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {}
    }
    Presence::Present
}

/// Caches a validated filled table or refusal and flags lazy failures.
fn finish_fill_slot<S>(
    req: &CatalogFillRequest<'_, S>,
    cell: &OnceCell<RelationSlot<S::Table>>,
    answer: Result<S::Table, FileRefusal>,
) -> Result<(), FileRefusal>
where
    S: Tables,
{
    match answer {
        Ok(table) => {
            let _set = cell.set(RelationSlot::Table(table));
            Ok(())
        }
        Err(refusal) => {
            if req.timing == FillTiming::Lazy {
                append_unique(&req.facts.lazy_failed_relations, req.relation);
                req.facts.lazy_failed.store(true, Ordering::Relaxed);
            }
            let _set = cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        }
    }
}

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

impl<S> IntoIterator for FileFactCache<S>
where
    S: Tables,
{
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

impl<S> From<Count> for FileFactCache<S>
where
    S: Tables,
{
    /// Creates an empty cache sized to `relation_count` catalog slots.
    fn from(relation_count: Count) -> Self {
        Self {
            slots: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(relation_count))
                .collect(),
            partial_relations: OnceCell::new(),
            partials: OnceCell::new(),
            lazy_failed_relations: OnceCell::new(),
            lazy_failed: AtomicBool::new(false),
        }
    }
}

impl<S> From<&FileFactCache<S>> for FailedRelations
where
    S: Tables,
{
    fn from(cache: &FileFactCache<S>) -> Self {
        let mut out = Vec::new();
        let mut cursor = cache.lazy_failed_relations.get();
        while let Some(node) = cursor {
            out.push(node.item);
            cursor = node.next.get();
        }
        Self(out)
    }
}

impl<S> From<&FileFactCache<S>> for LazyFillState
where
    S: Tables,
{
    fn from(cache: &FileFactCache<S>) -> Self {
        if cache.lazy_failed.load(Ordering::Relaxed) {
            Self::Failed
        } else {
            Self::Clean
        }
    }
}

impl<S> From<&FileFactCache<S>> for Count
where
    S: Tables,
{
    fn from(cache: &FileFactCache<S>) -> Self {
        let mut count = 0_usize;
        let mut cursor = cache.partials.get();
        while let Some(node) = cursor {
            count = count.saturating_add(1_usize);
            cursor = node.next.get();
        }
        Self::from(count)
    }
}

impl<S> From<(&FileFactCache<S>, Relation)> for RelationCoverage
where
    S: Tables,
{
    fn from((cache, relation): (&FileFactCache<S>, Relation)) -> Self {
        let mut cursor = cache.partial_relations.get();
        while let Some(node) = cursor {
            if node.item == relation {
                return Self::Partial;
            }
            cursor = node.next.get();
        }
        Self::Complete
    }
}

impl<S> Debug for FileFactCache<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileFactCache))
            .field(stringify!(slots), &self.slots.len())
            .field(
                stringify!(lazy_failed),
                &self.lazy_failed.load(Ordering::Relaxed),
            )
            .finish_non_exhaustive()
    }
}
