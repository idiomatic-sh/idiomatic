//! Up-front relation collection and filling executed between `Screen::contents` and `Screen::checks`.

use super::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::WitnessAvailability;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::service::fill_catalog_relation;
use crate::scan::concepts::file_inputs::types::{
    CatalogFillRequest, FillTiming, LentProvider, RelationSlot,
};
use crate::scan::concepts::file_relations::service::{
    copy_table_across_groups, fill_engine_relation,
};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, EngineFillRequest, EngineRelationKind, ExtentBounds, GroupTableCopy,
};
use crate::scan::concepts::file_visit::types::{
    AskedFirstIndex, AskedMaskWord, FrozenScan, GroupKey, GroupWorkerState, PreparedGroup,
};
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashSet;
use ryo_language::FillCompleteness;
use ryo_operators::Demand;
use ryo_plan::BindingNumber;
use ryo_relations::{FactForm, Relation, RelationName, RowScope};
use ryo_table::{Count, RowCount, Shape, TableWrite as _, Tables};
use ryo_tree::{Presence, TreeRead as _};
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

/// Stack-resident bitmask capacity in 64-bit words (covers up to 256 `asked_first` relations with zero heap allocation).
const INLINE_ASKED_WORDS: usize = 4_usize;

/// Precomputes the per-binding bitmask over `asked_first` once per group during `share`.
#[must_use = "Store the built AskedFirstIndex on PreparedGroup for zero-allocation upfront relation collection."]
pub(crate) fn build_asked_first_index(
    bound: &ryo_programs::BoundPrograms,
    binding_count: Count,
    asked_first: &[Relation],
) -> AskedFirstIndex {
    let count = usize::from(binding_count);
    if asked_first.is_empty() || count == 0_usize {
        return AskedFirstIndex::default();
    }
    let words_per_binding = asked_first.len().div_ceil(64_usize);
    let mut bits = vec![AskedMaskWord(0_u64); count.saturating_mul(words_per_binding)];
    for dense_idx in 0_usize..count {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let Ok(reads) = ryo_programs::reads(bound, binding_num) else {
            continue;
        };
        let base = dense_idx.saturating_mul(words_per_binding);
        for filled in &reads.filled {
            if let Ok(pos) = asked_first.binary_search(&filled.relation)
                && let Some(slot) = bits.get_mut(base.saturating_add(pos / 64_usize))
            {
                slot.0 |= 1_u64 << (pos % 64_usize);
            }
        }
    }
    AskedFirstIndex {
        words_per_binding: Count::from(words_per_binding),
        bits: bits.into_boxed_slice(),
    }
}

/// Emits every `asked_first` relation whose bit is set in `words` into `upfront` and `seen`.
fn emit_asked_first_bits(
    asked_first: &[Relation],
    words: &[AskedMaskWord],
    seen: &mut FxHashSet<Relation>,
    upfront: &mut Vec<Relation>,
) {
    for (word_idx, &initial_word) in words.iter().enumerate() {
        let mut word = initial_word.0;
        while word != 0_u64 {
            let bit = usize::try_from(word.trailing_zeros()).unwrap_or(0_usize);
            let rel_idx = word_idx.saturating_mul(64_usize).saturating_add(bit);
            if let Some(&rel) = asked_first.get(rel_idx)
                && seen.insert(rel)
            {
                upfront.push(rel);
            }
            word &= word.wrapping_sub(1_u64);
        }
    }
}

/// Fallback collection when a manually constructed group has no precomputed [`AskedFirstIndex`].
fn collect_unindexed_asked_first(
    group: &PreparedGroup,
    asked_first: &[Relation],
    binding_nums: &[BindingNumber],
    verdicts: &[Verdict],
    seen: &mut FxHashSet<Relation>,
    upfront: &mut Vec<Relation>,
) {
    for (&verdict, &binding_num) in verdicts.iter().zip(binding_nums.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let Ok(reads) = ryo_programs::reads(&group.bound, binding_num) else {
            continue;
        };
        for filled in &reads.filled {
            if asked_first.contains(&filled.relation) && seen.insert(filled.relation) {
                upfront.push(filled.relation);
            }
        }
    }
}

