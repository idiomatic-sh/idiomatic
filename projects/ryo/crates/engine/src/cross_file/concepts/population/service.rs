// ignore: idiomatic.arch/file-length - Cohesive per-file project population service combining PopulationCatalog/ClosedPopulations/ProjectPopulation impls, layout probing, precollected slicing, live in-visit reading, and ProjectTables after schema-shape and types-shape consolidation.

//! Per-file `ProjectPopulation` construction, `ClosedPopulations` retention, layout probing,
//! precollected file slicing, live in-visit `file_rows` reading, and `ProjectTables`.

use super::interface::{BuildPopulation, PopulationFactory};
use super::types::{
    CachedPopulation, ClosedPopulationKey, ClosedPopulations, CollectedPopulation, PartSource,
    PopulationBuild, PopulationCatalog, PopulationPart, PrecollectedProviderOutput,
    RelationFileSlice, RuleProjectRelations, VisitContext, VisitDrainTarget, VisitReadRequest,
};
use crate::cross_file::concepts::joined::service::checked_file_id;
use crate::cross_file::concepts::project_collect::service::{
    ProjectWriterService, SymbolInterner, observe_sorted_entries, pack_whole_table,
    receipt_matches, release_writers, repository_kind, write_empty_fill,
};
use crate::cross_file::concepts::project_collect::types::{
    ProjectRowCollector, ReceiptCheck, RelationWriter,
};
use crate::cross_file::constants::{
    CLOSED_POPULATION_LIMIT, EMPTY_RELATION_NAME, MSG_NOT_IN_INVENTORY_SUFFIX, MSG_RECEIPT_DIFFERS,
    NULL_WORD,
};
use crate::cross_file::types::{
    CrossFileCount, CrossFilePoint, ProjectInputs, ProjectReach, ProjectRoot,
};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::FileLanguage;
use core::fmt;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{
    Coverage, FileNote, FilePath, FileProject, LanguagePort, NoteRequest, ObservedEntries,
    PerFileSupport, ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest, ProjectToRead,
    SourcePath, SymbolTable, Symbols,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::{
    catalog::interface::Catalog,
    catalog::types::{NameRef, Relation, RelationLookup, RelationNotes, RowScope},
    cells::types::FileId,
    description::interface::Description,
};
use ryo_symbols::{intern::types::Dictionary, lookup::types::FrozenDictionary};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, ColumnName, Count, RowCount, RowNumber, ShapeColumn},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    table_write::interface::TableWriteServicePort as _,
    tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::sync::Arc;

impl PopulationCatalog {
    /// Captures all relation names and column kinds from the injected `catalog`.
    #[cfg(test)]
    #[must_use = "Store PopulationCatalog in PopulationState to avoid hard-coding CatalogService."]
    pub(crate) fn from_catalog<Cat>(catalog: &Cat) -> Self
    where
        Cat: Catalog,
    {
        let mut kinds = FxHashMap::default();
        let mut names = FxHashMap::default();
        for &rel in catalog.all() {
            let _prev_k = kinds.insert(rel, catalog.kinds(rel));
            let _prev_n = names.insert(rel, catalog.name(rel));
        }
        Self { kinds, names }
    }

    /// Returns column cell kinds for `relation`.
    pub(crate) fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.kinds.get(&relation).copied().unwrap_or(&[])
    }

    /// Returns the catalog name of `relation`.
    pub(crate) fn name(&self, relation: Relation) -> NameRef<'static> {
        self.names
            .get(&relation)
            .copied()
            .unwrap_or_else(|| NameRef::from(EMPTY_RELATION_NAME))
    }
}

