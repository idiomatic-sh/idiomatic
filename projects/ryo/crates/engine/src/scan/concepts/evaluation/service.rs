// ignore: idiomatic.arch/file-length - Cohesive per-file evaluation service combining EvaluationService, project layout population, named relation reads, carry/frontier flushing, and scoped lazy-fill refusal propagation.

//! Constructed [`EvaluationService`] driving per-file screening, project layout population,
//! rule dispatch, carry/frontier flushing, and scoped lazy-fill refusal propagation.
use super::interface::EvaluationServicePort;
use super::types::{DispatchedRules, EvalFileView, WorkerFile};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    BatchPopulation, CarriedBlock, CarryBatch, CarrySource, CutFrontier, FileTablesRequest,
};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::{FileFactCache, LazyFillState, RelationSlot};
use crate::scan::concepts::file_relations::service as file_relations;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, GroupTableCopy, LanguageWalkSnapshot, NamedEntry,
    NamedReadBuffers, NamedReadContext, NamedReadResult,
};
use crate::scan::concepts::file_visit::types::{
    FileDemand, FrozenScan, GroupKey, GroupWorkerState, ReleaseSchedule, ReleaseTurn,
    ScanScratchCore,
};
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, PartialRead, RuleAnswer, ScanCounters, ScanResult,
};
use crate::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort as _;
use crate::scan::concepts::rule_dispatch::service as rule_dispatch;
use crate::scan::concepts::rule_dispatch::service::RuleDispatchService;
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, PopulatedLayouts, QueuedFrontier, QueuedFrontierKind, RuleDispatchState,
    RuleLoopContext,
};
use crate::scan::concepts::rule_eval::interface::RuleEvalServicePort;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::concepts::upfront_fill::service::UpfrontWords;
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, FileLanguage, FileRead, ManifestRole, ProjectNotes,
    ScanFile, ScanPoint,
};
use crate::screen::concepts::screen_cleanup::interface::ScreenCleanup as _;
use crate::screen::types::Verdict;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Bytes, FileProject, FileRelation, ManifestText, SyntaxCompleteness};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    FileBuffers, FrameColoring, NativeExtent, OpenFileBytes, PrefixPassInput, RelationInput,
};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::{BoundPrograms, InputSource};
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::TextCount;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{FileSummary, Presence};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Resolves the producing language name for `language` from the frozen scan state.
fn resolve_active_language_name<S, L, H>(
    language: FileLanguage,
    core: &ScanScratchCore<'_, S, L, H>,
) -> LanguageName
where
    S: Tables,
{
    match language {
        FileLanguage::Claimed(lang_num) => core
            .shared
            .state()
            .languages
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .map_or_else(
                || LanguageName::from(String::new()),
                |lang| lang.connection.name().clone(),
            ),
        FileLanguage::Unclaimed => LanguageName::from(String::new()),
    }
}

/// Releases already-populated project tables back to their owning group buffers.
fn release_populated_tables<S, L, H>(
    tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) where
    S: Tables,
{
    for (table_key, rel_entries) in tables {
        if let Some(worker_group) = core.groups.get_mut(&table_key.group) {
            for entry in rel_entries {
                worker_group.buffers.writes().release(entry.value);
            }
        }
    }
}

/// Releases every newly materialized (`Owned`) carried table in `group_batches` back to its
/// owning group buffers after `flush_carried_frontiers` has streamed all blocks.
fn release_carried_tables<S, L, H>(
    group_batches: BTreeMap<GroupKey, CarryBatch<S>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) where
    S: Tables,
{
    for (key, batch) in group_batches {
        if let Some(worker_group) = core.groups.get_mut(&key) {
            batch.release_owned(&mut worker_group.buffers);
        }
    }
}

/// Releases named relation tables back to their owning group buffers.
fn release_named_tables<S, L, H>(
    group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) where
    S: Tables,
{
    for (key, named_res) in group_named {
        if let Some(worker_group) = core.groups.get_mut(&key) {
            for entry in named_res.tables {
                worker_group.buffers.writes().release(entry.value);
            }
        }
    }
}

/// Validates and binds all filled project tables for one layout, releasing partial results on error.
fn finish_layout_fillers<S>(
    catalog: &CatalogSnapshot,
    wanted: Vec<Relation>,
    fillers: Vec<S::Filler>,
    buffers: &mut FileBuffers<S>,
) -> Result<Vec<NamedEntry<S::Table>>, FileRefusal>
where
    S: Tables,
{
    let mut tables_list: Vec<NamedEntry<S::Table>> = Vec::with_capacity(wanted.len());
    for (rel, filler) in wanted.into_iter().zip(fillers) {
        let rel_name = catalog
            .name(rel)
            .unwrap_or_else(|| RelationName::from(String::new()));
        match FillWriterServicePort::filled(filler) {
            Ok(validated) => {
                let table = buffers.as_ref().bound(&validated);
                tables_list.push(NamedEntry {
                    relation: rel_name,
                    value: table,
                });
            }
            Err(error) => {
                for entry in tables_list {
                    buffers.writes().release(entry.value);
                }
                return Err(FileRefusal::Fill {
                    relation: rel_name,
                    error,
                });
            }
        }
    }
    Ok(tables_list)
}

