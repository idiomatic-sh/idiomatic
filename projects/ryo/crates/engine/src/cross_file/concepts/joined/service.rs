//! `PlanInputs`, `Resources`, `RenderRows` implementations and joined population construction.
use super::schema::{CheckedFileId, CrossFileExtent};
use super::types::JoinedFrontierTables;
use super::types::MappedCell;
use super::types::{
    BlockKey, DispatchPresence, FrontierSlotKey, InventoryPresence, JoinedHandovers, PhaseInputs,
    PhaseResources, ShardPaths,
};
use crate::cross_file::concepts::framing::types::MissingFiles;
use crate::cross_file::concepts::joined::interface::{
    JoinedFrontiersServicePort, JoinedServicePort, JoinedSessionServicePort,
};
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::last_reader::types::{RetainedHandle, RetainedSlot};
use crate::cross_file::constants::{
    EMPTY_BYTES, MSG_ALL_EXCLUDED_INVENTORY, MSG_INCOMPLETE_FRONTIER, MSG_MISSING_FRONTIER,
    MSG_SOURCE_FRONTIER_OPEN, NULL_WORD,
};
use crate::cross_file::types::{CollectedPopulation, DispatchedRequest, OwnedCutFrontier};
use crate::scan::constants::FILE_COLUMN_NAME;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::{BindingPlace, CarriedInput, RequestPlace};
use core::marker::PhantomData;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::{CapturePath, OpenFileBytes};
use ryo_operators::operator_catalog::errors::{OperatorFault, RenderReason};
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber,
};
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{
    AdmittedSubjects, FactRows, HeldRows, NativeExtent, RunPhase, TextCarriage,
    TraversalFieldWords as FieldWords,
};
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::partition::types::Cut;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, Half, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::iter::Chain;
use std::ops::Deref;
use std::path::Path;
use std::slice::Iter;
use std::sync::Arc;

impl From<&ShardPaths<'_>> for Count {
    fn from(paths: &ShardPaths<'_>) -> Self {
        Self::from(
            paths
                .base_paths
                .len()
                .saturating_add(paths.extra_paths.len()),
        )
    }
}
impl<'a> IntoIterator for &'a ShardPaths<'_> {
    type Item = &'a FilePath;
    type IntoIter = Chain<Iter<'a, FilePath>, Iter<'a, FilePath>>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a> ShardPaths<'a> {
    /// Visit the shared paths first, followed by the shard's additions.
    fn iter(&self) -> Chain<Iter<'_, FilePath>, Iter<'_, FilePath>> {
        self.base_paths.iter().chain(self.extra_paths.iter())
    }

    /// Creates a shard path table borrowing the coordinator's read-only joined path maps.
    #[must_use = "Pass ShardPaths to cross-file framing and evaluation."]
    pub(crate) fn borrowing(
        base_paths: &'a [FilePath],
        base_path_ids: &'a FxHashMap<FilePath, FileId>,
    ) -> Self {
        Self {
            base_paths,
            base_path_ids,
            extra_paths: Vec::new(),
            extra_path_ids: FxHashMap::default(),
        }
    }
}

impl<S> JoinedHandovers<S>
where
    S: Tables,
{
    /// Constructs an empty joined handover seeded with coordinator dictionary `words`.
    pub(crate) fn with_words(words: Dictionary) -> Self {
        Self {
            words,
            paths: Vec::new(),
            path_ids: FxHashMap::default(),
            blocks: FxHashMap::default(),
            frontiers: FxHashMap::default(),
            dispatched_requests: Vec::new(),
            notes: FxHashMap::default(),
            manifests: FxHashMap::default(),
        }
    }

    /// Reports whether scan dispatch delivered at least one frontier (possibly implicit empty) for
    /// `(file, request)`.
    fn is_dispatched(&self, file: FileId, request: RequestPlace) -> DispatchPresence {
        if self
            .dispatched_requests
            .binary_search(&DispatchedRequest { file, request })
            .is_ok()
        {
            DispatchPresence::Dispatched
        } else {
            DispatchPresence::Missing
        }
    }

    /// Clones the shared handle to one packed carried block.
    #[cfg(test)]
    pub(crate) fn get_block(&self, key: BlockKey) -> Option<Arc<S::Packed>> {
        self.blocks.get(&key).map(Arc::clone)
    }

    /// Clones the shared handle to one cut frontier.
    #[cfg(test)]
    pub(crate) fn get_frontier(&self, key: &FrontierSlotKey) -> Option<Arc<OwnedCutFrontier>> {
        self.frontiers.get(key).map(Arc::clone)
    }

    /// Returns the number of currently retained packed blocks.
    #[cfg(test)]
    pub(crate) fn live_block_count(&self) -> Count {
        Count::from(self.blocks.len())
    }

    /// Returns the number of currently retained frontier slots.
    #[cfg(test)]
    pub(crate) fn live_frontier_count(&self) -> Count {
        Count::from(self.frontiers.len())
    }
}