impl<K> ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    /// Starts an empty retained collection set.
    #[must_use = "Pass ClosedPopulations to CrossFileServicePort::cross_file to retain validated closed reads across calls."]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Looks up a previously collected population matching `key` without changing recency.
    pub(crate) fn find(&self, key: &ClosedPopulationKey) -> Option<&CollectedPopulation<K>> {
        self.entries
            .iter()
            .find(|entry| &entry.key == key)
            .map(|entry| entry.population.as_ref())
    }

    /// Looks up a previously collected population matching `key`, promoting it to most-recently-used.
    pub(crate) fn find_and_promote(
        &mut self,
        key: &ClosedPopulationKey,
    ) -> Option<Arc<CollectedPopulation<K>>> {
        let pos = self.entries.iter().position(|entry| &entry.key == key)?;
        if let Some(tail) = self.entries.get_mut(pos..) {
            tail.rotate_left(1_usize);
        }
        self.entries
            .last()
            .map(|entry| Arc::clone(&entry.population))
    }

    /// Stores or replaces a successfully collected population under `key`, evicting the least
    /// recently used entry whenever capacity exceeds [`CLOSED_POPULATION_LIMIT`].
    pub(crate) fn insert(
        &mut self,
        key: ClosedPopulationKey,
        population: Arc<CollectedPopulation<K>>,
    ) {
        if let Some(pos) = self.entries.iter().position(|entry| entry.key == key) {
            let _removed = self.entries.remove(pos);
        }
        self.entries.push(CachedPopulation { key, population });
        while self.entries.len() > CLOSED_POPULATION_LIMIT {
            let _evicted = self.entries.remove(0_usize);
        }
    }

    /// Evicts any cached entry matching `key` (for example, after a failed freshness check).
    pub(crate) fn remove(&mut self, key: &ClosedPopulationKey) {
        if let Some(pos) = self.entries.iter().position(|entry| &entry.key == key) {
            let _removed = self.entries.remove(pos);
        }
    }

    /// Returns the number of retained closed collections.
    #[cfg(test)]
    pub(crate) fn len(&self) -> Count {
        Count::from(self.entries.len())
    }
}

impl VisitContext {
    /// Borrows this visit context as a zero-clone [`ProjectRequest`] paired with `observed`.
    pub(crate) fn request<'a>(&'a self, observed: &'a ObservedEntries) -> ProjectRequest<'a> {
        ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: observed,
            manifests: &[],
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }
}

/// Owned per-file project population returned by `CrossFileServicePort::project_population` and lent to
/// per-file scanning through `ProjectTables`.
pub struct ProjectPopulation<F, I, Sym, P, D>
where
    F: ryo_table::tables::interface::TablesServicePort + Send,
    I: Instruments,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync,
{
    /// Read shared blocks without allocating a new worker.
    pub(crate) stores: Arc<F>,
    /// Per-rule reachability decision (`PerFile` vs `WholeProject`).
    pub(crate) reach: FxHashMap<RuleOrdinal, ProjectReach>,
    /// Relation parts across all per-file-eligible selected layouts.
    pub(crate) parts: FxHashMap<
        Relation,
        PopulationPart<
            <F::Store as ryo_table::pack_tables::interface::PackTablesServicePort>::Packed,
        >,
    >,
    /// Frozen symbol dictionary decoding `Symbol` cells stored in precollected packed blocks.
    pub(crate) words: FrozenDictionary,
    /// Present when at least one eligible part reads live notes during file visits.
    pub(crate) visit: Option<VisitContext>,
    /// Snapshot of relation names and column kinds captured from the injected catalog.
    pub(crate) catalog: PopulationCatalog,
    /// Shared language symbol table reader retained for in-visit project reads.
    pub(crate) interner: SymbolInterner<Sym, D>,
    /// Encoder bound once for all live typed batches on this population.
    pub(crate) projector: P,
    /// Measuring adapter retained for `ProjectTables::file_tables`.
    pub(crate) instruments: I,
}

impl<F, I, Sym, P, D> fmt::Debug for ProjectPopulation<F, I, Sym, P, D>
where
    F: ryo_table::tables::interface::TablesServicePort + Send,
    I: Instruments,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ProjectPopulation))
            .field(stringify!(reach), &self.reach.len())
            .field(stringify!(parts), &self.parts.len())
            .field(stringify!(has_visit), &self.visit.is_some())
            .finish_non_exhaustive()
    }
}

impl<F, I, Sym, P, D: ryo_symbols::intern::interface::InternServicePort>
    ProjectPopulation<F, I, Sym, P, D>