/// Populates each live `(group, layout)` pair once per file visit, propagating any `TableError`.
///
/// # Errors
///
/// Returns [`FileRefusal`] when a layout read or table validation fails (which aborts the file).
pub(super) fn populate_project_layouts<S, L, H, P, O, I>(
    file: &ScanFile<'_, P, O>,
    verdicts: &[Verdict],
    initial_refusals: &FxHashMap<Count, FileRefusal>,
    notes: &Bytes,
    core: &mut ScanScratchCore<'_, S, L, H>,
) -> Result<PopulatedLayouts<S::Table>, FileRefusal>
where
    I: Instruments,
    S: Tables,
    P: ProjectTables<I>,
    O: FileProject,
{
    let mut tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>> = BTreeMap::new();
    let mut partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>> = FxHashMap::default();
    let mut visit_projects = 0_usize;

    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        if initial_refusals.contains_key(&Count::from(rule_idx)) {
            continue;
        }
        if verdicts.get(rule_idx).copied() == Some(Verdict::Skip) {
            continue;
        }
        let shared = core.shared.state();
        let Some(spec) = shared.bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let BindingLayout::Selected(layout_idx) = spec.layout else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file.language,
        };
        let table_key = GroupLayoutKey {
            group: key,
            layout: layout_idx,
        };
        if tables.contains_key(&table_key) {
            continue;
        }
        let Some(project_tables) = file.project_tables.get(usize::from(layout_idx)) else {
            continue;
        };
        let Some(worker_group) = core.groups.get_mut(&key) else {
            continue;
        };
        let catalog = &shared.catalog;
        let wanted: Vec<Relation> = catalog
            .all
            .iter()
            .copied()
            .filter(|&rel| catalog.scope_of(rel) == RowScope::Project)
            .collect();
        let mut fillers = Vec::with_capacity(wanted.len());
        for &rel in &wanted {
            let Some(shape) = catalog.shape(rel) else {
                continue;
            };
            let prepared = worker_group.buffers.writes().prepare(shape);
            fillers.push(worker_group.buffers.writes().write_filled(&prepared));
        }
        let read_res = match project_tables.file_tables(FileTablesRequest {
            file: file.file,
            path: file.path,
            observe: file.observe,
            notes,
            language: file.language,
            wanted: &wanted,
            words: &mut worker_group.dictionary,
            fills: &mut fillers,
        }) {
            Ok(res) => res,
            Err(err) => {
                release_populated_tables(tables, core);
                return Err(err);
            }
        };
        visit_projects = visit_projects.saturating_add(usize::from(read_res.visit_projects));
        let _old_partial = partials.insert(table_key, read_res.partial);
        let tables_map =
            match finish_layout_fillers(catalog, wanted, fillers, &mut worker_group.buffers) {
                Ok(map) => map,
                Err(err) => {
                    release_populated_tables(tables, core);
                    return Err(err);
                }
            };
        let _old_tables = tables.insert(table_key, tables_map);
    }

    Ok(PopulatedLayouts {
        tables,
        partials,
        visit_projects: Count::from(visit_projects),
    })
}

/// Streams all staged carried blocks in one `CrossFileSink::carry` per active group, isolating any
/// group carry failure to only that group's frontiers while continuing subsequent groups.
pub(super) fn flush_carried_frontiers<S, L, H, I>(
    file_id: FileId,
    language: FileLanguage,
    group_batches: &BTreeMap<GroupKey, CarryBatch<S>>,
    queued_frontiers: &[QueuedFrontier],
    core: &mut ScanScratchCore<'_, S, L, H>,
    sink: &mut impl CrossFileSink<S, I>,
) where
    I: Instruments,
    S: Tables,
{
    let mut carry_refusals: FxHashMap<GroupKey, FileRefusal> = FxHashMap::default();
    for (key, batch) in group_batches {
        if batch.population() == BatchPopulation::Empty {
            continue;
        }
        if let (Some(group), Some(worker_group)) = (
            core.shared.state().groups.get(key),
            core.groups.get_mut(key),
        ) {
            let tables = batch.as_carry_tables();
            let source = CarrySource {
                paths: core.shared.state().paths,
                symbols: &worker_group.dictionary,
                reserved: &group.reserved_ids,
                absent: group.absent,
                language,
            };
            if let Err(table_err) = sink.carry(source, &mut worker_group.buffers, file_id, tables) {
                let _old = carry_refusals.insert(*key, FileRefusal::Table(table_err));
            }
        }
    }
    for queued in queued_frontiers {
        let group_refusal = queued.group.and_then(|key| carry_refusals.get(&key));
        let part = if let Some(refusal) = group_refusal {
            CutFrontier::Refused(refusal)
        } else {
            match &queued.kind {
                QueuedFrontierKind::Rows { inputs, partial } => {
                    CutFrontier::Rows { inputs, partial }
                }
                QueuedFrontierKind::Empty { partial } => CutFrontier::Empty { partial },
                QueuedFrontierKind::SyntaxRejected => CutFrontier::SyntaxRejected,
                QueuedFrontierKind::Refused(refusal) => CutFrontier::Refused(refusal),
            }
        };
        sink.frontier(file_id, queued.binding, queued.request, part);
    }
}

