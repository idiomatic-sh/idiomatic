// ignore: idiomatic.arch/file-length - Cohesive per-file evaluation service combining EvaluationService, project layout population, named relation reads, carry/frontier flushing, and scoped lazy-fill refusal propagation.

//! Constructed [`EvaluationService`] driving per-file screening, project layout population,
//! rule dispatch, carry/frontier flushing, and scoped lazy-fill refusal propagation.
use super::interface::{EvaluationServicePort, EvaluationSessionServicePort};
use super::types::{DispatchedRules, EvalFileView};
use crate::project_tables::interface::{FileTablesServicePort, ProjectTablesServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::scan::concepts::catalog_snapshot::types::CapturedExtent;
use crate::scan::concepts::catalog_snapshot::types::CapturedName;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::crossing_origins::types::BatchPopulation;
use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::FailedRelations;
use crate::scan::concepts::file_inputs::types::{FileFactCache, LazyFillState, RelationSlot};
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, GroupCopyServicePort as _, NamedReadServicePort as _,
};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, GroupTableCopy, LanguageWalkSnapshot, NamedEntry,
    NamedReadBuffers, NamedReadContext, NamedReadResult,
};
use crate::scan::concepts::file_visit::types::{
    FileDemand, FrozenScan, GroupKey, GroupWorkerState, ReleaseSchedule, ReleaseTurn, ScanScratch,
    ScanScratchCore,
};
use crate::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort as _;
use crate::scan::concepts::rule_dispatch::service as rule_dispatch;
use crate::scan::concepts::rule_dispatch::service::RuleDispatchService;
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, PopulatedLayouts, QueuedFrontier, QueuedFrontierKind, RuleDispatchState,
    RuleLoopContext,
};
use crate::scan::concepts::rule_eval::interface::NodeFactoryServicePort;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::concepts::screening_pass::interface::ScreenedFileServicePort as _;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::concepts::upfront_fill::interface::{
    GroupSyncServicePort as _, UpfrontFillServicePort,
};
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::interface::CarryWriterServicePort;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::AbsentWord;
use crate::scan::types::BindingPlace;
use crate::scan::types::CarriedBlock;
use crate::scan::types::CarrySource;
use crate::scan::types::CutFrontier;
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::RuleAnswer;
use crate::scan::types::ScanCounters;
use crate::scan::types::ScanResult;
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, FileLanguage, FileRead, ManifestRole, ProjectNotes,
    ScanFile, ScanPoint,
};
use crate::screen::interface::ScreenCleanupServicePort as _;
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::Verdict;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::types::FileRelation;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::prefix::interface::PrefixSelectionServicePort as _;
use ryo_operators::prefix::interface::PrefixServicePort as _;
use ryo_operators::prefix_pass::interface::PrefixPassServicePort as _;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::FrameColoring;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::PrefixPassInput;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::InputSource;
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
fn resolve_active_language_name<S, L, H, Exec: RunServicePort<S>>(
    language: FileLanguage,
    core: &ScanScratchCore<'_, S, L, H, Exec>,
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
                |lang| lang.vocabulary.name.clone(),
            ),
        FileLanguage::Unclaimed => LanguageName::from(String::new()),
    }
}

