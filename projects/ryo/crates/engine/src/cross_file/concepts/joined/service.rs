//! `PlanInputs`, `Resources`, `RenderRows` implementations and joined population construction.
use super::interface::JoinedServicePort;
use super::types::PhaseFillWriter;
use super::types::{
    BlockKey, DispatchPresence, DispatchedRequest, FrontierSlotKey, InventoryPresence,
    JoinedHandovers, OwnedCutFrontier, PhaseInputs, PhaseRender, PhaseResources, ShardPaths,
};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::constants::{
    EMPTY_BYTES, MSG_ALL_EXCLUDED_INVENTORY, MSG_INCOMPLETE_FRONTIER, MSG_MISSING_FRONTIER,
    MSG_SOURCE_FRONTIER_OPEN, NULL_WORD,
};
use crate::scan::concepts::crossing_origins::types::CarriedInput;
use crate::scan::types::BindingPlace;

use crate::scan::constants::FILE_COLUMN_NAME;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::RequestPlace;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::RenderReason;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::AdmittedSubjects;
use ryo_operators::run::types::FactRows;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;

use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::partition::types::Cut;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, Half, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::collections::BTreeSet;
use std::iter::Chain;
use std::path::Path;
use std::slice::Iter;
use std::sync::{Arc, PoisonError, RwLock};

#[cfg(test)]
use super::types::BlockPresence;

/// Validates that a file count/index fits within `u32` and converts it to a [`FileId`].
///
/// # Errors
///
/// Returns [`TableError::TooManyRows`] when `ordinal > u32::MAX`.
pub(crate) fn checked_file_id(ordinal: Count) -> Result<FileId, TableError> {
    u32::try_from(usize::from(ordinal))
        .map(FileId::from)
        .map_err(|_err| TableError::TooManyRows)
}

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
        self.base_paths.iter().chain(self.extra_paths.iter())
    }
}
impl<'a> ShardPaths<'a> {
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