/// Applies `FileRefusal::IncompleteFill` ONLY to non-certified, non-`SyntaxRejected`,
/// non-`Refused` rules whose group suffered a hard lazy fill failure on a relation the rule reads.
pub(super) fn apply_scoped_lazy_failures<S, H>(
    failed_by_group: &FxHashMap<GroupKey, Vec<Relation>>,
    file_language: FileLanguage,
    rules: &[EnabledRule],
    certified_rules: &FxHashSet<Count>,
    shared: &FrozenScan<'_, H>,
    findings: &mut FileAnswers<S>,
    first_finding_idx: Count,
) where
    S: Tables,
{
    if failed_by_group.is_empty() {
        return;
    }
    for (rule_idx, (enabled, outcome)) in rules
        .iter()
        .zip(
            findings
                .rules
                .iter_mut()
                .skip(usize::from(first_finding_idx)),
        )
        .enumerate()
    {
        if certified_rules.contains(&Count::from(rule_idx))
            || matches!(
                outcome.answer,
                RuleAnswer::SyntaxRejected | RuleAnswer::Refused(_)
            )
        {
            continue;
        }
        let Some(spec) = shared.state().bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file_language,
        };
        let Some(failed_rels) = failed_by_group.get(&key) else {
            continue;
        };
        let Some(group) = shared.state().groups.get(&key) else {
            continue;
        };
        let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
            continue;
        };
        let Ok(reads) = ryo_programs::reads(&group.bound, binding_num) else {
            continue;
        };
        if reads
            .filled
            .iter()
            .any(|filled| failed_rels.contains(&filled.relation))
        {
            outcome.answer = RuleAnswer::Refused(FileRefusal::IncompleteFill);
        }
    }
}

/// Forwards requested per-file project notes and manifest text through `sink`.
fn emit_requested_notes<S, P, O, F, I>(
    file: &ScanFile<'_, P, O>,
    source_bytes: FileBytes<'_>,
    lent: Option<&LentFile<'_, F>>,
    sink: &mut impl CrossFileSink<S, I>,
) where
    S: Tables,
    I: Instruments,
    F: FactAccess,
{
    let ProjectNotes::Wanted { manifest } = file.project else {
        return;
    };
    if let FileLanguage::Claimed(lang_num) = file.language {
        let notes = match lent {
            Some(lent_file) => lent_file.notes.clone(),
            None => Bytes::default(),
        };
        sink.notes(file.file, lang_num, notes);
    }
    let raw_bytes: &[u8] = source_bytes.into();
    if manifest == ManifestRole::Manifest
        && matches!(file.read, FileRead::Available { .. })
        && let Ok(text) = core::str::from_utf8(raw_bytes)
    {
        sink.manifest(file.file, ManifestText::from(text.to_owned()));
    }
}

/// Constructed sub-service owning per-file screening, evaluation, and rule dispatch.
pub(super) struct EvaluationService<Pass, Nodes, Prefix, I, D, Tab, Lookup> {
    /// Resolve and propagate file relations.
    upfront: UpfrontWords<D, Tab, Lookup>,
    /// Two-pass per-file screening collaborator.
    pass: Pass,
    /// Clone of the runner's selected prefix policy. Per-file matches and epochs
    /// live in the shared file buffers used for selection and materialization.
    prefix: Prefix,
    /// Per-rule dispatch child service.
    dispatch: RuleDispatchService<Nodes, I>,
    /// Measuring adapter.
    instruments: I,
}

impl<
    Pass,
    Nodes,
    Prefix,
    I,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
> Debug for EvaluationService<Pass, Nodes, Prefix, I, D, Tab, Lookup>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluationService))
            .finish_non_exhaustive()
    }
}

impl<
    Pass,
    Nodes,
    Prefix: PrefixServicePort,
    I,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