impl<S: Tables> Extend<(BlockKey, S::Packed)> for JoinedHandovers<S> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (BlockKey, S::Packed)>,
    {
        self.blocks
            .extend(iter.into_iter().map(|(key, value)| (key, Arc::new(value))));
    }
}
impl<S: Tables> Extend<(FrontierSlotKey, Arc<OwnedCutFrontier>)> for JoinedHandovers<S> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (FrontierSlotKey, Arc<OwnedCutFrontier>)>,
    {
        self.frontiers.extend(iter);
    }
}

/// Sub-service owning the injected catalog for materializing packed closed project relations.
#[derive(Debug)]
pub(super) struct JoinedService<P> {
    /// Selected collaborators and recorder.
    policies: P,
}

impl<C, D, I> JoinedService<JoinedPolicies<C, D, I>>
where
    I: Instruments,
{
    /// Constructs a joined table materialization service owning `catalog`.
    pub(super) const fn new(catalog: C, dictionaries: D, instruments: I) -> Self {
        Self {
            policies: JoinedPolicies {
                catalog,
                dictionaries,
                instruments,
            },
        }
    }
}

/// Borrowed `PlanInputs` reader exposing joined facts, frontiers, hosted tables, and empty tree.
pub(super) struct JoinedInputsReader<'a, P, S: Tables, T> {
    /// Owner type marker matching [`JoinedServicePort::Inputs`].
    _owner: PhantomData<&'a P>,
    /// Borrowed phase inputs assembled for this evaluation.
    inputs: PhaseInputs<'a, S, T>,
}

impl<'a, P, S: Tables, T> JoinedInputsReader<'a, P, S, T> {
    /// Constructs a phase-inputs reader scoped to `inputs`.
    pub(super) const fn with(inputs: PhaseInputs<'a, S, T>) -> Self {
        Self {
            _owner: PhantomData,
            inputs,
        }
    }
}

/// Supported-but-empty syntax renderer returned by [`JoinedResourcesWriter`].
pub(super) struct JoinedRenderReader;

/// Borrowed `FileResources` writer managing path lookup and shard-local dictionary interning.
pub(super) struct JoinedResourcesWriter<'a, P, I> {
    /// Owner type marker matching [`JoinedServicePort::Resources`].
    _owner: PhantomData<&'a P>,
    /// Borrowed phase resources for the active shard.
    resources: PhaseResources<'a, I>,
}

impl<'a, P, I> JoinedResourcesWriter<'a, P, I> {
    /// Constructs a phase-resources writer scoped to `resources`.
    pub(super) const fn with(resources: PhaseResources<'a, I>) -> Self {
        Self {
            _owner: PhantomData,
            resources,
        }
    }
}

/// Borrowed worker session for synthesizing inventory tables and materializing closed project tables.
pub(super) struct JoinedSessionWriter<'a, P, W> {
    /// Owning joined policy.
    owner: &'a P,
    /// Active worker buffers.
    buffers: &'a mut W,
}

impl<'a, P, W> JoinedSessionWriter<'a, P, W> {
    /// Constructs a worker table session writer for `owner` and `buffers`.
    pub(super) const fn with(owner: &'a P, buffers: &'a mut W) -> Self {
        Self { owner, buffers }
    }
}