    /// Interns `path` into this shard's path table, reusing coordinator and overlay ordinals.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Table`] when the combined path count exceeds `u32::MAX`.
    pub(crate) fn intern_path(&mut self, path: &FilePath) -> Result<FileId, FileRefusal> {
        if let Some(&id) = self.base_path_ids.get(path) {
            return Ok(id);
        }
        if let Some(&id) = self.extra_path_ids.get(path) {
            return Ok(id);
        }
        let next = checked_file_id(Count::from(&*self)).map_err(FileRefusal::Table)?;
        self.extra_paths.push(path.clone());
        let _prev = self.extra_path_ids.insert(path.clone(), next);
        Ok(next)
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
            blocks: RwLock::new(FxHashMap::default()),
            frontiers: RwLock::new(FxHashMap::default()),
            dispatched_requests: Vec::new(),
            notes: FxHashMap::default(),
            manifests: FxHashMap::default(),
        }
    }

    /// Interns `path` in the coordinator's joined file numbering and returns its ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] when the distinct path count exceeds `u32::MAX`.
    pub(crate) fn intern_path(&mut self, path: SourcePath<'_>) -> Result<FileId, TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = checked_file_id(Count::from(self.paths.len()))?;
        self.paths.push(owned.clone());
        let _prev = self.path_ids.insert(owned, id);
        Ok(id)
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

    /// Pre-reserves `blocks`, `frontiers`, and multi-worker `dispatched_requests` capacities before
    /// coordinator handover renumbering.
    pub(crate) fn reserve_for_join(&mut self, blocks: Count, frontiers: Count, dispatched: Count) {
        self.blocks
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .reserve(usize::from(blocks));
        self.frontiers
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .reserve(usize::from(frontiers));
        if usize::from(dispatched) > 0_usize {
            self.dispatched_requests.reserve(usize::from(dispatched));
        }
    }

    /// Inserts one packed carried block before shard execution begins.
    pub(crate) fn insert_block(&mut self, key: BlockKey, packed: S::Packed) {
        let guard = self
            .blocks
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let _prev = guard.insert(key, Arc::new(packed));
    }

    /// Inserts one cut frontier before shard execution begins.
    pub(crate) fn insert_frontier(&mut self, key: FrontierSlotKey, frontier: OwnedCutFrontier) {
        self.insert_frontier_arc(key, Arc::new(frontier));
    }

    /// Inserts one pre-wrapped cut frontier handle before shard execution begins.
    pub(crate) fn insert_frontier_arc(
        &mut self,
        key: FrontierSlotKey,
        frontier: Arc<OwnedCutFrontier>,
    ) {
        let guard = self
            .frontiers
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let _prev = guard.insert(key, frontier);
    }

    /// Clones the shared handle to one packed carried block without holding the lock across work.
    #[cfg(test)]
    pub(crate) fn get_block(&self, key: BlockKey) -> Option<Arc<S::Packed>> {
        let guard = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map(Arc::clone)
    }

    /// Reports whether `key` is currently retained in `blocks`.
    #[cfg(test)]
    pub(crate) fn contains_block(&self, key: BlockKey) -> BlockPresence {
        let guard = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        if guard.contains_key(&key) {
            BlockPresence::Present
        } else {
            BlockPresence::Absent
        }
    }

    /// Clones the shared handle to one cut frontier without holding the lock across work.
    #[cfg(test)]
    pub(crate) fn get_frontier(&self, key: &FrontierSlotKey) -> Option<Arc<OwnedCutFrontier>> {
        let guard = self
            .frontiers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.get(key).map(Arc::clone)
    }

    /// Releases a batch of frontier slots under a single write lock.
    pub(crate) fn release_frontiers_batch(&self, keys: &[FrontierSlotKey]) {
        if keys.is_empty() {
            return;
        }
        let mut guard = self
            .frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        for &key in keys {
            let _removed = guard.remove(&key);
        }
    }

    /// Releases a batch of carried blocks under a single write lock.
    pub(crate) fn release_blocks_batch(&self, keys: &[BlockKey]) {
        if keys.is_empty() {
            return;
        }
        let mut guard = self.blocks.write().unwrap_or_else(PoisonError::into_inner);
        for &key in keys {
            let _removed = guard.remove(&key);
        }
    }

    /// Drops per-file project notes and manifests once closed project collection has finished.
    pub(crate) fn clear_collection_inputs(&mut self) {
        self.notes = FxHashMap::default();
        self.manifests = FxHashMap::default();
    }

    /// Drops any remaining unvisited carried blocks and frontiers during final cleanup.
    pub(crate) fn clear_unvisited(&self) {
        self.frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Returns the number of currently retained packed blocks.
    #[cfg(test)]
    pub(crate) fn live_block_count(&self) -> Count {
        Count::from(
            self.blocks
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }

    /// Returns the number of currently retained frontier slots.
    #[cfg(test)]
    pub(crate) fn live_frontier_count(&self) -> Count {
        Count::from(
            self.frontiers
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }
}

impl<S, T: TreeLookupServicePort> PlanInputs<S> for PhaseInputs<'_, S, T>
where
    S: Tables,
{
    type TreeReader = T;

    fn tree_reader(&self) -> &Self::TreeReader {
        self.reader
    }

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match self.facts.get(&relation) {
            Some(table) => FactRows::Lent(table.clone()),
            None => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    type Fill<'a, W>
        = PhaseFillWriter<&'a mut Self, W, &'a mut Dictionary>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table> {
        match self.frontiers.get(&place.input) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(
                u32::try_from(usize::from(place.input))
                    .unwrap_or(u32::MAX)
                    .into(),
            ),
        }
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted.get(&number) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(u32::from(number).into()),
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
        self.empty_tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::AfterLastFile(AdmittedSubjects(self.admitted))
    }

    fn kind_words(&self) -> &[CellWord] {
        &[]
    }

    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }

    fn native_extent(&self, _relation: RelationInput) -> NativeExtent {
        NativeExtent::Filled
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        &[]
    }
}

impl<P, W, D> From<(P, W, D)> for PhaseFillWriter<P, W, D> {
    fn from((inputs, writer, words): (P, W, D)) -> Self {
        Self(inputs, writer, words)
    }
}
impl<P, W, D> RelationFillServicePort for PhaseFillWriter<P, W, D> {
    fn fill(self, _relation: RelationInput, _demand: &Demand) -> Result<(), OperatorFault> {
        Ok(())
    }
}
impl RenderRows for PhaseRender {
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

impl<I: InternServicePort> Resources for PhaseResources<'_, I> {
    type Render<'a>
        = PhaseRender
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        match self.resolve_path(file) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let Some(path) = self.resolve_path(file) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(CapturePath::from(owned))
    }

    fn absent_word(&self) -> TextId {
        self.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        PhaseRender
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(EMPTY_BYTES)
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

/// Joins each crossing's packed pieces in `files` order into store-backed populations using
/// `FileBuffers::population` without copying carried cells.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] when a frontier is missing/incomplete or [`FileRefusal::Table`]
/// on provider/step shape mismatch or row-count overflow.
pub(crate) fn build_joined_frontiers<S>(
    cut: &Cut,
    files: &[FileId],
    binding: BindingPlace,
    request: RequestPlace,
    joined: &JoinedHandovers<S>,
    buffers: &mut impl RunServicePort<S>,
) -> Result<FxHashMap<InputNumber, S::Table>, FileRefusal>
where
    S: Tables,
{
    let crossing_count = cut.crossing.len();
    let mut per_crossing: Vec<Vec<Arc<S::Packed>>> = vec![Vec::new(); crossing_count];
    let mut needed_blocks: Vec<(usize, BlockKey)> = Vec::new();

    {
        let frontiers_guard = joined
            .frontiers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        for &file in files {
            let key = FrontierSlotKey {
                file,
                binding,
                request,
            };
            let Some(frontier) = frontiers_guard.get(&key) else {
                if joined.is_dispatched(file, request) == DispatchPresence::Dispatched {
                    continue;
                }
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_MISSING_FRONTIER.to_owned(),
                )));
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
    }

    if !needed_blocks.is_empty() {
        let blocks_guard = joined.blocks.read().unwrap_or_else(PoisonError::into_inner);
        for (cross_idx, block_key) in needed_blocks {
            let Some(packed) = blocks_guard.get(&block_key) else {
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_SOURCE_FRONTIER_OPEN.to_owned(),
                )));
            };
            if let Some(bucket) = per_crossing.get_mut(cross_idx) {
                bucket.push(Arc::clone(packed));
            }
        }
    }

    let mut out = FxHashMap::default();
    for (cross_idx, (crossing, pieces)) in cut.crossing.iter().zip(per_crossing.iter()).enumerate()
    {
        let prepared = buffers.writes().prepare(&crossing.shape);
        let table = if pieces.is_empty() {
            buffers
                .writes()
                .population(&prepared, &[])
                .map_err(FileRefusal::Table)?
        } else {
            let piece_refs: Vec<&S::Packed> = pieces.iter().map(Arc::as_ref).collect();
            buffers
                .writes()
                .population(&prepared, &piece_refs)
                .map_err(FileRefusal::Table)?
        };
        let _prev = out.insert(InputNumber::from(cross_idx), table);
    }
    Ok(out)
}

