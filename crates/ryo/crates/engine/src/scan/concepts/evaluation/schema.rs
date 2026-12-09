//! Project layout population and cross-file carry/frontier flushing for per-file evaluation.

use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::{BatchPopulation, CarryBatch};
use crate::scan::concepts::crossing_origins::types::{CarrySource, CutFrontier, SinkEvent};
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::concepts::file_relations::types::NamedReadResult;
use crate::scan::concepts::file_visit::types::{FrozenScan, GroupKey, ScanScratchCore};
use crate::scan::concepts::outcomes::types::{FileAnswers, PartialRead, RuleAnswer};
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, PopulatedLayouts, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, EnabledRule, FileLanguage, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Bytes, WalkEngine};
use ryo_relations::{Catalog, FileId, LanguageName, Relation, RelationName, RowScope};
use ryo_table::{Count, TableError, Tables};
use ryo_tree::Locate;

/// Resolved language walk engine and name for the currently visited file.
pub(crate) struct ActiveLanguage<'a> {
    /// Active language walk engine when claimed.
    pub walk: Option<&'a dyn WalkEngine>,
    /// Language name (empty for unclaimed files).
    pub name: LanguageName,
}

/// Resolves the walk engine and language name for `language` from the frozen scan state.
pub(crate) fn resolve_active_language<'s, S, L, H>(
    language: FileLanguage,
    core: &ScanScratchCore<'s, S, L, H>,
) -> ActiveLanguage<'s>
where
    S: Tables,
    L: Locate,
{
    match language {
        FileLanguage::Claimed(lang_num) => core
            .shared
            .state()
            .languages
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .map_or_else(
                || ActiveLanguage {
                    walk: None,
                    name: LanguageName::from(String::new()),
                },
                |lang| ActiveLanguage {
                    walk: Some(lang.connection.walk()),
                    name: lang.connection.name().clone(),
                },
            ),
        FileLanguage::Unclaimed => ActiveLanguage {
            walk: None,
            name: LanguageName::from(String::new()),
        },
    }
}

/// Releases already-populated project tables back to their owning group buffers.
#[expect(
    clippy::iter_over_hash_type,
    reason = "Releasing table handles back to the pool is order-independent."
)]
pub(crate) fn release_populated_tables<S, L, H>(
    tables: FxHashMap<GroupLayoutKey, FxHashMap<RelationName, S::Table>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) where
    S: Tables,
    L: Locate,
{
    for (table_key, rel_map) in tables {
        if let Some(worker_group) = core.groups.get_mut(&table_key.group) {
            for (_, table) in rel_map {
                ryo_operators::run::service::release(&mut worker_group.buffers, table);
            }
        }
    }
}

/// Releases named relation tables back to their owning group buffers.
#[expect(
    clippy::iter_over_hash_type,
    reason = "Releasing table handles back to the pool is order-independent."
)]
pub(crate) fn release_named_tables<S, L, H>(
    group_named: FxHashMap<GroupKey, NamedReadResult<S::Table>>,
    core: &mut ScanScratchCore<'_, S, L, H>,
) where
    S: Tables,
    L: Locate,
{
    for (key, named_res) in group_named {
        if let Some(worker_group) = core.groups.get_mut(&key) {
            for (_, table) in named_res.tables {
                ryo_operators::run::service::release(&mut worker_group.buffers, table);
            }
        }
    }
}

/// Validates and binds all filled project tables for one layout, releasing partial results on error.
#[expect(
    clippy::iter_over_hash_type,
    reason = "Releasing table handles on fill error is order-independent."
)]
fn finish_layout_fillers<Cat, S>(
    catalog: &Cat,
    wanted: Vec<Relation>,
    fillers: Vec<S::Filler>,
    buffers: &mut ryo_operators::FileBuffers<S>,
) -> Result<FxHashMap<RelationName, S::Table>, FileRefusal>
where
    Cat: Catalog,
    S: Tables,
{
    let mut tables_map: FxHashMap<RelationName, S::Table> = FxHashMap::default();
    for (rel, filler) in wanted.into_iter().zip(fillers) {
        let rel_name = RelationName::from(<&str>::from(catalog.name(rel)).to_owned());
        match ryo_operators::run::service::filled(buffers, filler) {
            Ok(validated) => {
                let table = ryo_operators::run::service::bound(buffers, &validated);
                let _old_rel = tables_map.insert(rel_name, table);
            }
            Err(error) => {
                for (_, table) in tables_map {
                    ryo_operators::run::service::release(buffers, table);
                }
                return Err(FileRefusal::Fill {
                    relation: rel_name,
                    error,
                });
            }
        }
    }
    Ok(tables_map)
}

/// Populates each live `(group, layout)` pair once per file visit, propagating any `TableError`.
///
/// # Errors
///
/// Returns [`FileRefusal`] when a layout read or table validation fails (which aborts the file).
pub(crate) fn populate_project_layouts<Cat, S, L, H, P>(
    catalog: &Cat,
    file: &ScanFile<'_, P>,
    verdicts: &[Verdict],
    initial_refusals: &FxHashMap<Count, FileRefusal>,
    notes: &Bytes,
    core: &mut ScanScratchCore<'_, S, L, H>,
) -> Result<PopulatedLayouts<S::Table>, FileRefusal>
where
    Cat: Catalog,
    S: Tables,
    L: Locate,
    P: ProjectTables,
{
    let mut tables: FxHashMap<GroupLayoutKey, FxHashMap<RelationName, S::Table>> =
        FxHashMap::default();
    let mut partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>> = FxHashMap::default();
    let mut visit_projects = 0_usize;

    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        if initial_refusals.contains_key(&Count::from(rule_idx)) {
            continue;
        }
        if verdicts.get(rule_idx).copied() == Some(Verdict::Skip) {
            continue;
        }
        let Some(spec) = core
            .shared
            .state()
            .bindings
            .get(usize::from(enabled.binding.0))
        else {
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
        let wanted: Vec<Relation> = core
            .shared
            .state()
            .catalog
            .all
            .iter()
            .copied()
            .filter(|&rel| catalog.scope_of(rel) == RowScope::Project)
            .collect();
        let mut fillers = Vec::with_capacity(wanted.len());
        for &rel in &wanted {
            let shape = catalog_shape(catalog, rel);
            let prepared = ryo_operators::run::service::prepare(&mut worker_group.buffers, &shape);
            fillers.push(ryo_operators::run::service::write_filled(
                &mut worker_group.buffers,
                &prepared,
            ));
        }
        let read_res = match project_tables.file_tables(
            file.file,
            file.path,
            file.observe,
            notes,
            file.language,
            &wanted,
            &mut worker_group.dictionary,
            &mut fillers,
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

/// Streams all staged carried blocks in one `SinkEvent::Carry` per active group, isolating any
/// group carry failure to only that group's frontiers while continuing subsequent groups.
pub(crate) fn flush_carried_frontiers<S, L, H>(
    file_id: FileId,
    language: FileLanguage,
    group_batches: &std::collections::BTreeMap<GroupKey, CarryBatch<S>>,
    queued_frontiers: &[QueuedFrontier],
    core: &mut ScanScratchCore<'_, S, L, H>,
    sink: &mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>,
) where
    S: Tables,
    L: Locate,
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
            if let Err(table_err) = sink(SinkEvent::Carry {
                source,
                buffers: &mut worker_group.buffers,
                file: file_id,
                tables: &tables,
            }) {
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
        let _res = sink(SinkEvent::Frontier {
            file: file_id,
            binding: queued.binding,
            request: queued.request,
            part,
        });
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