/// Borrowed frontier-joining reader binding worker buffers and live handover retention.
pub(super) struct JoinedFrontiersReader<'a, P, W, R> {
    /// Active worker buffers receiving joined frontier populations.
    buffers: &'a mut W,
    /// Retained packed blocks and cut frontiers from per-file scan.
    retention: &'a R,
    /// Owner type marker matching [`JoinedServicePort::Frontiers`].
    _owner: PhantomData<&'a P>,
}

impl<'a, P, W, R> JoinedFrontiersReader<'a, P, W, R> {
    /// Constructs a frontier reader binding `buffers` and live `retention`.
    pub(super) const fn with(buffers: &'a mut W, retention: &'a R) -> Self {
        Self {
            buffers,
            retention,
            _owner: PhantomData,
        }
    }
}

impl<'a, P, S, T> From<(&'a P, PhaseInputs<'a, S, T>)> for JoinedInputsReader<'a, P, S, T>
where
    S: Tables,
{
    fn from((_owner, inputs): (&'a P, PhaseInputs<'a, S, T>)) -> Self {
        Self::with(inputs)
    }
}

impl<P, S, T, W> From<(&mut Self, W, &mut Dictionary)> for JoinedInputsReader<'_, P, S, T>
where
    S: Tables,
{
    fn from((owner, _writer, _words): (&mut Self, W, &mut Dictionary)) -> Self {
        Self::with(PhaseInputs {
            admitted: owner.inputs.admitted,
            facts: owner.inputs.facts,
            hosted: owner.inputs.hosted,
            frontiers: owner.inputs.frontiers,
            empty_tree: owner.inputs.empty_tree,
            reader: owner.inputs.reader,
        })
    }
}

impl<C, I, D, S, T> PlanInputs<S>
    for JoinedInputsReader<'_, JoinedService<JoinedPolicies<C, D, I>>, S, T>
where
    S: Tables,
    T: TreeLookupServicePort,
{
    type TreeReader = T;

    fn tree_reader(&self) -> &Self::TreeReader {
        self.inputs.reader
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match self.inputs.facts.get(&relation) {
            Some(table) => FactRows::Lent(table.clone()),
            None => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    type Fill<'a, W>
        = Self
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table> {
        match self.inputs.frontiers.get(&place.input) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(Count::from(usize::from(place.input)).ordinal().into()),
        }
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.inputs.hosted.get(&number) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(u32::from(number).into()),
        }
    }

    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(Count::from(usize::from(number)).ordinal().into())
    }

    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(u32::from(place.input).into())
    }

    fn tree(&self) -> &FileColumns {
        self.inputs.empty_tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::AfterLastFile(AdmittedSubjects(self.inputs.admitted))
    }

    fn kind_words(&self) -> &[CellWord] {
        &[]
    }

    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }

    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        CrossFileExtent::from(relation).0
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        &[]
    }
}

impl<C, I, D, S, T> RelationFillServicePort
    for JoinedInputsReader<'_, JoinedService<JoinedPolicies<C, D, I>>, S, T>
where
    S: Tables,
{
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        if !self.inputs.facts.contains_key(&relation) {
            return Err(OperatorFault::MissingInput);
        }
        match demand {
            Demand::Exists | Demand::Columns(_) | Demand::Key { .. } => Ok(()),
        }
    }
}

impl<'a, O> From<&'a O> for JoinedRenderReader {
    fn from(_owner: &'a O) -> Self {
        Self
    }
}

impl RenderRows for JoinedRenderReader {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(|_| {
            Ok(RenderOutcome::Unsupported(RenderReason::from(
                NoSyntaxRenderer,
            )))
        })
    }
}
impl<I> PhaseResources<'_, I> {
    /// Resolves a dense file ordinal across shared base paths and shard-local overlay paths.
    fn resolve_path(&self, file: CellWord) -> Option<&FilePath> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        if idx < self.base_paths.len() {
            self.base_paths.get(idx)
        } else {
            self.extra_paths.get(idx - self.base_paths.len())
        }
    }
}

impl<'a, O, I> From<(&'a O, PhaseResources<'a, I>)> for JoinedResourcesWriter<'a, O, I> {
    fn from((_owner, resources): (&'a O, PhaseResources<'a, I>)) -> Self {
        Self::with(resources)
    }
}