> EvaluationService<Pass, Nodes, Prefix, I, D, Tab, Lookup>
where
    I: Instruments,
{
    /// Reads all surviving language-declared named tables for every active group matching `file.language`.
    fn read_group_named_tables<S, L, H, P, O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        demand: &FileDemand,
        source_bytes: FileBytes<'_>,
        language_name: &LanguageName,
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H>,
    ) -> BTreeMap<GroupKey, NamedReadResult<S::Table>>
    where
        L: Locate,
        S: Tables,
        O: FileProject,
        F: FactAccess,
    {
        let mut group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>> = BTreeMap::new();
        if demand.named.is_empty() && demand.absent_named.is_empty() {
            return group_named;
        }
        let matching_keys: Vec<GroupKey> = core
            .groups
            .keys()
            .copied()
            .filter(|key| key.language == file.language)
            .collect();
        if !demand.named.is_empty()
            && let Some(lent_file) = lent
        {
            let raw_bytes: &[u8] = source_bytes.into();
            let bounds = ExtentBounds {
                home: file.file,
                elements: Count::from(usize::from(FileSummary::from(lent_file.tree).elements)),
                bytes: Count::from(raw_bytes.len()),
            };
            let named_ctx = NamedReadContext {
                language: language_name,
                schemas: &demand.named,
                bounds,
            };
            if let Some(&first_key) = matching_keys.first()
                && let Some(first_group) = core.groups.get_mut(&first_key)
            {
                let mut buffers = NamedReadBuffers {
                    named_words: lent_file.named_words,
                    run_words: &mut first_group.dictionary,
                    reserved: &first_group.reserved,
                    named_cache: &mut first_group.named_word_cache,
                    buffers: &mut first_group.buffers,
                };
                let first_res = self.upfront.catalog.relations.read_named_tables(
                    lent_file.facts,
                    &named_ctx,
                    &mut buffers,
                );
                let _old = group_named.insert(first_key, first_res);

                if let Some(peer_keys) = matching_keys.get(1_usize..)
                    && !peer_keys.is_empty()
                {
                    self.copy_named_results_to_peers(
                        first_key,
                        peer_keys,
                        &demand.named,
                        core,
                        &mut group_named,
                    );
                }
            }
        }
        if !demand.absent_named.is_empty() {
            for &key in &matching_keys {
                if let Some(group) = core.groups.get_mut(&key) {
                    let entry = group_named.entry(key).or_default();
                    for schema in &demand.absent_named {
                        let shape = file_relations::named_shape(schema);
                        let prepared = group.buffers.writes().prepare(&shape);
                        let empty = group
                            .buffers
                            .writes()
                            .write(&prepared, RowCount::from(0_usize))
                            .finish();
                        entry.tables.push(NamedEntry {
                            relation: RelationName::from(<&str>::from(schema.name).to_owned()),
                            value: empty,
                        });
                    }
                }
            }
        }
        group_named
    }

    /// Copies read named tables, errors, and partials from `first_key` into peer groups sharing the same language.
    fn copy_named_results_to_peers<S, L, H>(
        &self,
        first_key: GroupKey,
        peer_keys: &[GroupKey],
        schemas: &[&FileRelation],
        core: &mut ScanScratchCore<'_, S, L, H>,
        group_named: &mut BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) where
        L: Locate,
        S: Tables,
    {
        let src_absent = core
            .shared
            .state()
            .groups
            .get(&first_key)
            .map_or(AbsentWord::Missing, |group| group.absent);
        let shapes: FxHashMap<RelationName, Shape> = schemas
            .iter()
            .map(|schema| {
                (
                    RelationName::from(<&str>::from(schema.name).to_owned()),
                    file_relations::named_shape(schema),
                )
            })
            .collect();
        for &peer_key in peer_keys {
            let Some(mut peer_group) = core.groups.remove(&peer_key) else {
                continue;
            };
            if let (Some(src_group), Some(src_res)) =
                (core.groups.get(&first_key), group_named.get(&first_key))
            {
                let dst_absent = core
                    .shared
                    .state()
                    .groups
                    .get(&peer_key)
                    .map_or(AbsentWord::Missing, |group| group.absent);
                let mut copied = NamedReadResult {
                    tables: Vec::with_capacity(src_res.tables.len()),
                    errors: src_res
                        .errors
                        .iter()
                        .map(|entry| NamedEntry {
                            relation: entry.relation.clone(),
                            value: entry.value.clone(),
                        })
                        .collect(),
                    partials: src_res
                        .partials
                        .iter()
                        .map(|entry| NamedEntry {
                            relation: entry.relation.clone(),
                            value: entry.value.clone(),
                        })
                        .collect(),
                };
                for entry in &src_res.tables {
                    if let Some(shape) = shapes.get(&entry.relation) {
                        let copy = GroupTableCopy {
                            reader_store: &core.reader_store,
                            src_table: &entry.value,
                            shape,
                            src_dict: &src_group.dictionary,
                            src_absent,
                            dst_absent,
                        };
                        let table = self.upfront.catalog.relations.copy_table_across_groups(
                            &copy,
                            &mut peer_group.buffers,
                            &mut peer_group.dictionary,
                        );
                        copied.tables.push(NamedEntry {
                            relation: entry.relation.clone(),
                            value: table,
                        });
                    }
                }
                let _old_peer = group_named.insert(peer_key, copied);
            }
            let _restored = core.groups.insert(peer_key, peer_group);
        }
    }

    /// Releases all per-file tables, resets word translation caches and operator buffers, and
    /// accumulates remaining step/node counters. Returns any hard lazy fill failures per group.
    fn reset_group_file_state<S, L, H>(
        &self,
        core: &mut ScanScratchCore<'_, S, L, H>,
        counters: &mut ScanCounters,
    ) -> FxHashMap<GroupKey, Vec<Relation>>
    where
        L: Locate,
        S: Tables,
    {
        let mut failed_by_group: FxHashMap<GroupKey, Vec<Relation>> = FxHashMap::default();
        for (&key, worker_group) in &mut core.groups {
            if worker_group.fact_cache.lazy_state() == LazyFillState::Failed {
                let failed = worker_group.fact_cache.lazy_failed_snapshot();
                if !failed.is_empty() {
                    let _old = failed_by_group.insert(key, failed);
                }
            }
            rule_dispatch::flush_buffer_counts(&worker_group.buffers, counters);
            worker_group
                .fact_cache
                .release_all(&mut worker_group.buffers);
            let base_count = TextCount::from(worker_group.dictionary.as_ref());
            if worker_group.lines_interned == Presence::Present
                || TextCount::from(&worker_group.dictionary) > base_count
            {
                self.upfront
                    .catalog
                    .relations
                    .dictionaries
                    .clear(&mut worker_group.dictionary);
                worker_group.file_word_cache.clear_all();
                worker_group.named_word_cache.clear_all();
                worker_group
                    .screen_scratch
                    .clear_ephemeral_words(base_count);
                worker_group.lines_interned = Presence::Absent;
            } else {
                worker_group.file_word_cache.clear_file();
                worker_group.named_word_cache.clear_file();
            }
            worker_group.screen_scratch.end_file_and_shrink();
            ryo_operators::run::service::ended(&mut worker_group.buffers);
        }
        core.position_words.clear();
        if core.position_words.capacity() > crate::scan::constants::SOFT_CAP_POSITION_WORDS {
            core.position_words
                .shrink_to(crate::scan::constants::SOFT_CAP_POSITION_WORDS);
        }
        if let Cow::Owned(words) = &mut core.file_field_words.0 {
            words.clear();
            if words.capacity() > crate::scan::constants::SOFT_CAP_FILE_FIELD_WORDS {
                words.shrink_to(crate::scan::constants::SOFT_CAP_FILE_FIELD_WORDS);
            }
        }
        failed_by_group
    }
    /// Constructs an [`EvaluationService`] owning `pass`, `nodes`, and `instruments`.
    #[must_use = "Store EvaluationService inside FileLendService."]
    pub(super) fn new(
        pass: Pass,
        nodes: Nodes,
        prefix: Prefix,
        dictionaries: D,
        table: Tab,
        lookup: Lookup,
        instruments: I,
    ) -> Self {
        let dispatch = RuleDispatchService::new(nodes, instruments.clone());
        Self {
            pass,
            prefix,
            upfront: UpfrontWords::new(dictionaries, table, lookup),
            dispatch,
            instruments,
        }
    }

    /// Executes the fused single-pass syntax prefix pass once per prepared group on whole-parse files.
    fn run_group_prefix_passes<S, H, P, O, F>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
        lent: Option<&LentFile<'_, F>>,
        state: &mut RuleDispatchState<'_, '_, S, H>,
    ) where
        S: Tables,
        F: FactAccess,
        Nodes: RuleEvalServicePort<S, I>,
    {
        if loop_ctx.syntax_rejected == Presence::Present {
            return;
        }
        let Some(lent_file) = lent else {
            return;
        };
        let prefix = &self.prefix;
        let shared = state.shared.state();
        let mut any_matchers = Presence::Absent;
        for (key, worker_group) in state.groups.iter_mut() {
            if key.language != loop_ctx.file.language {
                continue;
            }
            if let Some(group) = shared.groups.get(key)
                && prefix.has_matchers(ryo_programs::bound_plan(&group.bound)) == Presence::Present
            {
                prefix.begin_active_selection(&mut worker_group.buffers);
                any_matchers = Presence::Present;
            }
        }
        if any_matchers == Presence::Absent {
            return;
        }
        self.activate_surviving_prefix_roots(loop_ctx, state);
        for (key, worker_group) in state.groups.iter_mut() {
            if key.language != loop_ctx.file.language {
                continue;
            }
            let Some(group) = shared.groups.get(key) else {
                continue;
            };
            let plan = ryo_programs::bound_plan(&group.bound);
            if prefix.has_matchers(plan) == Presence::Absent {
                continue;
            }
            let fact_cache = &worker_group.fact_cache;
            prefix.execute_active_pass(
                plan,
                &PrefixPassInput {
                    tree: lent_file.tree,
                    source: OpenFileBytes::from(<&[u8]>::from(loop_ctx.source_bytes)),
                    kind_words: group.kind_words.as_slice(),
                    field_words: group.fixed_field_words.as_slice(),
                    text_kinds: &group.text_kinds,
                },
                |rel| {
                    resolve_prefix_native_extent(
                        &group.bound,
                        &group.walk,
                        &shared.catalog,
                        fact_cache,
                        rel,
                    )
                },
                &mut worker_group.buffers,
            );
        }
    }

    /// Activates syntax prefix roots for every non-skipped, partial-free rule on the open file.
    fn activate_surviving_prefix_roots<S, H, P, O>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
        state: &mut RuleDispatchState<'_, '_, S, H>,
    ) where
        S: Tables,
        Nodes: RuleEvalServicePort<S, I>,
    {
        let prefix = &self.prefix;
        let shared = state.shared.state();
        for (rule_idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
            if loop_ctx
                .initial_refusals
                .contains_key(&Count::from(rule_idx))
            {
                continue;
            }
            let verdict = loop_ctx
                .verdicts
                .get(rule_idx)
                .copied()
                .unwrap_or(Verdict::Run);
            if verdict == Verdict::Skip {
                continue;
            }
            let Some(spec) = shared.bindings.get(usize::from(enabled.binding.0)) else {
                continue;
            };
            let key = GroupKey {
                load: spec.load,
                language: loop_ctx.file.language,
            };
            let has_layout_partials = matches!(spec.layout, BindingLayout::Selected(layout_idx)
            if loop_ctx
                .populated
                .partials
                .get(&GroupLayoutKey {
                    group: key,
                    layout: layout_idx,
                })
                .is_some_and(|list| !list.is_empty()));
            let has_named_partials = loop_ctx
                .group_named
                .get(&key)
                .is_some_and(|res| !res.partials.is_empty());
            if has_layout_partials || has_named_partials || verdict == Verdict::DeferredEmpty {
                continue;
            }
            let (Some(group), Some(worker_group)) =
                (shared.groups.get(&key), state.groups.get_mut(&key))
            else {
                continue;
            };
            let plan = ryo_programs::bound_plan(&group.bound);
            if prefix.has_matchers(plan) == Presence::Absent {
                continue;
            }
            let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
                continue;
            };
            match ryo_programs::bound_cut(&group.bound, binding_num) {
                RuleCut::FileLocal => {
                    if verdict == Verdict::ExactCandidate
                        && spec.layout == BindingLayout::NoneNeeded
                    {
                        continue;
                    }
                    let root = ryo_programs::bound_emit(&group.bound, binding_num).node;
                    prefix.activate_root(&mut worker_group.buffers, plan, root);
                }
                RuleCut::Split(cut) => {
                    for crossing in &cut.crossing {
                        let root = ryo_programs::node(&group.bound, binding_num, crossing.step);
                        prefix.activate_root(&mut worker_group.buffers, plan, root);
                    }
                }
                RuleCut::ProjectOnly => {}
            }
        }
    }

    /// Runs the post-screening evaluation phase over all enabled bindings of the open file.
    fn run_evaluation_phase<S, L, H, P, O, F>(
        &self,
        view: &EvalFileView<'_, P, O>,
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H>,
        findings: &mut FileAnswers<S>,
        sink: &mut impl CrossFileSink<S, I>,
        counters: &mut ScanCounters,
    ) -> Result<(), ScanError>
    where
        L: Locate,
        S: Tables,
        P: ProjectTables<I>,
        O: FileProject,
        Nodes: RuleEvalServicePort<S, I>,
        F: FactAccess,
    {
        let syntax_rejected = if lent
            .as_ref()
            .is_some_and(|lf| lf.completeness.syntax == SyntaxCompleteness::Incomplete)
        {
            Presence::Present
        } else {
            Presence::Absent
        };
        let language_name = resolve_active_language_name(view.file.language, core);
        let initial_refusal_map: FxHashMap<Count, FileRefusal> = view
            .demand
            .initial_refusals
            .iter()
            .map(|item| (item.rule_index, item.refusal.clone()))
            .collect();
        let proj_start = self.instruments.enter(ScanPoint::ScanProjectTables.into());
        let default_notes = Bytes::default();
        let notes_ref = lent.as_ref().map_or(&default_notes, |lf| lf.notes);
        let populated = match populate_project_layouts(
            view.file,
            view.verdicts,
            &initial_refusal_map,
            notes_ref,
            core,
        ) {
            Ok(res) => res,
            Err(refusal) => {
                self.instruments.leave(proj_start, &[]);
                let _failed = self.reset_group_file_state(core, counters);
                return Err(ScanError::ProjectTables(refusal));
            }
        };
        counters.visit_projects = populated.visit_projects;
        self.instruments.leave(proj_start, &[]);

        let next_start = self.instruments.enter(ScanPoint::ScanNextFile.into());
        core.locator.next_file();
        self.instruments.leave(next_start, &[]);

        let named_start = self.instruments.enter(ScanPoint::ScanNamed.into());
        let group_named = self.read_group_named_tables(
            view.file,
            view.demand,
            view.source_bytes,
            &language_name,
            lent,
            core,
        );
        self.instruments.leave(named_start, &[]);

        let first_finding_idx = Count::from(findings.rules.len());
        let loop_ctx = RuleLoopContext {
            file: view.file,
            source_bytes: view.source_bytes,
            syntax_rejected,
            language_name: &language_name,
            initial_refusals: &initial_refusal_map,
            verdicts: view.verdicts,
            populated: &populated,
            group_named: &group_named,
        };
        let dispatched = self.dispatch_enabled_rules(&loop_ctx, lent, core, findings, counters);
        flush_carried_frontiers(
            view.file.file,
            view.file.language,
            &dispatched.group_batches,
            &dispatched.queued_frontiers,
            core,
            sink,
        );
        release_carried_tables(dispatched.group_batches, core);
        release_populated_tables(populated.tables, core);
        release_named_tables(group_named, core);
        let failed_by_group = self.reset_group_file_state(core, counters);
        apply_scoped_lazy_failures(
            &failed_by_group,
            view.file.language,
            view.file.rules.rules,
            &dispatched.certified_rules,
            core.shared,
            findings,
            first_finding_idx,
        );
        Ok(())
    }

    /// Evaluates every enabled rule for the open file, returning staged carry batches, frontiers,
    /// and the set of screen-certified rule ordinals.
    fn dispatch_enabled_rules<S, L, H, P, O, F>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H>,
        findings: &mut FileAnswers<S>,
        counters: &mut ScanCounters,
    ) -> DispatchedRules<S>
    where
        L: Locate,
        S: Tables,
        Nodes: RuleEvalServicePort<S, I>,
        F: FactAccess,
    {
        let (mut group_batches, mut queued_frontiers, mut certified_rules) =
            (BTreeMap::new(), Vec::new(), FxHashSet::default());
        let mut next_block = CarriedBlock::from(0_u32);
        let locator = &mut core.locator;
        let mut state = RuleDispatchState {
            shared: core.shared,
            groups: &mut core.groups,
            empty_tree: &core.empty_tree,
            reader_store: &core.reader_store,
            group_host_tables: &core.group_host_tables,
            empty_hosts: &core.empty_hosts,
            group_batches: &mut group_batches,
            next_block: &mut next_block,
            queued_frontiers: &mut queued_frontiers,
            findings,
            counters,
        };
        let multi_load = state
            .groups
            .keys()
            .filter(|key| key.language == loop_ctx.file.language)
            .count()
            > 1_usize;
        let canonical_order = is_canonical_binding_order(
            loop_ctx.file.rules.rules,
            loop_ctx.file.language,
            state.shared,
        );
        apply_group_coloring(
            state.groups,
            state.shared,
            loop_ctx.file.language,
            canonical_order,
        );
        self.run_group_prefix_passes(loop_ctx, lent.as_ref(), &mut state);
        let mut next_unreleased: Vec<GroupTurnCursor> = Vec::new();
        let mut locate = |span, source: FileBytes<'_>| locator.place_span(span, source);
        for (rule_idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
            if multi_load
                && let Some(spec) = state
                    .shared
                    .state()
                    .bindings
                    .get(usize::from(enabled.binding.0))
            {
                let key = GroupKey {
                    load: spec.load,
                    language: loop_ctx.file.language,
                };
                self.upfront.sync_group_fact_cache(
                    key,
                    state.shared,
                    state.reader_store,
                    state.groups,
                );
            }
            let is_skipped = loop_ctx.verdicts.get(rule_idx).copied() == Some(Verdict::Skip);
            if canonical_order == BindingOrder::Canonical && !is_skipped {
                advance_group_release(
                    state.shared,
                    state.groups,
                    loop_ctx.file.language,
                    enabled.binding,
                    ReleasePhase::BeforeBinding,
                    &mut next_unreleased,
                );
            }
            let before_certified = state.counters.certified;
            crate::scan::concepts::rule_dispatch::factory::new(
                &self.dispatch,
                loop_ctx,
                lent,
                &mut state,
                &mut locate,
            )
            .evaluate_enabled_rule(Count::from(rule_idx), enabled);
            if state.counters.certified != before_certified {
                let _inserted = certified_rules.insert(Count::from(rule_idx));
            }
            if canonical_order == BindingOrder::Canonical && !is_skipped {
                advance_group_release(
                    state.shared,
                    state.groups,
                    loop_ctx.file.language,
                    enabled.binding,
                    ReleasePhase::AfterBinding,
                    &mut next_unreleased,
                );
            }
        }
        DispatchedRules {
            group_batches,
            queued_frontiers,
            certified_rules,
        }
    }
}