where
    F: StoreFactory + Send,
    I: Instruments,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync,
{
    /// Answers whether `rule` may read the project per file (`PerFile`) or only in the cross-file
    /// run (`WholeProject`).
    #[must_use = "Use ProjectReach to route rules between per-file scan and cross_file."]
    pub fn per_file(&self, rule: RuleOrdinal) -> ProjectReach {
        self.reach
            .get(&rule)
            .copied()
            .unwrap_or(ProjectReach::WholeProject)
    }

    /// Executes live in-visit `ProjectEngine::file_rows` for one file and drains into `fills`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on missing inventory path, receipt mismatch, or engine error.
    pub(crate) fn read_visit_tables<O, W>(
        &self,
        visit: &VisitContext,
        req: &VisitReadRequest<'_, O>,
        words: &mut Dictionary,
        fills: &mut [W],
        result: &mut ProjectFileRead,
    ) -> Result<Count, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        let at_idx = visit
            .files
            .binary_search_by(|listed| listed.as_ref().cmp(req.path.as_ref()))
            .map_err(|_pos| {
                FileRefusal::Project(ProjectRefusal::from(format!(
                    "{}{MSG_NOT_IN_INVENTORY_SUFFIX}",
                    req.path.as_ref()
                )))
            })?;
        let at_id = checked_file_id(Count::from(at_idx)).map_err(FileRefusal::Table)?;
        let conn = match req.language {
            FileLanguage::Unclaimed => None,
            FileLanguage::Claimed(lang_num) => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                visit.connections.get(lang_idx)
            }
        };
        let Some(conn) = conn else {
            fill_empty_visits(&self.catalog, req.visit_rels, req.visit_indices, fills);
            result.visit_projects = Count::from(1_usize);
            return Ok(Count::from(0_usize));
        };

        let engine = conn.project();
        if engine.per_file_support() == PerFileSupport::Unsupported {
            fill_empty_visits(&self.catalog, req.visit_rels, req.visit_indices, fills);
            return Ok(Count::from(0_usize));
        }
        let empty_observed = ObservedEntries::default();
        let base_request = visit.request(&empty_observed);
        let mut entries = ProjectEntries::default();
        engine.file_entries(&base_request, at_id, req.notes, &mut entries);
        let observed = observe_sorted_entries(req.observe, &mut entries);
        let mut symbols = Symbols::default();
        let mut staged = ProjectFileRows::new();
        match engine.file_rows(
            &base_request,
            at_id,
            req.notes,
            &observed,
            &mut symbols,
            &mut staged,
        ) {
            Ok(resolved) => {
                if receipt_matches(&observed, &resolved.observed_entries)
                    == ReceiptCheck::Mismatched
                {
                    return Err(FileRefusal::Project(ProjectRefusal::from(
                        MSG_RECEIPT_DIFFERS.to_owned(),
                    )));
                }
                let mut collector = ProjectRowCollector::default();
                self.projector.project_rows(&mut staged, &mut collector);
                let target = VisitDrainTarget {
                    catalog: &self.catalog,
                    symbols: &symbols,
                    inventory_at: at_id,
                    target_file: req.file,
                    visit_rels: req.visit_rels,
                    visit_indices: req.visit_indices,
                };
                let rows = self.interner.drain_visit_rows(
                    collector,
                    &target,
                    words,
                    fills,
                    &mut result.partial,
                )?;
                result.visit_projects = Count::from(1_usize);
                Ok(rows)
            }
            Err(ProjectError::Unsupported) => {
                fill_empty_visits(&self.catalog, req.visit_rels, req.visit_indices, fills);
                Ok(Count::from(0_usize))
            }
            Err(err) => Err(FileRefusal::Project(ProjectRefusal::from(err.to_string()))),
        }
    }
}

/// Writes empty columns into each requested in-visit fill slot using the injected catalog kinds.
fn fill_empty_visits<W>(
    catalog: &PopulationCatalog,
    visit_rels: &[Relation],
    visit_indices: &[Count],
    fills: &mut [W],
) where
    W: TableFill,
{
    for (&idx, &rel) in visit_indices.iter().zip(visit_rels) {
        if let Some(sink) = fills.get_mut(usize::from(idx)) {
            write_empty_fill(catalog.kinds(rel), sink);
        }
    }
}

/// Creates the project population builder selected by the composing edge.
pub struct ProjectPopulationFactory<B>(core::marker::PhantomData<fn() -> B>);

impl<B> fmt::Debug for ProjectPopulationFactory<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(stringify!(ProjectPopulationFactory))
    }
}