impl<C, I, D, X: InternServicePort> Resources
    for JoinedResourcesWriter<'_, JoinedService<JoinedPolicies<C, D, I>>, X>
{
    type Render<'a>
        = JoinedRenderReader
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        match self.resources.resolve_path(file) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let Some(path) = self.resources.resolve_path(file) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(CapturePath::from(owned))
    }

    fn absent_word(&self) -> TextId {
        self.resources.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        Self::Render::from(&*self)
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(EMPTY_BYTES)
    }

    fn words(&self) -> &Dictionary {
        self.resources.symbols
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.resources
            .dictionaries
            .intern(self.resources.symbols, text)
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.resources
            .dictionaries
            .find(&*self.resources.symbols, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.resources.symbols
    }
}

/// Collaborators owned by [`JoinedService`].
pub(super) struct JoinedPolicies<Cat, D, I> {
    /// Shared relation catalog metadata.
    catalog: Cat,
    /// Resolve collected spelling IDs.
    dictionaries: D,
    /// Production measurement adapter.
    instruments: I,
}

impl<'a, O, W> From<(&'a O, &'a mut W)> for JoinedSessionWriter<'a, O, W> {
    fn from((owner, buffers): (&'a O, &'a mut W)) -> Self {
        Self::with(owner, buffers)
    }
}

impl<'a, O, W, R> From<(&'a O, &'a mut W, &'a R)> for JoinedFrontiersReader<'a, O, W, R> {
    fn from((_owner, buffers, retention): (&'a O, &'a mut W, &'a R)) -> Self {
        Self::with(buffers, retention)
    }
}

impl<C, I, D: InternServicePort, Cat: Catalog> JoinedServicePort
    for JoinedService<JoinedPolicies<C, D, I>>
where
    C: Deref<Target = Cat> + Send + Sync,
    I: Instruments,
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.policies.instruments
    }
    type Session<'a, S: Tables + 'a, W: RunServicePort<S> + 'a>
        = JoinedSessionWriter<'a, Self, W>
    where
        Self: 'a;
    type Frontiers<
        'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a,
        R: HandoverRetentionServicePort<S> + 'a,
    >
        = JoinedFrontiersReader<'a, Self, W, R>
    where
        Self: 'a;
    type Inputs<'a, S: Tables + 'a, T: TreeLookupServicePort + 'a>
        = JoinedInputsReader<'a, Self, S, T>
    where
        Self: 'a;
    type Resources<'a, X: InternServicePort + 'a>
        = JoinedResourcesWriter<'a, Self, X>
    where
        Self: 'a;
}

impl<
    C,
    I,
    D: InternServicePort,
    Cat: Catalog,
    S: Tables,
    W: RunServicePort<S>,
    R: HandoverRetentionServicePort<S>,
> JoinedFrontiersServicePort<S>
    for JoinedFrontiersReader<'_, JoinedService<JoinedPolicies<C, D, I>>, W, R>