/// Which boundary of a canonical binding's execution is releasing expired frame slots.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReleasePhase {
    /// Before evaluating the binding, release slots expired by skipped predecessor bindings.
    BeforeBinding,
    /// After evaluating the binding, release slots whose last turn is this binding.
    AfterBinding,
}

/// Configures the active frame slot coloring on every prepared group matching `language`.
fn apply_group_coloring<S, H>(
    groups: &mut BTreeMap<GroupKey, GroupWorkerState<S>>,
    shared: &FrozenScan<'_, H>,
    language: FileLanguage,
    canonical_order: BindingOrder,
) where
    S: Tables,
{
    for (key, worker_group) in groups.iter_mut() {
        if key.language != language {
            continue;
        }
        let coloring = if canonical_order == BindingOrder::Canonical
            && let Some(group) = shared.state().groups.get(key)
        {
            group.release_schedule.coloring.clone()
        } else {
            FrameColoring::Identity
        };
        ryo_operators::run::service::set_coloring(&mut worker_group.buffers, coloring);
    }
}

/// Releases expired frame slots for `binding`'s prepared group at `phase`.
fn advance_group_release<S, H>(
    shared: &FrozenScan<'_, H>,
    groups: &mut BTreeMap<GroupKey, GroupWorkerState<S>>,
    language: FileLanguage,
    binding: BindingPlace,
    phase: ReleasePhase,
    next_unreleased: &mut Vec<GroupTurnCursor>,
) where
    S: Tables,
{
    let Some(spec) = shared.state().bindings.get(usize::from(binding.0)) else {
        return;
    };
    let key = GroupKey {
        load: spec.load,
        language,
    };
    let (Some(group), Some(worker_group)) = (shared.state().groups.get(&key), groups.get_mut(&key))
    else {
        return;
    };
    let Some(&binding_num) = group.place_to_binding.get(&binding) else {
        return;
    };
    let ordinal = usize::from(binding_num.0);
    let target = match phase {
        ReleasePhase::BeforeBinding => {
            let Some(prev) = ordinal.checked_sub(1_usize) else {
                return;
            };
            prev
        }
        ReleasePhase::AfterBinding => ordinal,
    };
    release_turns_through(
        &group.release_schedule,
        &mut worker_group.buffers,
        key,
        ReleaseTurn(target),
        next_unreleased,
    );
}