impl<B> Default for ProjectPopulationFactory<B> {
    fn default() -> Self {
        Self(core::marker::PhantomData)
    }
}

impl<B, SharedParts> PopulationFactory<SharedParts> for ProjectPopulationFactory<B>
where
    B: BuildPopulation + From<SharedParts>,
{
    type Builder = B;

    fn create(self, inputs: SharedParts) -> Self::Builder {
        B::from(inputs)
    }
}

/// Collaborators shared between project population and cross-file collection.
#[derive(Debug)]
pub struct PopulationParts<L, F, Cat, Desc, Sym, I, P, D> {
    /// Language provider for project facts.
    pub language: Arc<L>,
    /// Worker table factory.
    pub stores: Arc<F>,
    /// Relation catalog for this request.
    pub catalog: Arc<Cat>,
    /// Relation metadata for project notes.
    pub description: Desc,
    /// Language symbol decoder.
    pub symbols: Arc<Sym>,
    /// Typed row projector.
    pub projector: P,
    /// Measurement adapter for the run.
    pub instruments: I,
    /// Factory for worker dictionaries.
    pub dictionaries: D,
}

/// Sub-service owning language, stores, catalog, description, symbol table, and instrumentation
/// for building per-file [`ProjectPopulation`] layouts.
pub struct ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D> {
    /// Shared linked-language port.
    language: Arc<L>,
    /// Shared table store factory.
    stores: Arc<F>,
    /// Shared relation catalog metadata.
    catalog: Arc<Cat>,
    /// Relation writer service owning the shared catalog and symbol table.
    writers: ProjectWriterService<Cat, Sym, D>,
    /// Shared language symbol table reader.
    symbols: Arc<Sym>,
    /// Relation description metadata (`needs_notes`).
    description: Desc,
    /// Project typed rows into the existing staging buffers.
    projector: P,
    /// Measuring adapter.
    instruments: I,
    /// Creates worker dictionaries from frozen words.
    dictionaries: D,
}

