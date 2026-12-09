//! Project layout population and cross-file carry/frontier flushing for per-file evaluation.

use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::{BatchPopulation, CarryBatch};
use crate::scan::concepts::crossing_origins::types::{CarrySource, CutFrontier, SinkEvent};
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::concepts::file_visit::types::{GroupKey, ScanScratchCore};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::concepts::rule_dispatch::types::{
    PopulatedLayouts, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, FileLanguage, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashMap;
use ryo_language::Bytes;
use ryo_relations::{Catalog, FileId, Relation, RelationName, RowScope};
use ryo_table::{Count, TableError, Tables};
use ryo_tree::Locate;

/// Populates each live selected project layout once per file visit.
///
/// # Errors
///
/// Returns [`FileRefusal`] when a layout read fails (which aborts the entire file).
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
    let mut tables: FxHashMap<Count, FxHashMap<RelationName, S::Table>> = FxHashMap::default();
    let mut partials: FxHashMap<Count, Vec<PartialRead>> = FxHashMap::default();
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
        if tables.contains_key(&layout_idx) {
            continue;
        }
        let Some(project_tables) = file.project_tables.get(usize::from(layout_idx)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file.language,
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
        let read_res = project_tables.file_tables(
            file.file,
            file.path,
            file.observe,
            notes,
            file.language,
            &wanted,
            &mut worker_group.dictionary,
            &mut fillers,
        )?;
        visit_projects = visit_projects.saturating_add(usize::from(read_res.visit_projects));
        let _old_partial = partials.insert(layout_idx, read_res.partial);
        let mut tables_map: FxHashMap<RelationName, S::Table> = FxHashMap::default();
        for (rel, filler) in wanted.into_iter().zip(fillers) {
            if let Ok(validated) =
                ryo_operators::run::service::filled(&mut worker_group.buffers, filler)
            {
                let table = ryo_operators::run::service::bound(&worker_group.buffers, &validated);
                let rel_name = RelationName::from(<&str>::from(catalog.name(rel)).to_owned());
                let _old_rel = tables_map.insert(rel_name, table);
            }
        }
        let _old_tables = tables.insert(layout_idx, tables_map);
    }

    Ok(PopulatedLayouts {
        tables,
        partials,
        visit_projects: Count::from(visit_projects),
    })
}

/// Streams all staged carried blocks in one `SinkEvent::Carry` per active group, then emits every
/// queued `SinkEvent::Frontier`.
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
    let mut carry_refusal: Option<FileRefusal> = None;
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
                carry_refusal = Some(FileRefusal::Table(table_err));
                break;
            }
        }
    }
    for queued in queued_frontiers {
        let part = if let Some(refusal) = &carry_refusal {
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