/// Whether enabled rules visit each prepared group's bindings in strictly ascending order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BindingOrder {
    /// Every group's bindings appear in strictly ascending dense order.
    Canonical,
    /// At least one group's bindings repeat or appear out of dense order.
    NonCanonical,
}

/// Per-group dense release-turn cursor.
#[derive(Clone, Copy)]
struct GroupTurnCursor {
    /// Target group tracked by this cursor.
    group: GroupKey,
    /// Next unreleased or last observed turn for `group`.
    turn: ReleaseTurn,
}

/// Checks whether `rules` visits each prepared group's dense `BindingNumber`s in strictly ascending order.
fn is_canonical_binding_order<H>(
    rules: &[EnabledRule],
    language: FileLanguage,
    shared: &FrozenScan<'_, H>,
) -> BindingOrder {
    let mut last_by_group: Vec<GroupTurnCursor> = Vec::new();
    for enabled in rules {
        let Some(spec) = shared.state().bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language,
        };
        let Some(group) = shared.state().groups.get(&key) else {
            continue;
        };
        let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
            continue;
        };
        let turn = ReleaseTurn(usize::from(binding_num.0));
        if let Some(entry) = last_by_group.iter_mut().find(|cursor| cursor.group == key) {
            if turn <= entry.turn {
                return BindingOrder::NonCanonical;
            }
            entry.turn = turn;
        } else {
            last_by_group.push(GroupTurnCursor { group: key, turn });
        }
    }
    BindingOrder::Canonical
}