where
    C: Deref<Target = Cat> + Send + Sync,
    I: Instruments,
{
    fn build_joined_frontiers(
        self,
        cut: &Cut,
        files: &[FileId],
        binding: BindingPlace,
        request: RequestPlace,
        joined: &JoinedHandovers<S>,
    ) -> Result<JoinedFrontierTables<S::Table>, FileRefusal> {
        let (buffers, retention) = (self.buffers, self.retention);
        let crossing_count = cut.crossing.len();
        let mut per_crossing: Vec<Vec<RetainedHandle<S::Packed>>> =
            vec![Vec::new(); crossing_count];
        let mut needed_blocks: Vec<(usize, BlockKey)> = Vec::new();

        for &file in files {
            let key = FrontierSlotKey {
                file,
                binding,
                request,
            };
            let frontier = match retention.frontier(key) {
                RetainedSlot::Live(frontier) => frontier,
                RetainedSlot::Released => {
                    if joined.is_dispatched(file, request) == DispatchPresence::Dispatched {
                        continue;
                    }
                    return Err(FileRefusal::Project(ProjectRefusal::from(
                        MSG_MISSING_FRONTIER.to_owned(),
                    )));
                }
            };
            match frontier.as_ref() {
                OwnedCutFrontier::Rows { inputs, .. } => {
                    if inputs.len() != crossing_count {
                        return Err(FileRefusal::Project(ProjectRefusal::from(
                            MSG_INCOMPLETE_FRONTIER.to_owned(),
                        )));
                    }
                    for (cross_idx, &carried) in inputs.iter().enumerate() {
                        if let CarriedInput::Block(block_id) = carried {
                            needed_blocks.push((
                                cross_idx,
                                BlockKey {
                                    file,
                                    block: block_id,
                                },
                            ));
                        }
                    }
                }
                OwnedCutFrontier::Empty { .. } | OwnedCutFrontier::SyntaxRejected => {}
                OwnedCutFrontier::Refused(refusal) => return Err(refusal.clone()),
            }
        }

        for (cross_idx, block_key) in needed_blocks {
            let RetainedSlot::Live(packed) = retention.block(block_key) else {
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_SOURCE_FRONTIER_OPEN.to_owned(),
                )));
            };
            if let Some(bucket) = per_crossing.get_mut(cross_idx) {
                bucket.push(packed);
            }
        }

        let mut out = JoinedFrontierTables(FxHashMap::default());
        for (cross_idx, (crossing, pieces)) in
            cut.crossing.iter().zip(per_crossing.iter()).enumerate()
        {
            let prepared = buffers.writes().prepare(&crossing.shape);
            let table = if pieces.is_empty() {
                buffers
                    .writes()
                    .population(&prepared, &[])
                    .map_err(FileRefusal::Table)?
            } else {
                let piece_refs: Vec<&S::Packed> =
                    pieces.iter().map(RetainedHandle::as_ref).collect();
                buffers
                    .writes()
                    .population(&prepared, &piece_refs)
                    .map_err(FileRefusal::Table)?
            };
            let _prev = out.0.insert(InputNumber::from(cross_idx), table);
        }
        Ok(out)
    }
}

impl<C, I, D: InternServicePort, Cat: Catalog, S: Tables, W: RunServicePort<S>>
    JoinedSessionServicePort<S>
    for JoinedSessionWriter<'_, JoinedService<JoinedPolicies<C, D, I>>, W>
