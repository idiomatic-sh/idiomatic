//! Per-file layout probing, precollected file slicing, and live in-visit `file_rows` reading.

use super::types::VisitContext;
use crate::cross_file::concepts::project_collect::schema::{
    ReceiptCheck, RelationWriter, drain_into_writers, drain_visit_rows, observe_sorted_entries,
    open_relation_writer, pack_whole_table, receipt_matches, repository_kind, write_empty_fill,
};
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::constants::{
    CROSS_FILE_POPULATION_ENTRIES, CROSS_FILE_POPULATION_OBSERVE, CROSS_FILE_POPULATION_PROVIDER,
    MSG_NOT_IN_INVENTORY_SUFFIX, MSG_RECEIPT_DIFFERS, NULL_WORD, ROWS_OUT,
};
use crate::cross_file::types::ProjectInputs;
use crate::scan::concepts::crossing_origins::types::ProjectFileRead;
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::FileLanguage;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{
    Bytes, FileNote, FilePath, FileProject, LanguagePort, ObservedEntries, ProjectEntries,
    ProjectError, ProjectFileRows, ProjectRequest, ProjectToRead, SourcePath, Symbols,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::{Catalog, CatalogService, FileId, NameRef, Relation, RelationLookup, RowScope};
use ryo_symbols::Dictionary;
use ryo_table::{
    CellKind, ColumnNumber, Count, RowCount, RowNumber, StoredRead as _, TableFill,
    TableWrite as _, Tables,
};
use std::collections::BTreeMap;

/// Ordered, deduplicated project-scope catalog relations read by one selected rule.
pub(crate) struct RuleProjectRelations {
    /// Selected rule ordinal.
    pub rule: RuleOrdinal,
    /// Project-scope catalog relations read by `rule`.
    pub relations: Vec<Relation>,
}

/// Per-file packed relation blocks for one catalog relation.
pub(crate) struct RelationFileSlice<K> {
    /// Catalog relation served by these per-file slices.
    pub relation: Relation,
    /// Packed blocks keyed by repository-relative file path.
    pub slices: FxHashMap<FilePath, K>,
}

/// Resolves each selected rule's ordered, deduplicated project-scope catalog relations.
pub(crate) fn selected_project_relations<Cat>(
    programs: &Programs,
    selected: &[RuleOrdinal],
    catalog: &Cat,
) -> Vec<RuleProjectRelations>
where
    Cat: Catalog,
{
    let mut out = Vec::with_capacity(selected.len());
    for &ordinal in selected {
        let mut rels = Vec::new();
        for base in ryo_programs::load::service::bases(programs, ordinal) {
            if let RelationLookup::Found(rel) =
                catalog.relation_named(NameRef::from(base.name.as_ref()))
                && catalog.scope_of(rel) == RowScope::Project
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

/// Probes whether any linked language answers `in_visit` relations for a single file alone.
pub(crate) fn probe_visit_context<L>(
    language: &L,
    inputs: &ProjectInputs<'_>,
    in_visit: &[Relation],
) -> Option<VisitContext>
where
    L: LanguagePort,
{
    if inputs.inventory.is_empty() {
        return None;
    }
    let request = ProjectRequest {
        root: inputs.root.clone(),
        repository: repository_kind(inputs),
        search_scope: inputs.scope.clone(),
        given_inventory: inputs.given_inventory.clone(),
        observed_entries: ObservedEntries::default(),
        manifests: Vec::new(),
        files: inputs.inventory.to_vec(),
        notes: Vec::new(),
        wanted: in_visit.to_vec(),
    };
    let connections = language.connections();
    let none = Bytes::default();
    let observed = ObservedEntries::default();
    let supported = connections.iter().any(|conn| {
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::new();
        conn.project()
            .file_rows(
                &request,
                FileId::from(0_u32),
                &none,
                &observed,
                &mut symbols,
                &mut rows,
            )
            .is_ok()
    });
    supported.then(|| VisitContext {
        request,
        connections: connections.to_vec(),
    })
}

/// Slices a single precollected table by its unique `File` column into per-path packed blocks.
fn slice_table_by_file<S, Cat>(
    store: &mut S,
    catalog: &Cat,
    rel: Relation,
    kinds: &[CellKind],
    table: S::Table,
    all_paths: &[FilePath],
) -> Option<FxHashMap<FilePath, S::Packed>>
where
    S: Tables,
    Cat: Catalog,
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
            if file_raw == NULL_WORD {
                store.release(table);
                return None;
            }
            let Ok(idx) = usize::try_from(file_raw) else {
                store.release(table);
                return None;
            };
            let Some(path) = all_paths.get(idx) else {
                store.release(table);
                return None;
            };
            by_file.entry(path.clone()).or_default().push(rn);
        }
    }
    let shape = catalog_shape(catalog, rel);
    let prepared = store.prepare(&shape);
    let all_cols: Vec<ColumnNumber> = (0_usize..kinds.len())
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    let mut file_blocks: FxHashMap<FilePath, S::Packed> = FxHashMap::default();
    for (path, rows) in by_file {
        let mut sub_writer = store.write(&prepared, RowCount::from(rows.len()));
        {
            let reader = store.read(&table);
            sub_writer.gather(&reader, &rows, &all_cols);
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

/// Collects and packs precollected relations sliced by file path for one per-file layout.
pub(crate) fn collect_precollected_slices<L, S, Cat, I>(
    language: &L,
    store: &mut S,
    catalog: &Cat,
    inputs: &ProjectInputs<'_>,
    kept: &[Relation],
    words: &mut Dictionary,
    instruments: &I,
) -> Option<Vec<RelationFileSlice<S::Packed>>>
where
    L: LanguagePort,
    S: Tables,
    Cat: Catalog,
    I: Instruments,
{
    let empty_notes = vec![FileNote::Unwritten; inputs.inventory.len()];
    let entry_start = instruments.enter(CROSS_FILE_POPULATION_ENTRIES);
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
    entries.0.extend(language.project_entries(&probe_read).0);
    let entry_count = Count::from(entries.0.len());
    instruments.leave(
        entry_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(usize::from(entry_count)).unwrap_or(u64::MAX)),
        }],
    );

    let obs_start = instruments.enter(CROSS_FILE_POPULATION_OBSERVE);
    let observed = observe_sorted_entries(inputs.observe, &mut entries);
    instruments.leave(obs_start, &[]);

    let read_req = ProjectToRead {
        observed_entries: &observed,
        ..probe_read
    };
    let prov_start = instruments.enter(CROSS_FILE_POPULATION_PROVIDER);
    let mut symbols = Symbols::default();
    let mut collector = ProjectRowCollector::default();
    let answer_res = language.project(&read_req, &mut symbols, &mut collector);
    instruments.leave(prov_start, &[]);
    let Ok(answer) = answer_res else {
        return None;
    };

    if receipt_matches(&observed, &answer.observed_entries) == ReceiptCheck::Mismatched
        || !answer.refused.is_empty()
        || !collector.partials.is_empty()
    {
        return None;
    }

    let mut all_paths = inputs.inventory.to_vec();
    all_paths.extend(answer.unlisted);

    let mut writers: FxHashMap<Relation, RelationWriter<S::Writer>> = FxHashMap::default();
    for &rel in kept {
        let kinds = catalog.kinds(rel);
        let file_cols = kinds.iter().filter(|&&kind| kind == CellKind::File).count();
        let has_node_or_span = kinds
            .iter()
            .any(|&kind| matches!(kind, CellKind::Node | CellKind::Span));
        if file_cols != 1_usize || has_node_or_span {
            return None;
        }
        let _prev = writers.insert(rel, open_relation_writer(store, catalog, rel));
    }

    let mut partials = Vec::new();
    if drain_into_writers::<S, Cat>(
        catalog,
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
        return None;
    }

    let mut sliced = Vec::with_capacity(kept.len());
    for &rel in kept {
        let entry = writers.remove(&rel)?;
        let table = entry.writer.finish();
        let blocks = slice_table_by_file(store, catalog, rel, entry.kinds, table, &all_paths)?;
        sliced.push(RelationFileSlice {
            relation: rel,
            slices: blocks,
        });
    }
    Some(sliced)
}

/// Executes live in-visit `ProjectEngine::file_rows` for one file and drains into `fills`.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] on missing inventory path, receipt mismatch, or engine error.
#[expect(
    clippy::too_many_arguments,
    reason = "In-visit project read requires visit context, file identity, observer, notes, language, wanted slots, words, fills, and result."
)]
pub(crate) fn read_visit_tables<W>(
    visit: &VisitContext,
    file: FileId,
    path: SourcePath<'_>,
    observe: &dyn FileProject,
    notes: &Bytes,
    language: FileLanguage,
    visit_rels: &[Relation],
    visit_indices: &[Count],
    words: &mut Dictionary,
    fills: &mut [W],
    result: &mut ProjectFileRead,
) -> Result<Count, FileRefusal>
where
    W: TableFill,
{
    let catalog = CatalogService;
    let at_idx = visit
        .request
        .files
        .binary_search_by(|listed| listed.as_ref().cmp(path.as_ref()))
        .map_err(|_pos| {
            FileRefusal::Project(ProjectRefusal::from(format!(
                "{}{MSG_NOT_IN_INVENTORY_SUFFIX}",
                path.as_ref()
            )))
        })?;
    let at_id = FileId::from(u32::try_from(at_idx).unwrap_or(u32::MAX));
    let conn = match language {
        FileLanguage::Unclaimed => None,
        FileLanguage::Claimed(lang_num) => {
            let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
            visit.connections.get(lang_idx)
        }
    };
    let Some(conn) = conn else {
        for (&idx, &rel) in visit_indices.iter().zip(visit_rels) {
            if let Some(sink) = fills.get_mut(usize::from(idx)) {
                write_empty_fill(catalog.kinds(rel), sink);
            }
        }
        result.visit_projects = Count::from(1_usize);
        return Ok(Count::from(0_usize));
    };

    let engine = conn.project();
    let mut entries = ProjectEntries::default();
    engine.file_entries(&visit.request, at_id, notes, &mut entries);
    let observed = observe_sorted_entries(observe, &mut entries);
    let mut symbols = Symbols::default();
    let mut staged = ProjectFileRows::new();
    match engine.file_rows(
        &visit.request,
        at_id,
        notes,
        &observed,
        &mut symbols,
        &mut staged,
    ) {
        Ok(resolved) => {
            if receipt_matches(&observed, &resolved.observed_entries) == ReceiptCheck::Mismatched {
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_RECEIPT_DIFFERS.to_owned(),
                )));
            }
            let mut collector = ProjectRowCollector::default();
            staged.drain_into(&mut collector);
            let rows = drain_visit_rows(
                &catalog,
                collector,
                &symbols,
                at_id,
                file,
                visit_rels,
                visit_indices,
                words,
                fills,
                &mut result.partial,
            )?;
            result.visit_projects = Count::from(1_usize);
            Ok(rows)
        }
        Err(ProjectError::Unsupported) => {
            for (&idx, &rel) in visit_indices.iter().zip(visit_rels) {
                if let Some(sink) = fills.get_mut(usize::from(idx)) {
                    write_empty_fill(catalog.kinds(rel), sink);
                }
            }
            Ok(Count::from(0_usize))
        }
        Err(err) => Err(FileRefusal::Project(ProjectRefusal::from(err.to_string()))),
    }
}