/// Synthesizes the `filesystem.file` inventory table for a cross-file request, excluding absent
/// files and refusing when all partitions were excluded over a nonempty inventory.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] when `admitted` is empty while `inventory_state` is `NonEmpty`.
pub(crate) fn build_inventory_table<S>(
    admitted: &[FileId],
    missing: &BTreeSet<FileId>,
    inventory_state: InventoryPresence,
    buffers: &mut impl RunServicePort<S>,
) -> Result<S::Table, FileRefusal>
where
    S: Tables,
{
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
        .filter(|id| !missing.contains(id))
        .collect();
    let mut writer = buffers
        .writes()
        .write(&prepared, RowCount::from(present.len()));
    for file_id in present {
        writer.row(&[CellWord::from(u64::from(u32::from(file_id)))]);
    }
    Ok(writer.finish())
}

/// Sub-service owning the injected catalog for materializing packed closed project relations.
#[derive(Debug)]
pub(super) struct JoinedService<Cat, I, D> {
    /// Shared relation catalog metadata.
    catalog: Arc<Cat>,
    /// Resolve collected spelling IDs.
    dictionaries: D,
    /// Production measurement adapter.
    instruments: I,
}

impl<Cat, I, D: InternServicePort> JoinedService<Cat, I, D>
where
    Cat: Catalog,
    I: Instruments,
{
    /// Constructs a joined table materialization service owning `catalog`.
    pub(super) const fn new(catalog: Arc<Cat>, dictionaries: D, instruments: I) -> Self {
        Self {
            catalog,
            dictionaries,
            instruments,
        }
    }

    /// Translate collected paths and word IDs before populating the worker table.
    fn renumber_project_rows<S>(
        &self,
        relation: Relation,
        collected: &CollectedPopulation<S::Packed>,
        packed: &S::Packed,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        buffers: &mut impl RunServicePort<S>,
    ) -> Result<S::Table, FileRefusal>
    where
        S: Tables,
    {
        let shape = {
            let columns = self
                .catalog
                .columns(relation)
                .iter()
                .map(|&col| ShapeColumn {
                    name: ColumnName::from(<&str>::from(self.catalog.column_name(col)).to_owned()),
                    kind: self.catalog.kind(col),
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
            file_map.push(Half::from(u32::from(shard_paths.intern_path(path)?)));
        }
        let word_count =
            usize::try_from(u64::from(TextCount::from(&collected.words))).unwrap_or(0_usize);
        let mut word_map = Vec::with_capacity(word_count);
        for slot in 0_usize..word_count {
            if let Ok(raw) = u32::try_from(slot) {
                let bytes = TextBytes::from(&collected.words[TextId::from(raw)]);
                let dst = self.dictionaries.intern(words, bytes);
                word_map.push(Half::from(u32::from(dst)));
            }
        }

        let mut tmp_writer = buffers.writes().write(&prepared, RowCount::from(row_count));
        let kinds = self.catalog.kinds(relation);
        let mut row_cells = Vec::with_capacity(width);
        for row_idx in 0_usize..row_count {
            let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            row_cells.clear();
            for (col_idx, &kind) in kinds.iter().enumerate() {
                let cn = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
                let raw = packed.cell(rn, cn);
                let mapped = map_collected_cell(kind, raw, &file_map, &word_map);
                row_cells.push(mapped);
            }
            tmp_writer.row(&row_cells);
        }
        Ok(tmp_writer.finish())
    }
}

/// Maps one cell from a `CollectedPopulation` packed block into the worker's file/word numbering.
/// Out-of-range file, symbol, or node-file identifiers map to [`NULL_WORD`].
pub(crate) fn map_collected_cell(
    kind: CellKind,
    raw: CellWord,
    file_map: &[Half],
    word_map: &[Half],
) -> CellWord {
    let val = u64::from(raw);
    if val == NULL_WORD {
        return raw;
    }
    let null_cell = CellWord::from(NULL_WORD);
    match kind {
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
    }
}

impl<Cat, I, D: InternServicePort> JoinedServicePort for JoinedService<Cat, I, D>
where
    Cat: Catalog + Send + Sync,
    I: Instruments,
{
    fn materialize_project_table<S>(
        &self,
        relation: Relation,
        collected: &CollectedPopulation<S::Packed>,
        packed: &S::Packed,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        buffers: &mut impl RunServicePort<S>,
    ) -> Result<S::Table, FileRefusal>
    where
        S: Tables,
    {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::materialize_project_table)).into(),
            || self.renumber_project_rows(relation, collected, packed, shard_paths, words, buffers),
        )
    }
}
