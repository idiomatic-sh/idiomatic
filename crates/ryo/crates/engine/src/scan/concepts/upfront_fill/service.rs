//! Up-front relation collection and filling executed between `Screen::contents` and `Screen::checks`.

use super::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::WitnessAvailability;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::service::fill_catalog_relation;
use crate::scan::concepts::file_inputs::types::{
    CatalogFillRequest, FillTiming, LentProvider, RelationSlot,
};
use crate::scan::concepts::file_relations::service::fill_engine_relation;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, EngineFillRequest, ExtentBounds,
};
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup};
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashSet;
use ryo_language::FillCompleteness;
use ryo_operators::Demand;
use ryo_plan::BindingNumber;
use ryo_relations::{FactForm, Relation, RelationName, RowScope};
use ryo_table::{Count, Shape, Tables};
use ryo_tree::TreeRead as _;
use std::cell::RefCell;

/// Collects catalog relations that must be filled before the checks pass runs.
#[must_use = "Fill every returned catalog relation before invoking Screen::checks."]
pub(crate) fn collect_upfront_relations(
    catalog: &CatalogSnapshot,
    group: &PreparedGroup,
    binding_nums: &[BindingNumber],
    verdicts: &[Verdict],
    fills_complete: FillCompleteness,
) -> Vec<Relation> {
    let mut upfront = Vec::new();
    let mut seen: FxHashSet<Relation> = FxHashSet::default();
    if fills_complete == FillCompleteness::Complete
        && verdicts.iter().any(|&verdict| verdict != Verdict::Skip)
    {
        for &rel in group.screens.asked_first() {
            if seen.insert(rel) {
                upfront.push(rel);
            }
        }
    }
    for (&verdict, &binding_num) in verdicts.iter().zip(binding_nums.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let Ok(reads) = ryo_programs::reads(&group.bound, binding_num) else {
            continue;
        };
        for filled in &reads.filled {
            let rel = filled.relation;
            let eager = fills_complete != FillCompleteness::Complete
                || matches!(catalog.fact_form(rel), Some(FactForm::NodeTable(_)))
                || group.walk.absent_coverage.contains(&rel)
                || catalog.engine_kind(rel).is_some();
            if eager && seen.insert(rel) {
                upfront.push(rel);
            }
        }
    }
    upfront
}

/// Populates one project-scope witness relation into `worker_group.fact_cache` if `Known`.
fn fill_project_witness<S, P, O>(
    catalog: &CatalogSnapshot,
    rel: Relation,
    entries: &[GroupRuleEntry],
    file: &ScanFile<'_, P, O>,
    worker_group: &mut GroupWorkerState<S>,
) where
    S: Tables,
    P: ProjectTables,
{
    let mut selected_idx: Option<Count> = None;
    for entry in entries {
        if let BindingLayout::Selected(idx) = entry.layout {
            match selected_idx {
                None => selected_idx = Some(idx),
                Some(prev) if prev == idx => {}
                Some(_) => return,
            }
        }
    }
    let Some(project_tables) =
        selected_idx.and_then(|idx| file.project_tables.get(usize::from(idx)))
    else {
        return;
    };
    let empty_shape = Shape::from(Vec::new());
    let shape = catalog.shape(rel).unwrap_or(&empty_shape);
    let prepared = ryo_operators::run::service::prepare(&mut worker_group.buffers, shape);
    let mut filler =
        ryo_operators::run::service::write_filled(&mut worker_group.buffers, &prepared);
    let availability = project_tables.witness(
        rel,
        file.path,
        file.file,
        &mut worker_group.dictionary,
        &mut filler,
    );
    if availability != WitnessAvailability::Known {
        return;
    }
    let ord = catalog.number_of(rel);
    let slot_value = match ryo_operators::run::service::filled(&mut worker_group.buffers, filler) {
        Ok(validated) => {
            let table = ryo_operators::run::service::bound(&worker_group.buffers, &validated);
            RelationSlot::Table(table)
        }
        Err(error) => {
            let relation = catalog
                .name(rel)
                .unwrap_or_else(|| RelationName::from(String::new()));
            RelationSlot::Refused(FileRefusal::Fill { relation, error })
        }
    };
    if let Some(cell) = worker_group.fact_cache.slot(ord) {
        let _set = cell.set(slot_value);
    }
}

/// Fills all up-front engine, project witness, and language-provided catalog relations for one group.
pub(crate) fn fill_group_upfront<S, P, O, F>(
    ctx: &UpfrontFillContext<'_, P, O>,
    lent_file: Option<&mut LentWalk<'_, '_, F>>,
    worker_group: &mut GroupWorkerState<S>,
) where
    S: Tables,
    P: ProjectTables,
    F: FactAccess,
{
    let upfront = collect_upfront_relations(
        ctx.catalog,
        ctx.group,
        ctx.binding_nums,
        ctx.verdicts,
        ctx.fills_complete,
    );
    let mut provider_fills = Vec::new();
    for rel in upfront {
        if let Some(engine_kind) = ctx.catalog.engine_kind(rel) {
            let res = fill_engine_relation(
                ctx.catalog,
                EngineFillRequest {
                    kind: engine_kind,
                    relation: rel,
                    file_id: ctx.file.file,
                    read: ctx.file.read,
                    executable: ctx.file.executable,
                },
                &mut worker_group.buffers,
                &mut worker_group.dictionary,
            );
            if let Some(part) = res.partial {
                worker_group.fact_cache.record_partial(rel, part);
            }
            let ord = ctx.catalog.number_of(rel);
            if let Some(cell) = worker_group.fact_cache.slot(ord) {
                let _set = cell.set(RelationSlot::Table(res.table));
            }
        } else if ctx.catalog.scope_of(rel) == RowScope::Project {
            fill_project_witness(ctx.catalog, rel, ctx.entries, ctx.file, worker_group);
        } else {
            provider_fills.push(rel);
        }
    }
    if let Some(num_file) = lent_file
        && !provider_fills.is_empty()
    {
        let bounds = ExtentBounds {
            home: ctx.file.file,
            elements: Count::from(usize::from(num_file.tree.element_count())),
            bytes: ctx.source_bytes,
        };
        let facts_cell = RefCell::new(&mut *num_file.facts);
        let file_words_cell = RefCell::new(&mut *num_file.fact_words);
        let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
        let provider = LentProvider {
            facts: &facts_cell,
            file_words: &file_words_cell,
            language: ctx.language_name,
            bounds,
            reserved: &worker_group.reserved,
            word_cache: &word_cache_cell,
        };
        for rel in provider_fills {
            let fill_req = CatalogFillRequest {
                catalog: ctx.catalog,
                relation: rel,
                demand: &Demand::Exists,
                provider: &provider,
                facts: &worker_group.fact_cache,
                timing: FillTiming::Eager,
            };
            let _res = fill_catalog_relation(
                &fill_req,
                &mut worker_group.buffers,
                &mut worker_group.dictionary,
            );
        }
        worker_group.file_word_cache = word_cache_cell.into_inner();
    }
}