/// Releases already-populated project tables back to their owning group buffers.
fn release_populated_tables<S, L, H, Exec: RunServicePort<S>>(
    tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>>,
    core: &mut ScanScratchCore<'_, S, L, H, Exec>,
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
fn release_carried_tables<S, L, H, Exec: RunServicePort<S>>(
    group_batches: BTreeMap<GroupKey, CarryBatch<S>>,
    core: &mut ScanScratchCore<'_, S, L, H, Exec>,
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
fn release_named_tables<S, L, H, Exec: RunServicePort<S>>(
    group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    core: &mut ScanScratchCore<'_, S, L, H, Exec>,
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
fn finish_layout_fillers<S, Exec: RunServicePort<S>>(
    catalog: &CatalogSnapshot,
    wanted: Vec<Relation>,
    fillers: Vec<S::Filler>,
    buffers: &mut Exec,
) -> Result<Vec<NamedEntry<S::Table>>, FileRefusal>
where
    S: Tables,
{
    let mut tables_list: Vec<NamedEntry<S::Table>> = Vec::with_capacity(wanted.len());
    for (rel, filler) in wanted.into_iter().zip(fillers) {
        let rel_name = CapturedName::from((catalog, rel))
            .0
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
pub(crate) fn populate_project_layouts<S, L, H, P, O, I, Exec: RunServicePort<S>>(
    project: (&[P], &O),
    file: &ScanFile<'_>,
    verdicts: &[Verdict],
    initial_refusals: &FxHashMap<Count, FileRefusal>,
    notes: &Bytes,
    core: &mut ScanScratchCore<'_, S, L, H, Exec>,
) -> Result<PopulatedLayouts<S::Table>, FileRefusal>
where
    I: Instruments,
    S: Tables,
    P: ProjectTablesServicePort<I>,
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
        let Some(project_tables) = project.0.get(usize::from(layout_idx)) else {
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
            .filter(|&rel| CatalogView::from((catalog, rel)).scope == RowScope::Project)
            .collect();
        let mut fillers = Vec::with_capacity(wanted.len());
        for &rel in &wanted {
            let Some(shape) = CatalogView::from((catalog, rel)).shape else {
                continue;
            };
            let prepared = worker_group.buffers.writes().prepare(shape);
            fillers.push(worker_group.buffers.writes().write_filled(&prepared));
        }
        let read_res = match FileTablesServicePort::file_tables(
            P::File::from((project_tables, (project.1, &mut fillers[..]))),
            FileTablesRequest {
                file: file.file,
                path: file.path,
                notes,
                language: file.language,
                wanted: &wanted,
                words: &mut worker_group.dictionary,
            },
        ) {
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

/// Streams all staged carried blocks in one `CrossFileSinkServicePort::carry` per active group, isolating any
/// group carry failure to only that group's frontiers while continuing subsequent groups.
pub(crate) fn flush_carried_frontiers<
    S,
    L,
    H,
    I,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
>(
    file_id: FileId,
    language: FileLanguage,
    group_batches: &BTreeMap<GroupKey, CarryBatch<S>>,
    queued_frontiers: &[QueuedFrontier],
    core: &mut ScanScratchCore<'_, S, L, H, Exec>,
    sink: &mut X,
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
            if let Err(table_err) = CarryWriterServicePort::carry(
                X::Writer::from((&mut *sink, worker_group.buffers.writes())),
                source,
                file_id,
                tables,
            ) {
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
        CrossFileSinkServicePort::frontier(sink, file_id, queued.binding, queued.request, part);
    }
}

/// Applies `FileRefusal::IncompleteFill` ONLY to non-certified, non-`SyntaxRejected`,
/// non-`Refused` rules whose group suffered a hard lazy fill failure on a relation the rule reads.
pub(crate) fn apply_scoped_lazy_failures<S, H>(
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
        let Ok(reads) =
            ryo_programs::bind::types::BoundReadsView::from((&group.bound, binding_num)).0
        else {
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
fn emit_requested_notes<S, F, I>(
    file: &ScanFile<'_>,
    source_bytes: FileBytes<'_>,
    lent: Option<&LentFile<'_, F>>,
    sink: &mut impl CrossFileSinkServicePort<S, I>,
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
        CrossFileSinkServicePort::notes(sink, file.file, lang_num, notes);
    }
    let raw_bytes: &[u8] = source_bytes.into();
    if manifest == ManifestRole::Manifest
        && matches!(file.read, FileRead::Available { .. })
        && let Ok(text) = core::str::from_utf8(raw_bytes)
    {
        CrossFileSinkServicePort::manifest(sink, file.file, ManifestText::from(text.to_owned()));
    }
}

/// Constructed sub-service owning per-file screening, evaluation, and rule dispatch.
pub(crate) struct EvaluationService<Pass, Nodes, I, U> {
    /// Resolve and propagate file relations.
    upfront: U,
    /// Two-pass per-file screening collaborator.
    pass: Pass,
    /// Per-rule dispatch child service.
    dispatch: RuleDispatchService<Nodes, I>,
    /// Measuring adapter.
    instruments: I,
}

impl<Pass, Nodes, I, U: UpfrontFillServicePort> Debug for EvaluationService<Pass, Nodes, I, U> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluationService))
            .finish_non_exhaustive()
    }
}

impl<Pass, Nodes, I, U: UpfrontFillServicePort> EvaluationService<Pass, Nodes, I, U>
where
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
{
    /// Reads all surviving language-declared named tables for every active group matching `file.language`.
    fn read_group_named_tables<S, L, H, F, Exec: RunServicePort<S>>(
        &self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        source_bytes: FileBytes<'_>,
        language_name: &LanguageName,
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H, Exec>,
    ) -> BTreeMap<GroupKey, NamedReadResult<S::Table>>
    where
        L: Locate,
        S: Tables,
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
                };
                let first_res = <<U::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Named::from((
                    self.upfront.words().relations(), &mut first_group.buffers.writes(), &mut *lent_file.facts,
                )).read_named_tables(&named_ctx,&mut buffers);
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
                        let shape = self.upfront.words().relations().named_shape(schema);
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
    fn copy_named_results_to_peers<S, L, H, Exec: RunServicePort<S>>(
        &self,
        first_key: GroupKey,
        peer_keys: &[GroupKey],
        schemas: &[&FileRelation],
        core: &mut ScanScratchCore<'_, S, L, H, Exec>,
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
                    self.upfront.words().relations().named_shape(schema),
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
                            src_table: &entry.value,
                            shape,
                            src_dict: &src_group.dictionary,
                            src_absent,
                            dst_absent,
                        };
                        let table = <<U::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Copy::from((
                            self.upfront.words().relations(),&mut peer_group.buffers.writes(),&core.reader_store,
                        )).copy_table_across_groups(&copy,&mut peer_group.dictionary);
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
    fn reset_group_file_state<S, L, H, Exec: RunServicePort<S>>(
        &self,
        core: &mut ScanScratchCore<'_, S, L, H, Exec>,
        counters: &mut ScanCounters,
    ) -> FxHashMap<GroupKey, Vec<Relation>>
    where
        L: Locate,
        S: Tables,
    {
        let mut failed_by_group: FxHashMap<GroupKey, Vec<Relation>> = FxHashMap::default();
        for (&key, worker_group) in &mut core.groups {
            if LazyFillState::from(&worker_group.fact_cache) == LazyFillState::Failed {
                let failed = FailedRelations::from(&worker_group.fact_cache).0;
                if !failed.is_empty() {
                    let _old = failed_by_group.insert(key, failed);
                }
            }
            rule_dispatch::flush_buffer_counts(&worker_group.buffers, counters);
            let words = self.upfront.words();
            let relations = words.relations();
            <U::Words as FileInputsServicePort>::Reset::from((
                words,
                &mut worker_group.buffers.writes(),
            ))
            .release_all(&mut worker_group.fact_cache);
            let mut cleanup = <Pass::Screen as ScreenServicePort>::Cleanup::from((
                self.pass.screen(),
                &mut worker_group.screen_scratch,
            ));
            let base_count = TextCount::from(worker_group.dictionary.as_ref());
            if worker_group.lines_interned == Presence::Present
                || TextCount::from(&worker_group.dictionary) > base_count
            {
                relations.dictionaries().clear(&mut worker_group.dictionary);
                relations.clear_all(&mut worker_group.file_word_cache);
                relations.clear_all(&mut worker_group.named_word_cache);
                cleanup.clear_ephemeral_words(base_count);
                worker_group.lines_interned = Presence::Absent;
            } else {
                relations.clear_file(&mut worker_group.file_word_cache);
                relations.clear_file(&mut worker_group.named_word_cache);
            }
            cleanup.end_file_and_shrink();
            worker_group.buffers.ended();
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
    pub(crate) fn new(pass: Pass, nodes: Nodes, upfront: U, instruments: I) -> Self {
        let dispatch = RuleDispatchService::new(nodes, instruments.clone());
        Self {
            pass,
            upfront,
            dispatch,
            instruments,
        }
    }

    /// Executes the fused single-pass syntax prefix pass once per prepared group on whole-parse files.
    fn run_group_prefix_passes<S, H, F, Exec: RunServicePort<S>>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S>,
        lent: Option<&LentFile<'_, F>>,
        state: &mut RuleDispatchState<'_, '_, S, H, Exec>,
    ) where
        S: Tables,
        F: FactAccess,
        Nodes: NodeFactoryServicePort<S, I>,
    {
        if loop_ctx.syntax_rejected == Presence::Present {
            return;
        }
        let Some(lent_file) = lent else {
            return;
        };
        let shared = state.shared.state();
        let mut any_matchers = Presence::Absent;
        for (key, worker_group) in state.groups.iter_mut() {
            if key.language != loop_ctx.file.language {
                continue;
            }
            if let Some(group) = shared.groups.get(key)
                && worker_group
                    .buffers
                    .prefix()
                    .has_matchers(ryo_programs::bind::types::BoundPlanView::from((&group.bound)).0)
                    == Presence::Present
            {
                worker_group.buffers.selection()(|_| NativeExtent::Own).begin_active_selection();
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
            let plan = ryo_programs::bind::types::BoundPlanView::from((&group.bound)).0;
            if worker_group.buffers.prefix().has_matchers(plan) == Presence::Absent {
                continue;
            }
            let fact_cache = &worker_group.fact_cache;
            let selection = worker_group.buffers.selection()(|rel| {
                resolve_prefix_native_extent(
                    &group.bound,
                    &group.walk,
                    &shared.catalog,
                    fact_cache,
                    rel,
                )
            });
            selection.execute_active_pass(
                plan,
                &PrefixPassInput {
                    tree: lent_file.tree,
                    source: OpenFileBytes::from(<&[u8]>::from(loop_ctx.source_bytes)),
                    kind_words: group.kind_words.as_ref(),
                    field_words: group.fixed_field_words.as_ref(),
                    text_kinds: &group.text_kinds,
                },
            );
        }
    }

    /// Activates syntax prefix roots for every non-skipped, partial-free rule on the open file.
    fn activate_surviving_prefix_roots<S, H, Exec: RunServicePort<S>>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S>,
        state: &mut RuleDispatchState<'_, '_, S, H, Exec>,
    ) where
        S: Tables,
        Nodes: NodeFactoryServicePort<S, I>,
    {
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
            let plan = ryo_programs::bind::types::BoundPlanView::from((&group.bound)).0;
            if worker_group.buffers.prefix().has_matchers(plan) == Presence::Absent {
                continue;
            }
            let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
                continue;
            };
            let Ok(cut) =
                ryo_programs::bind::types::BoundCutView::from((&group.bound, binding_num)).0
            else {
                continue;
            };
            match cut {
                RuleCut::FileLocal => {
                    if verdict == Verdict::ExactCandidate
                        && spec.layout == BindingLayout::NoneNeeded
                    {
                        continue;
                    }
                    let Ok(emit) =
                        ryo_programs::bind::types::BoundEmitView::from((&group.bound, binding_num))
                            .0
                    else {
                        continue;
                    };
                    let root = emit.node;
                    worker_group.buffers.selection()(|_| NativeExtent::Own)
                        .activate_root(plan, root);
                }
                RuleCut::Split(cut) => {
                    for crossing in &cut.crossing {
                        let Ok(root) = ryo_programs::bind::types::BoundNodeView::from((
                            &group.bound,
                            binding_num,
                            crossing.step,
                        ))
                        .0
                        else {
                            continue;
                        };
                        worker_group.buffers.selection()(|_| NativeExtent::Own)
                            .activate_root(plan, root);
                    }
                }
                RuleCut::ProjectOnly => {}
            }
        }
    }

    /// Runs the post-screening evaluation phase over all enabled bindings of the open file.
    fn run_evaluation_phase<S, L, H, P, O, F, Exec: RunServicePort<S>>(
        &self,
        view: &EvalFileView<'_>,
        project: (&[P], &O),
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H, Exec>,
        findings: &mut FileAnswers<S>,
        sink: &mut impl CrossFileSinkServicePort<S, I>,
        counters: &mut ScanCounters,
    ) -> Result<(), ScanError>
    where
        L: Locate,
        S: Tables,
        P: ProjectTablesServicePort<I>,
        O: FileProject,
        Nodes: NodeFactoryServicePort<S, I>,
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
            project,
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
                return Err(ScanError::ProjectTablesServicePort(refusal));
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
    fn dispatch_enabled_rules<S, L, H, F, Exec: RunServicePort<S>>(
        &self,
        loop_ctx: &RuleLoopContext<'_, S>,
        lent: &mut Option<LentFile<'_, F>>,
        core: &mut ScanScratchCore<'_, S, L, H, Exec>,
        findings: &mut FileAnswers<S>,
        counters: &mut ScanCounters,
    ) -> DispatchedRules<S>
    where
        L: Locate,
        S: Tables,
        Nodes: NodeFactoryServicePort<S, I>,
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
                U::Sync::from((
                    &self.upfront,
                    state.shared,
                    state.reader_store,
                    &mut *state.groups,
                ))
                .sync_group_fact_cache(key);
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
fn apply_group_coloring<S, H, Exec: RunServicePort<S>>(
    groups: &mut BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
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
        worker_group.buffers.set_coloring(coloring);
    }
}

/// Releases expired frame slots for `binding`'s prepared group at `phase`.
fn advance_group_release<S, H, Exec: RunServicePort<S>>(
    shared: &FrozenScan<'_, H>,
    groups: &mut BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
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
fn release_turns_through<S, Exec: RunServicePort<S>>(
    schedule: &ReleaseSchedule,
    buffers: &mut Exec,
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
        buffers.release_frame_nodes(slice);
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
    let resolve_tree_extent = |rel: Relation| match CatalogView::from((catalog, rel)).tree_reading {
        TreeReading::Nodes | TreeReading::Edges | TreeReading::Places | TreeReading::TokenLinks => {
            match CatalogView::from((catalog, rel)).fact_form {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match CapturedExtent::from((catalog, rel, expansions)).0 {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            }
        }
        TreeReading::Filled => NativeExtent::Filled,
    };
    match ryo_programs::bind::types::BoundInputView::from((bound, relation)).0 {
        InputSource::Absent => match walk.input_relations.get(&relation).copied() {
            Some(rel) => resolve_tree_extent(rel),
            None => {
                if walk.expansions_included.iter().any(|&rel| {
                    matches!(
                        CatalogView::from((catalog, rel)).fact_form,
                        Some(FactForm::NodeTable(_))
                    ) && CapturedExtent::from((catalog, rel, Expansions::Included)).0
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
            let ordinal = CatalogView::from((catalog, rel)).number;
            if matches!(
                cache
                    .slots
                    .get(usize::from(ordinal))
                    .and_then(std::cell::OnceCell::get),
                Some(RelationSlot::Table(_))
            ) {
                return NativeExtent::Filled;
            }
            resolve_tree_extent(rel)
        }
    }
}

/// Borrows the worker and output sink for a single evaluation.
pub struct EvaluationSession<E, B> {
    owner: E,
    binding: B,
}

impl<E, A, B, C> From<(E, A, B, C)> for EvaluationSession<E, (A, B, C)> {
    fn from((owner, scratch, sink, project): (E, A, B, C)) -> Self {
        Self {
            owner,
            binding: (scratch, sink, project),
        }
    }
}

impl<
    S: Tables,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Nodes: NodeFactoryServicePort<S, I> + Send + Sync,
    U: UpfrontFillServicePort + Send + Sync,
> EvaluationServicePort<S, I> for EvaluationService<Pass, Nodes, I, U>
{
    type Session<'a, 's, L, H, X, Exec, P, O>
        = EvaluationSession<
        &'a Self,
        (
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            (&'a [P], &'a O),
        ),
    >
    where
        Self: 'a,
        S: 'a,
        I: 'a,
        's: 'a,
        L: Locate + 'a,
        H: 's,
        X: CrossFileSinkServicePort<S, I> + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        Exec: RunServicePort<S> + 'a;
}

impl<
    S: Tables,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Nodes: NodeFactoryServicePort<S, I>,
    U: UpfrontFillServicePort,
    L: Locate,
    H,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
> EvaluationSessionServicePort<S, I>
    for EvaluationSession<
        &EvaluationService<Pass, Nodes, I, U>,
        (
            &mut ScanScratch<'_, S, L, H, (), I, Exec>,
            &mut X,
            (&[P], &O),
        ),
    >
{
    fn evaluate_file_body<F: FactAccess>(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        mut lent: Option<LentFile<'_, F>>,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult {
        let Self {
            owner,
            binding: (scratch, sink, project),
        } = self;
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
            Pass::File::from((&owner.pass, file, project.0, file_lend, &mut *scratch)).pass()
        };
        let Some(core) = scratch.core_mut() else {
            return ScanResult {
                counters,
                status: Ok(()),
            };
        };
        counters.distinct_pairs = core.last_distinct_pairs;
        counters.literal_positions = core.last_literal_positions;

        let eval_start = owner.instruments.enter(ScanPoint::ScanEvaluation.into());
        let verdicts: Vec<Verdict> = screened.as_ref().iter().map(|rule| rule.verdict).collect();
        let view = EvalFileView {
            file,
            demand,
            source_bytes,
            verdicts: &verdicts,
        };
        let status = owner.run_evaluation_phase(
            &view,
            project,
            &mut lent,
            core,
            findings,
            sink,
            &mut counters,
        );
        owner.instruments.leave(eval_start, &[]);
        ScanResult { counters, status }
    }
}