impl<L, F, Cat, Desc, Sym, I, P, D> fmt::Debug
    for ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ProjectPopulationService))
            .finish_non_exhaustive()
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D> From<PopulationParts<L, F, Cat, Desc, Sym, I, P, D>>
    for ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync + Clone,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn from(inputs: PopulationParts<L, F, Cat, Desc, Sym, I, P, D>) -> Self {
        Self::new(inputs)
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D> ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync + Clone,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    /// Shares the coordinator's inputs and binds the project writer once.
    pub(super) fn new(inputs: PopulationParts<L, F, Cat, Desc, Sym, I, P, D>) -> Self {
        let PopulationParts {
            language,
            stores,
            catalog,
            description,
            symbols,
            projector,
            instruments,
            dictionaries,
        } = inputs;
        let writers = ProjectWriterService::new(
            Arc::clone(&catalog),
            Arc::clone(&symbols),
            dictionaries.clone(),
        );
        Self {
            language,
            stores,
            catalog,
            writers,
            symbols,
            description,
            projector,
            instruments,
            dictionaries,
        }
    }

    /// Captures relation names and column kinds from this service's injected catalog.
    fn snapshot_catalog(&self) -> PopulationCatalog {
        let mut kinds = FxHashMap::default();
        let mut names = FxHashMap::default();
        for &rel in self.catalog.all() {
            let _prev_k = kinds.insert(rel, self.catalog.kinds(rel));
            let _prev_n = names.insert(rel, self.catalog.name(rel));
        }
        PopulationCatalog { kinds, names }
    }

    /// Resolves each selected rule's ordered, deduplicated project-scope catalog relations.
    fn selected_project_relations(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
    ) -> Vec<RuleProjectRelations> {
        let mut out = Vec::with_capacity(selected.len());
        for &ordinal in selected {
            let mut rels = Vec::new();
            for base in ryo_programs::bases(programs, ordinal) {
                if let RelationLookup::Found(rel) = self
                    .catalog
                    .relation_named(NameRef::from(base.name.as_ref()))
                    && self.catalog.scope_of(rel) == RowScope::Project
                    && !rels.contains(&rel)
                {
                    rels.push(rel);
                }
            }
            out.push(RuleProjectRelations {
                rule: ordinal,
                relations: rels,
            });
        }
        out
    }

    /// Builds a [`VisitContext`] when linked languages statically support per-file resolution for
    /// all `in_visit` relations.
    fn probe_visit_context<O>(
        &self,
        inputs: &ProjectInputs<'_, O>,
        in_visit: &[Relation],
    ) -> Option<VisitContext> {
        if self.supports_in_visit(inputs.inventory, in_visit) == Presence::Absent {
            return None;
        }
        Some(VisitContext {
            root: inputs.root.clone(),
            repository: repository_kind(inputs),
            search_scope: inputs.scope.clone(),
            given_inventory: inputs.given_inventory.clone(),
            files: inputs.inventory.to_vec(),
            wanted: in_visit.to_vec(),
            connections: self.language.connections().to_vec(),
        })
    }

    /// Builds the table [`Shape`] of a catalog relation from the injected catalog.
    fn catalog_shape(&self, relation: Relation) -> Shape {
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
    }

    /// Slices a single precollected table by its unique `File` column into per-path packed blocks.
    fn slice_table_by_file<S>(
        &self,
        store: &mut S,
        rel: Relation,
        kinds: &[CellKind],
        table: S::Table,
        all_paths: &[FilePath],
    ) -> Option<FxHashMap<FilePath, S::Packed>>
    where
        S: Tables,
    {
        let key_col_idx = kinds.iter().position(|&kind| kind == CellKind::File)?;
        let key_col = ColumnNumber::from(u32::try_from(key_col_idx).unwrap_or(u32::MAX));
        let mut by_file: BTreeMap<FilePath, Vec<RowNumber>> = BTreeMap::new();
        {
            let reader = store.read(&table);
            let row_count = usize::from(reader.rows());
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                let file_raw = u64::from(reader.cell(rn, key_col));
                let path = if file_raw == NULL_WORD {
                    None
                } else {
                    match usize::try_from(file_raw) {
                        Ok(idx) => all_paths.get(idx),
                        Err(_) => None,
                    }
                };
                let Some(path) = path else {
                    store.release(table);
                    return None;
                };
                by_file.entry(path.clone()).or_default().push(rn);
            }
        }
        let shape = self.catalog_shape(rel);
        let prepared = store.prepare(&shape);
        let all_cols: Vec<ColumnNumber> = (0_usize..kinds.len())
            .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)))
            .collect();
        let mut file_blocks: FxHashMap<FilePath, S::Packed> = FxHashMap::default();
        for (path, rows) in by_file {
            let mut sub_writer = store.write(&prepared, RowCount::from(rows.len()));
            {
                let reader = store.read(&table);
                sub_writer.gather(
                    all_cols
                        .iter()
                        .map(|&col| rows.iter().map(move |&row| reader.cell(row, col))),
                    RowCount::from(rows.len()),
                );
            }
            let sub_table = sub_writer.finish();
            let Ok(packed) = pack_whole_table(store, &sub_table, Count::from(kinds.len())) else {
                store.release(sub_table);
                store.release(table);
                return None;
            };
            store.release(sub_table);
            let _prev = file_blocks.insert(path, packed);
        }
        store.release(table);
        Some(file_blocks)
    }

    /// Probes candidate entries, observes them, and reads raw precollected rows from the provider.
    fn query_precollected_provider<O>(
        &self,
        inputs: &ProjectInputs<'_, O>,
        kept: &[Relation],
    ) -> Option<PrecollectedProviderOutput>
    where
        O: FileProject,
    {
        let empty_notes = vec![FileNote::Unwritten; inputs.inventory.len()];
        let entry_start = self
            .instruments
            .enter(CrossFilePoint::PopulationEntries.into());
        let probe_read = ProjectToRead {
            root: inputs.root,
            repository: repository_kind(inputs),
            search_scope: inputs.scope,
            given_inventory: inputs.given_inventory,
            observed_entries: &ObservedEntries::default(),
            manifests: &[],
            files: inputs.inventory,
            notes: &empty_notes,
            wanted: kept,
        };
        let mut entries = ProjectEntries::default();
        entries
            .0
            .extend(self.language.project_entries(&probe_read).0);
        let entry_count = Count::from(entries.0.len());
        let entry_rows = u64::try_from(usize::from(entry_count)).unwrap_or(u64::MAX);
        self.instruments.leave(
            entry_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(entry_rows),
            }],
        );

        let obs_start = self
            .instruments
            .enter(CrossFilePoint::PopulationObserve.into());
        let observed = observe_sorted_entries(inputs.observe, &mut entries);
        drop(entries);
        self.instruments.leave(obs_start, &[]);

        let read_req = ProjectToRead {
            observed_entries: &observed,
            ..probe_read
        };
        let prov_start = self
            .instruments
            .enter(CrossFilePoint::PopulationProvider.into());
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::new();
        let answer_res = self.language.project(&read_req, &mut symbols, &mut rows);
        drop(empty_notes);
        let collected = match answer_res {
            Ok(answer)
                if receipt_matches(&observed, &answer.observed_entries)
                    == ReceiptCheck::Matches
                    && answer.refused.is_empty() =>
            {
                let collect_start = self
                    .instruments
                    .enter(CrossFilePoint::PopulationCollect.into());
                let collector = ProjectRowCollector::from(rows);
                self.instruments.leave(collect_start, &[]);
                Some((answer, collector))
            }
            Ok(_) | Err(_) => None,
        };
        self.instruments.leave(prov_start, &[]);
        let (answer, collector) = collected?;
        if !collector.partials.is_empty() {
            return None;
        }
        let mut all_paths = inputs.inventory.to_vec();
        all_paths.extend(answer.unlisted);
        Some(PrecollectedProviderOutput {
            all_paths,
            symbols,
            collector,
        })
    }

    /// Collects and packs precollected relations sliced by file path for one per-file layout.
    fn collect_precollected_slices<S, O>(
        &self,
        store: &mut S,
        inputs: &ProjectInputs<'_, O>,
        kept: &[Relation],
        words: &mut Dictionary,
    ) -> Option<Vec<RelationFileSlice<S::Packed>>>
    where
        S: Tables,
        O: FileProject,
    {
        let PrecollectedProviderOutput {
            all_paths,
            symbols,
            collector,
        } = self.query_precollected_provider(inputs, kept)?;
        let all_sliceable = kept.iter().all(|&rel| {
            let kinds = self.catalog.kinds(rel);
            kinds.iter().filter(|&&kind| kind == CellKind::File).count() == 1_usize
                && !kinds
                    .iter()
                    .any(|&kind| matches!(kind, CellKind::Node | CellKind::Span))
        });
        if !all_sliceable {
            return None;
        }
        let mut writers: FxHashMap<Relation, RelationWriter<S::Writer>> = FxHashMap::default();
        for &rel in kept {
            let _prev = writers.insert(rel, self.writers.open_relation_writer(store, rel));
        }

        let mut partials = Vec::new();
        if self
            .writers
            .drain_into_writers::<S>(
                collector,
                &symbols,
                &all_paths,
                words,
                &mut writers,
                &mut partials,
            )
            .is_err()
            || !partials.is_empty()
        {
            release_writers(store, &mut writers, kept);
            return None;
        }

        let mut sliced = Vec::with_capacity(kept.len());
        for &rel in kept {
            let Some(entry) = writers.remove(&rel) else {
                release_writers(store, &mut writers, kept);
                return None;
            };
            let table = entry.writer.finish();
            let Some(blocks) = self.slice_table_by_file(store, rel, entry.kinds, table, &all_paths)
            else {
                release_writers(store, &mut writers, kept);
                return None;
            };
            sliced.push(RelationFileSlice {
                relation: rel,
                slices: blocks,
            });
        }
        Some(sliced)
    }

    /// Evaluates one distinct ordered relation set and records its parts on `PerFile` success.
    fn evaluate_relation_set<S, O>(
        &self,
        store: &mut S,
        inputs: &ProjectInputs<'_, O>,
        rels: &[Relation],
        build: &mut PopulationBuild<S::Packed>,
    ) -> ProjectReach
    where
        S: Tables,
        O: FileProject,
    {
        let mut in_visit = Vec::new();
        let mut kept = Vec::new();
        for &rel in rels {
            if self.description.needs_notes(rel) == RelationNotes::Needed {
                in_visit.push(rel);
            } else {
                kept.push(rel);
            }
        }
        for &rel in &in_visit {
            let file_cols = self
                .catalog
                .kinds(rel)
                .iter()
                .filter(|&&kind| kind == CellKind::File)
                .count();
            if file_cols != 1_usize {
                return ProjectReach::WholeProject;
            }
        }
        if !in_visit.is_empty()
            && self.supports_in_visit(inputs.inventory, &in_visit) == Presence::Absent
        {
            return ProjectReach::WholeProject;
        }
        let new_slices = if kept.is_empty() {
            Vec::new()
        } else {
            let Some(slices) =
                self.collect_precollected_slices(store, inputs, &kept, &mut build.words)
            else {
                return ProjectReach::WholeProject;
            };
            slices
        };

        for &rel in &in_visit {
            if !build.visit_relations.contains(&rel) {
                build.visit_relations.push(rel);
            }
            let _entry = build.parts.entry(rel).or_insert_with(|| PopulationPart {
                kinds: self.catalog.kinds(rel),
                source: PartSource::InVisit,
                slices: FxHashMap::default(),
            });
        }
        for slice in new_slices {
            let rel = slice.relation;
            let _entry = build.parts.entry(rel).or_insert_with(|| PopulationPart {
                kinds: self.catalog.kinds(rel),
                source: PartSource::Precollected,
                slices: slice.slices,
            });
        }
        ProjectReach::PerFile
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D> BuildPopulation
    for ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync + Clone,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    type Instruments = I;
    type Population = ProjectPopulation<F, I, Sym, P, D>;

    /// Builds the owned per-file [`ProjectPopulation`] for `selected` rule ordinals.
    fn build_project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_, O>,
    ) -> Self::Population
    where
        O: FileProject,
    {
        let start = self
            .instruments
            .enter(CrossFilePoint::ProjectPopulation.into());
        let rule_rels = self.selected_project_relations(programs, selected);
        let mut reach: FxHashMap<RuleOrdinal, ProjectReach> = FxHashMap::default();

        let catalog_snapshot = self.snapshot_catalog();
        if matches!(inputs.root_check, ProjectRoot::Refused(_)) {
            for item in &rule_rels {
                let _prev = reach.insert(item.rule, ProjectReach::WholeProject);
            }
            self.instruments.leave(start, &[]);
            return ProjectPopulation {
                stores: Arc::clone(&self.stores),
                interner: SymbolInterner::new(Arc::clone(&self.symbols), self.dictionaries.clone()),
                reach,
                parts: FxHashMap::default(),
                words: FrozenDictionary::default(),
                visit: None,
                catalog: catalog_snapshot,

                projector: self.projector.clone(),
                instruments: self.instruments.clone(),
            };
        }

        let mut store = self.stores.worker(WorkerShare(Count::from(1_usize)));
        let mut build = PopulationBuild {
            words: self.dictionaries.layer(&FrozenDictionary::default()),
            parts: FxHashMap::default(),
            visit_relations: Vec::new(),
        };
        let mut set_outcomes: Vec<(Vec<Relation>, ProjectReach)> = Vec::new();

        for item in rule_rels {
            let ordinal = item.rule;
            let rels = item.relations;
            if rels.is_empty() {
                let _prev = reach.insert(ordinal, ProjectReach::PerFile);
                continue;
            }
            if let Some((_, cached)) = set_outcomes.iter().find(|(set, _)| set == &rels) {
                let _prev = reach.insert(ordinal, *cached);
                continue;
            }
            let verdict = self.evaluate_relation_set(&mut store, inputs, &rels, &mut build);
            let _prev = reach.insert(ordinal, verdict);
            set_outcomes.push((rels, verdict));
        }

        let visit = if build.visit_relations.is_empty() {
            None
        } else {
            self.probe_visit_context(inputs, &build.visit_relations)
        };
        let frozen_words = self.dictionaries.freeze(build.words);
        let per_file_count = reach
            .values()
            .filter(|&&verdict| verdict == ProjectReach::PerFile)
            .count();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(per_file_count).unwrap_or(u64::MAX)),
            }],
        );

        ProjectPopulation {
            stores: Arc::clone(&self.stores),
            interner: SymbolInterner::new(Arc::clone(&self.symbols), self.dictionaries.clone()),
            reach,
            parts: build.parts,
            words: frozen_words,
            visit,
            catalog: catalog_snapshot,

            projector: self.projector.clone(),
            instruments: self.instruments.clone(),
        }
    }

    /// Returns `Presence::Present` iff `inventory` and `in_visit` are non-empty, at least one
    /// linked language resolves an `in_visit` relation per-file, and every language declaring
    /// `Coverage::Answers` for any `in_visit` relation also resolves that relation per-file.
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence {
        if inventory.is_empty() || in_visit.is_empty() {
            return Presence::Absent;
        }
        let connections = self.language.connections();
        let mut any_per_file = false;
        for &rel in in_visit {
            for conn in connections {
                let engine = conn.project();
                let serves_per_file = engine.per_file_support() == PerFileSupport::Supported
                    && engine.per_file_relations().contains(&rel);
                if serves_per_file {
                    any_per_file = true;
                } else if engine.coverage(rel) == Coverage::Answers {
                    return Presence::Absent;
                } else {
                    // Language does not answer `rel`; skip it.
                }
            }
        }
        if any_per_file {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}

impl<F, I, Sym, P, D: ryo_symbols::intern::interface::InternServicePort> ProjectTables<I>
    for ProjectPopulation<F, I, Sym, P, D>
where
    F: StoreFactory + Send,
    I: Instruments,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync,
{
    fn reads_in_visit(&self) -> NoteRequest {
        if self.visit.is_some() {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        }
    }

    fn witness<W>(
        &self,
        part: Relation,
        path: SourcePath<'_>,
        file: FileId,
        words: &mut Dictionary,
        output: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        let Some(entry) = self.parts.get(&part) else {
            return WitnessAvailability::Unavailable;
        };
        if entry.source == PartSource::InVisit {
            return WitnessAvailability::Unavailable;
        }
        let key = FilePath::from(path.as_ref().to_owned());
        let packed = entry
            .slices
            .get(&key)
            .map(|block| self.stores.packed(block));
        let _rows = self.interner.write_packed_slice(
            packed.as_ref(),
            entry.kinds,
            &self.words,
            file,
            words,
            output,
        );
        WitnessAvailability::Known
    }

    fn file_tables<O, W>(
        &self,
        request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        let FileTablesRequest {
            file,
            path,
            observe,
            notes,
            language,
            wanted,
            words,
            fills,
        } = request;
        let start = self
            .instruments
            .enter(CrossFilePoint::PopulationFileTables.into());
        let mut total_rows = 0_usize;
        let mut visit_indices = Vec::new();
        let mut visit_rels = Vec::new();
        let path_key = FilePath::from(path.as_ref().to_owned());

        for (idx, &rel) in wanted.iter().enumerate() {
            let Some(sink) = fills.get_mut(idx) else {
                continue;
            };
            match self.parts.get(&rel) {
                Some(entry) if entry.source == PartSource::Precollected => {
                    let packed = entry
                        .slices
                        .get(&path_key)
                        .map(|block| self.stores.packed(block));
                    let rows = self.interner.write_packed_slice(
                        packed.as_ref(),
                        entry.kinds,
                        &self.words,
                        file,
                        words,
                        sink,
                    );
                    total_rows = total_rows.saturating_add(usize::from(rows));
                }
                Some(_) => {
                    visit_indices.push(Count::from(idx));
                    visit_rels.push(rel);
                }
                None => {
                    write_empty_fill(self.catalog.kinds(rel), sink);
                }
            }
        }

        let mut result = ProjectFileRead::default();
        if !visit_rels.is_empty()
            && let Some(visit) = &self.visit
        {
            let visit_req = VisitReadRequest {
                file,
                path,
                observe,
                notes,
                language,
                visit_rels: &visit_rels,
                visit_indices: &visit_indices,
            };
            match self.read_visit_tables(visit, &visit_req, words, fills, &mut result) {
                Ok(visit_rows) => {
                    total_rows = total_rows.saturating_add(usize::from(visit_rows));
                }
                Err(err) => {
                    self.instruments.leave(start, &[]);
                    return Err(err);
                }
            }
        }

        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(total_rows).unwrap_or(u64::MAX)),
            }],
        );
        Ok(result)
    }
}