/// Releases all materialized per-file plan nodes scheduled up through `turn` for `key`.
fn release_turns_through<S>(
    schedule: &ReleaseSchedule,
    buffers: &mut FileBuffers<S>,
    key: GroupKey,
    turn: ReleaseTurn,
    next_unreleased: &mut Vec<GroupTurnCursor>,
) where
    S: Tables,
{
    if schedule.offsets.is_empty() {
        return;
    }
    let start_turn = if let Some(entry) = next_unreleased
        .iter_mut()
        .find(|cursor| cursor.group == key)
    {
        let prev = entry.turn.0;
        if turn.0 < prev {
            return;
        }
        entry.turn = ReleaseTurn(turn.0 + 1_usize);
        prev
    } else {
        next_unreleased.push(GroupTurnCursor {
            group: key,
            turn: ReleaseTurn(turn.0 + 1_usize),
        });
        0_usize
    };
    let Some(&lo) = schedule.offsets.get(start_turn) else {
        return;
    };
    let Some(&hi) = schedule.offsets.get(turn.0 + 1_usize) else {
        return;
    };
    if lo < hi
        && let Some(slice) = schedule.nodes.get(lo.0..hi.0)
    {
        ryo_operators::run::service::release_frame_nodes(buffers, slice);
    }
}