where
    C: Deref<Target = Cat> + Send + Sync,
    I: Instruments,
{
    fn build_inventory_table(
        self,
        admitted: &[FileId],
        missing: &MissingFiles,
        inventory_state: InventoryPresence,
    ) -> Result<S::Table, FileRefusal> {
        let buffers = self.buffers;
        if admitted.is_empty() && inventory_state == InventoryPresence::NonEmpty {
            return Err(FileRefusal::Project(ProjectRefusal::from(
                MSG_ALL_EXCLUDED_INVENTORY.to_owned(),
            )));
        }
        let shape = Shape::from(vec![ShapeColumn {
            name: ColumnName::from(FILE_COLUMN_NAME.to_owned()),
            kind: CellKind::File,
        }]);
        let prepared = buffers.writes().prepare(&shape);
        let present: Vec<FileId> = admitted
            .iter()
            .copied()
            .filter(|id| !missing.0.contains(id))
            .collect();
        let mut writer = buffers
            .writes()
            .write(&prepared, RowCount::from(present.len()));
        for file_id in present {
            writer.row(&[CellWord::from(u64::from(u32::from(file_id)))]);
        }
        Ok(writer.finish())
    }
    fn materialize_project_table(
        self,
        relation: Relation,
        collected: &CollectedPopulation<S::Packed>,
        packed: &S::Packed,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        absent: TextId,
    ) -> Result<S::Table, FileRefusal> {
        let buffers = self.buffers;
        let owner = self.owner;
        let policy = &owner.policies;
        JoinedServicePort::observer(owner).measure(
            concat!(module_path!(), stringify!(::materialize_project_table)).into(),
            || {
                let shape = {
                    let columns = policy
                        .catalog
                        .columns(relation)
                        .iter()
                        .map(|&col| ShapeColumn {
                            name: ColumnName::from(
                                <&str>::from(policy.catalog.column_name(col)).to_owned(),
                            ),
                            kind: policy.catalog.kind(col),
                        })
                        .collect::<Vec<_>>();
                    Shape::from(columns)
                };
                let prepared = buffers.writes().prepare(&shape);
                let packed = PackTablesServicePort::packed(buffers.as_ref(), packed);
                let row_count = usize::from(packed.rows());
                let width = usize::from(packed.width());
                if row_count == 0_usize {
                    let writer = buffers.writes().write(&prepared, RowCount::from(0_usize));
                    return Ok(writer.finish());
                }

                let mut file_map = Vec::with_capacity(collected.paths.len());
                for path in &collected.paths {
                    file_map.push(Half::from(u32::from(
                        CheckedFileId::try_from((&mut *shard_paths, path))?.0,
                    )));
                }
                let word_count = usize::try_from(u64::from(TextCount::from(&collected.words)))
                    .unwrap_or(0_usize);
                let mut word_map = Vec::with_capacity(word_count);
                for slot in 0_usize..word_count {
                    if let Ok(raw) = u32::try_from(slot) {
                        let bytes = TextBytes::from(&collected.words[TextId::from(raw)]);
                        let dst = policy.dictionaries.intern(words, bytes);
                        word_map.push(Half::from(u32::from(dst)));
                    }
                }

                let absent_cell =
                    if u64::from(u32::from(absent)) < u64::from(TextCount::from(&*words)) {
                        CellWord::from(u64::from(u32::from(absent)))
                    } else {
                        CellWord::from(NULL_WORD)
                    };
                let mut tmp_writer = buffers.writes().write(&prepared, RowCount::from(row_count));
                let kinds = policy.catalog.kinds(relation);
                let mut row_cells = Vec::with_capacity(width);
                for row_idx in 0_usize..row_count {
                    let rn = RowNumber::from(
                        Count::from(row_idx)
                            .checked_fit::<u32>()
                            .ok_or(FileRefusal::OverBudget)?,
                    );
                    row_cells.clear();
                    for (col_idx, &kind) in kinds.iter().enumerate() {
                        let cn = ColumnNumber::from(
                            Count::from(col_idx)
                                .checked_fit::<u32>()
                                .ok_or(FileRefusal::OverBudget)?,
                        );
                        let raw = packed.cell(rn, cn);
                        let mapped = if kind == CellKind::Symbol && u64::from(raw) == NULL_WORD {
                            absent_cell
                        } else {
                            MappedCell::from((kind, raw, (&*file_map), (&*word_map))).0
                        };
                        row_cells.push(mapped);
                    }
                    tmp_writer.row(&row_cells);
                }
                Ok(tmp_writer.finish())
            },
        )
    }
}
/// Maps one cell from a `CollectedPopulation` packed block into the worker's file/word numbering.
/// Out-of-range file, symbol, or node-file identifiers map to [`NULL_WORD`].
impl From<(CellKind, CellWord, &[Half], &[Half])> for MappedCell {
    fn from((kind, raw, file_map, word_map): (CellKind, CellWord, &[Half], &[Half])) -> Self {
        let val = u64::from(raw);
        let null_cell = CellWord::from(NULL_WORD);
        if val == NULL_WORD {
            return Self(raw);
        }
        Self(match kind {
            CellKind::File => match usize::try_from(val) {
                Ok(idx) => file_map.get(idx).map_or(null_cell, |&half| {
                    CellWord::from(u64::from(u32::from(half)))
                }),
                Err(_) => null_cell,
            },
            CellKind::Symbol => match usize::try_from(val) {
                Ok(idx) => word_map.get(idx).map_or(null_cell, |&half| {
                    CellWord::from(u64::from(u32::from(half)))
                }),
                Err(_) => null_cell,
            },
            CellKind::Node => {
                let hi = usize::try_from(val >> 32_u32).unwrap_or(usize::MAX);
                let lo = val & u64::from(u32::MAX);
                file_map.get(hi).map_or(null_cell, |&half| {
                    CellWord::from((u64::from(u32::from(half)) << 32_u32) | lo)
                })
            }
            CellKind::Span | CellKind::Number | CellKind::Flag => raw,
        })
    }
}