/// Unions the precomputed `asked_first` bitmasks for all non-`Skip` bindings into `target`.
fn union_asked_first_masks(
    index: &AskedFirstIndex,
    binding_nums: &[BindingNumber],
    verdicts: &[Verdict],
    target: &mut [AskedMaskWord],
) {
    let wpb = usize::from(index.words_per_binding);
    for (&verdict, &binding_num) in verdicts.iter().zip(binding_nums.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let start = usize::from(binding_num.0).saturating_mul(wpb);
        if let Some(row) = index.bits.get(start..start.saturating_add(wpb)) {
            for (dst, &src) in target.iter_mut().zip(row.iter()) {
                dst.0 |= src.0;
            }
        }
    }
}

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
    let asked_first = group.screens.asked_first();
    if fills_complete == FillCompleteness::Complete && !asked_first.is_empty() {
        let index = &group.asked_first_index;
        let wpb = usize::from(index.words_per_binding);
        if wpb > 0_usize && wpb <= INLINE_ASKED_WORDS {
            let mut union = [AskedMaskWord(0_u64); INLINE_ASKED_WORDS];
            if let Some(active) = union.get_mut(..wpb) {
                union_asked_first_masks(index, binding_nums, verdicts, active);
                emit_asked_first_bits(asked_first, active, &mut seen, &mut upfront);
            }
        } else if wpb > INLINE_ASKED_WORDS {
            let mut union = vec![AskedMaskWord(0_u64); wpb];
            union_asked_first_masks(index, binding_nums, verdicts, &mut union);
            emit_asked_first_bits(asked_first, &union, &mut seen, &mut upfront);
        } else {
            collect_unindexed_asked_first(
                group,
                asked_first,
                binding_nums,
                verdicts,
                &mut seen,
                &mut upfront,
            );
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

/// Copies any already-filled catalog or engine relations from peer groups sharing the same
/// `(file, language)` into `target_key`'s fact cache so no relation is filled twice per file.
pub(crate) fn sync_group_fact_cache<S, H>(
    target_key: GroupKey,
    shared: &FrozenScan<'_, H>,
    reader_store: &S,
    groups: &mut BTreeMap<GroupKey, GroupWorkerState<S>>,
) where
    S: Tables,
{
    let peer_keys: Vec<GroupKey> = groups
        .keys()
        .copied()
        .filter(|&key| key.language == target_key.language && key != target_key)
        .collect();
    if peer_keys.is_empty() {
        return;
    }
    let Some(mut target) = groups.remove(&target_key) else {
        return;
    };
    let catalog = &shared.state().catalog;
    let dst_absent = shared
        .state()
        .groups
        .get(&target_key)
        .map_or(AbsentWord::Missing, |group| group.absent);
    let empty_shape = Shape::from(Vec::new());

    for &rel in catalog.all {
        let ord = catalog.number_of(rel);
        if target
            .fact_cache
            .slot(ord)
            .and_then(OnceCell::get)
            .is_some()
        {
            continue;
        }
        for &peer_key in &peer_keys {
            let Some(peer) = groups.get(&peer_key) else {
                continue;
            };
            let Some(peer_slot) = peer.fact_cache.slot(ord).and_then(OnceCell::get) else {
                continue;
            };
            let shape = catalog.shape(rel).unwrap_or(&empty_shape);
            let src_absent = shared
                .state()
                .groups
                .get(&peer_key)
                .map_or(AbsentWord::Missing, |group| group.absent);
            for partial in peer.fact_cache.partials_snapshot() {
                if partial.catalog_relation() == Some(rel) {
                    target.fact_cache.record_partial(rel, partial);
                }
            }
            let copied = match peer_slot {
                RelationSlot::Table(src_tbl) => {
                    let copy = GroupTableCopy {
                        reader_store,
                        src_table: src_tbl,
                        shape,
                        src_dict: &peer.dictionary,
                        src_absent,
                        dst_absent,
                    };
                    let tbl = copy_table_across_groups(
                        &copy,
                        &mut target.buffers,
                        &mut target.dictionary,
                    );
                    if catalog.engine_kind(rel) == Some(EngineRelationKind::Line) {
                        target.lines_interned = Presence::Present;
                    }
                    RelationSlot::Table(tbl)
                }
                RelationSlot::Absent(_) => {
                    let prepared = ryo_operators::run::service::prepare(&mut target.buffers, shape);
                    let empty = ryo_operators::run::service::write(
                        &mut target.buffers,
                        &prepared,
                        RowCount::from(0_usize),
                    )
                    .finish();
                    RelationSlot::Absent(empty)
                }
                RelationSlot::Refused(err) => RelationSlot::Refused(err.clone()),
            };
            if let Some(cell) = target.fact_cache.slot(ord) {
                let _set = cell.set(copied);
            }
            break;
        }
    }
    let _old = groups.insert(target_key, target);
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
            let ord = ctx.catalog.number_of(rel);
            if worker_group
                .fact_cache
                .slot(ord)
                .and_then(OnceCell::get)
                .is_some()
            {
                continue;
            }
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
            if engine_kind == EngineRelationKind::Line {
                worker_group.lines_interned = Presence::Present;
            }
            if let Some(part) = res.partial {
                worker_group.fact_cache.record_partial(rel, part);
            }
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