/// Resolves the active [`NativeExtent`] for `relation` using the same contract as `FileInputs::native_extent`.
fn resolve_prefix_native_extent<S>(
    bound: &BoundPrograms,
    walk: &LanguageWalkSnapshot,
    catalog: &CatalogSnapshot,
    cache: &FileFactCache<S>,
    relation: RelationInput,
) -> NativeExtent
where
    S: Tables,
{
    let resolve_tree_extent = |rel: Relation| match catalog.tree_reading(rel) {
        TreeReading::Nodes | TreeReading::Edges | TreeReading::Places | TreeReading::TokenLinks => {
            match catalog.fact_form(rel) {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match catalog.effective_extent(rel, expansions) {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            }
        }
        TreeReading::Filled => NativeExtent::Filled,
    };
    match ryo_programs::input(bound, relation) {
        InputSource::Absent => match walk.input_relations.get(&relation).copied() {
            Some(rel) => resolve_tree_extent(rel),
            None => {
                if walk.expansions_included.iter().any(|&rel| {
                    matches!(catalog.fact_form(rel), Some(FactForm::NodeTable(_)))
                        && catalog.effective_extent(rel, Expansions::Included)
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
            let ordinal = catalog.number_of(rel);
            if matches!(
                cache.slot(ordinal).and_then(std::cell::OnceCell::get),
                Some(RelationSlot::Table(_))
            ) {
                return NativeExtent::Filled;
            }
            resolve_tree_extent(rel)
        }
    }
}

impl<S, Pass, Nodes, Prefix, I, D, Tab, Lookup> EvaluationServicePort<S, I>
    for EvaluationService<Pass, Nodes, Prefix, I, D, Tab, Lookup>
where
    S: Tables,
    Pass: ScreeningPassServicePort<I>,
    Prefix: PrefixServicePort,
    Nodes: RuleEvalServicePort<S, I> + Send + Sync,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    fn evaluate_file_body<L, H, P, O, F>(
        &self,
        worker: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
        mut lent: Option<LentFile<'_, F>>,
    ) -> ScanResult
    where
        L: Locate,
        P: ProjectTables<I>,
        O: FileProject,
        F: FactAccess,
    {
        let WorkerFile {
            file,
            demand,
            scratch,
            findings,
            sink,
        } = worker;
        let file = &file;
        let mut counters = ScanCounters::default();
        if lent.is_some() {
            counters.files_lent = Count::from(1_usize);
        }
        let source_bytes = match file.read {
            FileRead::Available { bytes, .. } => bytes,
            FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
        };
        emit_requested_notes(file, source_bytes, lent.as_ref(), sink);

        let screened = {
            let file_lend = match &mut lent {
                Some(lent_file) => FileLend::Lent(lent_file.as_walk()),
                None => FileLend::NotLent,
            };
            self.pass.pass(file, file_lend, scratch)
        };
        let Some(core) = scratch.core_mut() else {
            return ScanResult {
                counters,
                status: Ok(()),
            };
        };
        counters.distinct_pairs = core.last_distinct_pairs;
        counters.literal_positions = core.last_literal_positions;

        let eval_start = self.instruments.enter(ScanPoint::ScanEvaluation.into());
        let verdicts: Vec<Verdict> = screened.as_ref().iter().map(|rule| rule.verdict).collect();
        let view = EvalFileView {
            file,
            demand,
            source_bytes,
            verdicts: &verdicts,
        };
        let status =
            self.run_evaluation_phase(&view, &mut lent, core, findings, sink, &mut counters);
        self.instruments.leave(eval_start, &[]);
        ScanResult { counters, status }
    }
}
