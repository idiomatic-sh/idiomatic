//! Up-front relation collection and filling executed between `Screen::contents` and `Screen::checks`.

use super::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::WitnessAvailability;
use crate::scan::concepts::demand::service::{demand_covers, group_whole_demand};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::service::CatalogWords;
use crate::scan::concepts::file_inputs::types::{
    CatalogFillRequest, FillTiming, LentProvider, RelationCoverage, RelationSlot,
};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, EngineFillRequest, EngineRelationKind, ExtentBounds, GroupTableCopy,
    LanguageWalkSnapshot,
};
use crate::scan::concepts::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, UpfrontIndexState, UpfrontMaskWord,
    UpfrontRelationIndex,
};
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashSet;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::{
    catalog::types::{FactForm, Relation, RowScope},
    description::types::RelationName,
};
use ryo_table::{
    table::{
        schema::Shape,
        types::{Count, RowCount},
    },
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::Presence;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// Stack-resident bitmask capacity in 64-bit words (covers up to 256 upfront relations with zero heap allocation).
const INLINE_UPFRONT_WORDS: usize = 4_usize;

/// Whether `rel` must be populated before `Screen::checks` rather than filled lazily on first demand.
///
/// Language-provided file-scoped semantic relations (`FactForm::Filled`, `RowScope::File`, non-Engine,
/// covered by the walk) are NEVER upfront: cheap syntax witnesses run first in `Screen::checks` and
/// semantic relations fill lazily only when a surviving rule reaches them.
#[must_use = "Check upfront eligibility before eagerly filling a catalog relation."]
pub(crate) fn is_upfront_relation(
    catalog: &CatalogSnapshot,
    walk: &LanguageWalkSnapshot,
    rel: Relation,
) -> Presence {
    let eligible = matches!(catalog.fact_form(rel), Some(FactForm::NodeTable(_)))
        || walk.absent_coverage.contains(&rel)
        || catalog.engine_kind(rel).is_some()
        || catalog.scope_of(rel) == RowScope::Project;
    if eligible {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Precomputes the per-binding bitmask over upfront-eligible non-semantic relations once per group during `share`.
#[must_use = "Store the built UpfrontRelationIndex on PreparedGroup for zero-allocation upfront relation collection."]
pub(crate) fn build_upfront_relation_index(
    catalog: &CatalogSnapshot,
    walk: &LanguageWalkSnapshot,
    bound: &ryo_programs::BoundPrograms,
    binding_count: Count,
) -> UpfrontRelationIndex {
    let count = usize::from(binding_count);
    let mut eligible_set = BTreeSet::new();
    for dense_idx in 0_usize..count {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let Ok(gate) = ryo_programs::gate_reads(bound, binding_num) else {
            continue;
        };
        for filled in gate.gate_filled {
            if is_upfront_relation(catalog, walk, filled.relation) == Presence::Present {
                let _inserted = eligible_set.insert(filled.relation);
            }
        }
    }
    let relations: Box<[Relation]> = eligible_set.into_iter().collect();
    if relations.is_empty() || count == 0_usize {
        return UpfrontRelationIndex {
            state: UpfrontIndexState::Built,
            relations,
            words_per_binding: Count::from(0_usize),
            bits: Box::new([]),
        };
    }
    let words_per_binding = relations.len().div_ceil(64_usize);
    let mut bits = vec![UpfrontMaskWord(0_u64); count.saturating_mul(words_per_binding)];
    for dense_idx in 0_usize..count {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let Ok(gate) = ryo_programs::gate_reads(bound, binding_num) else {
            continue;
        };
        let base = dense_idx.saturating_mul(words_per_binding);
        for filled in gate.gate_filled {
            if let Ok(pos) = relations.binary_search(&filled.relation)
                && let Some(slot) = bits.get_mut(base.saturating_add(pos / 64_usize))
            {
                slot.0 |= 1_u64 << (pos % 64_usize);
            }
        }
    }
    UpfrontRelationIndex {
        state: UpfrontIndexState::Built,
        relations,
        words_per_binding: Count::from(words_per_binding),
        bits: bits.into_boxed_slice(),
    }
}

/// Emits every upfront-eligible relation whose bit is set in `words` into `upfront`.
fn emit_upfront_bits(
    relations: &[Relation],
    words: &[UpfrontMaskWord],
    upfront: &mut Vec<Relation>,
) {
    for (word_idx, &initial_word) in words.iter().enumerate() {
        let mut word = initial_word.0;
        while word != 0_u64 {
            let bit = usize::try_from(word.trailing_zeros()).unwrap_or(0_usize);
            let rel_idx = word_idx.saturating_mul(64_usize).saturating_add(bit);
            if let Some(&rel) = relations.get(rel_idx) {
                upfront.push(rel);
            }
            word &= word.wrapping_sub(1_u64);
        }
    }
}

/// Unions the precomputed upfront bitmasks for all non-`Skip` bindings into `target`.
fn union_upfront_masks(
    index: &UpfrontRelationIndex,
    binding_nums: &[BindingNumber],
    verdicts: &[Verdict],
    target: &mut [UpfrontMaskWord],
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

/// Collects non-semantic catalog relations that must be populated before the checks pass runs.
///
/// Covered language-provided file-scoped semantic relations are never collected here; they fill
/// lazily on first demand inside `Screen::checks` or operator evaluation after syntax witnesses run.
#[must_use = "Fill every returned catalog relation before invoking Screen::checks."]
pub(crate) fn collect_upfront_relations(
    catalog: &CatalogSnapshot,
    group: &PreparedGroup,
    binding_nums: &[BindingNumber],
    verdicts: &[Verdict],
) -> Vec<Relation> {
    let mut upfront = Vec::new();
    let index = &group.upfront_index;
    if index.state == UpfrontIndexState::Built {
        let wpb = usize::from(index.words_per_binding);
        if wpb == 0_usize {
            return upfront;
        }
        if wpb <= INLINE_UPFRONT_WORDS {
            let mut union = [UpfrontMaskWord(0_u64); INLINE_UPFRONT_WORDS];
            if let Some(active) = union.get_mut(..wpb) {
                union_upfront_masks(index, binding_nums, verdicts, active);
                emit_upfront_bits(&index.relations, active, &mut upfront);
            }
        } else {
            let mut union = vec![UpfrontMaskWord(0_u64); wpb];
            union_upfront_masks(index, binding_nums, verdicts, &mut union);
            emit_upfront_bits(&index.relations, &union, &mut upfront);
        }
        return upfront;
    }
    let mut seen: FxHashSet<Relation> = FxHashSet::default();
    for (&verdict, &binding_num) in verdicts.iter().zip(binding_nums.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let Ok(gate) = ryo_programs::gate_reads(&group.bound, binding_num) else {
            continue;
        };
        for filled in gate.gate_filled {
            let rel = filled.relation;
            if is_upfront_relation(catalog, &group.walk, rel) == Presence::Present
                && seen.insert(rel)
            {
                upfront.push(rel);
            }
        }
    }
    upfront
}

/// Populates one project-scope witness relation into `worker_group.fact_cache` if `Known`.
fn fill_project_witness<S, P, O, I>(
    catalog: &CatalogSnapshot,
    rel: Relation,
    entries: &[GroupRuleEntry],
    file: &ScanFile<'_, P, O>,
    worker_group: &mut GroupWorkerState<S>,
) where
    I: instrumentation::Instruments,
    S: Tables,
    P: ProjectTables<I>,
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

/// Returns `Presence::Present` iff `peer_slot` can safely be copied into `target_key`'s group
/// without under-filling any column required by `target_key`.
fn peer_slot_covers_target<H, T>(
    shared: &FrozenScan<'_, H>,
    target_key: GroupKey,
    peer_key: GroupKey,
    rel: Relation,
    peer_slot: &RelationSlot<T>,
) -> Presence {
    if !matches!(peer_slot, RelationSlot::Table(_)) {
        return Presence::Present;
    }
    let Some(target_group) = shared.state().groups.get(&target_key) else {
        return Presence::Present;
    };
    let Some(peer_group) = shared.state().groups.get(&peer_key) else {
        return Presence::Absent;
    };
    let catalog = &shared.state().catalog;
    let needed = group_whole_demand(&target_group.bound, catalog, rel);
    let filled = group_whole_demand(&peer_group.bound, catalog, rel);
    demand_covers(&filled, &needed)
}

/// Index the relations needed before group screening.
#[derive(Debug)]
pub(crate) struct UpfrontIndexer<I> {
    /// Measuring adapter supplied at construction.
    instruments: I,
}

impl<I> UpfrontIndexer<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the scan service is built.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Index the relations needed before group screening.
    pub(crate) fn build(
        &self,
        catalog: &CatalogSnapshot,
        walk: &LanguageWalkSnapshot,
        bound: &ryo_programs::BoundPrograms,
        binding_count: Count,
    ) -> UpfrontRelationIndex {
        self.instruments
            .measure(crate::scan::types::ScanPoint::ShareUpfront.into(), || {
                build_upfront_relation_index(catalog, walk, bound, binding_count)
            })
    }
}

/// Bind spelling translation for this worker's file relations.
#[derive(Debug)]
pub(crate) struct UpfrontWords<D, Tab, Lookup> {
    /// Fill operator inputs.
    pub(crate) catalog: CatalogWords<D, Tab, Lookup>,
}
impl<
    D: ryo_symbols::intern::interface::InternServicePort,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> UpfrontWords<D, Tab, Lookup>
{
    /// Install the selected dictionary operations once.
    pub(crate) fn new(dictionaries: D, table: Tab, lookup: Lookup) -> Self {
        Self {
            catalog: CatalogWords::new(dictionaries, table, lookup),
        }
    }
    /// Copies any already-filled catalog or engine relations from peer groups sharing the same
    /// `(file, language)` into `target_key`'s fact cache so no relation is filled twice per file.
    pub(crate) fn sync_group_fact_cache<S, H>(
        &self,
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
                if peer_slot_covers_target(shared, target_key, peer_key, rel, peer_slot)
                    == Presence::Absent
                {
                    continue;
                }
                let shape = catalog.shape(rel).unwrap_or(&empty_shape);
                let src_absent = shared
                    .state()
                    .groups
                    .get(&peer_key)
                    .map_or(AbsentWord::Missing, |group| group.absent);
                if peer.fact_cache.coverage(rel) == RelationCoverage::Partial {
                    let mut rel_partials = Vec::new();
                    let _added = peer.fact_cache.extend_partials_for(rel, &mut rel_partials);
                    for partial in rel_partials {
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
                        let tbl = self.catalog.relations.copy_table_across_groups(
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
                        let prepared =
                            ryo_operators::run::service::prepare(&mut target.buffers, shape);
                        let empty = ryo_operators::run::service::write(
                            &mut target.buffers,
                            &prepared,
                            RowCount::from(0_usize),
                        )
                        .finish();
                        RelationSlot::Absent(empty)
                    }
                    RelationSlot::Refused(err) => {
                        if peer.fact_cache.lazy_failed_snapshot().contains(&rel) {
                            target.fact_cache.record_lazy_failure(rel);
                        }
                        RelationSlot::Refused(err.clone())
                    }
                };
                if let Some(cell) = target.fact_cache.slot(ord) {
                    let _set = cell.set(copied);
                }
                break;
            }
        }
        let _old = groups.insert(target_key, target);
    }
    /// Populates one engine filesystem relation into `worker_group.fact_cache` if not already filled.
    fn fill_engine_if_absent<S, P, O>(
        &self,
        ctx: &UpfrontFillContext<'_, P, O>,
        rel: Relation,
        engine_kind: EngineRelationKind,
        worker_group: &mut GroupWorkerState<S>,
    ) where
        S: Tables,
    {
        let ord = ctx.catalog.number_of(rel);
        if worker_group
            .fact_cache
            .slot(ord)
            .and_then(OnceCell::get)
            .is_some()
        {
            return;
        }
        let res = self.catalog.relations.fill_engine_relation(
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
    }
    /// Fills deferred tail-only engine or project-witness relations after `Screen::checks` ONLY for
    /// bindings that survived with `Verdict::Run` or `Verdict::Absent`.
    ///
    /// Language-provided catalog relations remain lazy inside `PlanInputs::fill` and are never
    /// filled here.
    pub(crate) fn fill_surviving_tail_engine_and_project<S, P, O, I>(
        &self,
        ctx: &UpfrontFillContext<'_, P, O>,
        worker_group: &mut GroupWorkerState<S>,
    ) where
        I: instrumentation::Instruments,
        S: Tables,
        P: ProjectTables<I>,
    {
        let mut seen: FxHashSet<Relation> = FxHashSet::default();
        for (&verdict, &binding_num) in ctx.verdicts.iter().zip(ctx.binding_nums.iter()) {
            if !matches!(verdict, Verdict::Run | Verdict::Absent) {
                continue;
            }
            let Ok(gate) = ryo_programs::gate_reads(&ctx.group.bound, binding_num) else {
                continue;
            };
            for filled in gate.tail_filled {
                let rel = filled.relation;
                if !seen.insert(rel) {
                    continue;
                }
                if let Some(engine_kind) = ctx.catalog.engine_kind(rel) {
                    self.fill_engine_if_absent(ctx, rel, engine_kind, worker_group);
                } else if ctx.catalog.scope_of(rel) == RowScope::Project {
                    let ord = ctx.catalog.number_of(rel);
                    if worker_group
                        .fact_cache
                        .slot(ord)
                        .and_then(OnceCell::get)
                        .is_none()
                    {
                        fill_project_witness(ctx.catalog, rel, ctx.entries, ctx.file, worker_group);
                    }
                } else {
                    // Provider-filled tail relations fill lazily on first operator demand.
                }
            }
        }
    }
    /// Fills all up-front engine, project witness, and language-provided catalog relations for one group.
    pub(crate) fn fill_group_upfront<S, P, O, F, I>(
        &self,
        ctx: &UpfrontFillContext<'_, P, O>,
        lent_file: Option<&mut LentWalk<'_, '_, F>>,
        worker_group: &mut GroupWorkerState<S>,
    ) where
        I: instrumentation::Instruments,
        S: Tables,
        P: ProjectTables<I>,
        F: FactAccess,
    {
        let upfront =
            collect_upfront_relations(ctx.catalog, ctx.group, ctx.binding_nums, ctx.verdicts);
        let mut provider_fills = Vec::new();
        for rel in upfront {
            if let Some(engine_kind) = ctx.catalog.engine_kind(rel) {
                self.fill_engine_if_absent(ctx, rel, engine_kind, worker_group);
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
                elements: Count::from(usize::from(
                    ryo_tree::tree_read::types::FileSummary::from(num_file.tree).elements,
                )),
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
                let demand = group_whole_demand(&ctx.group.bound, ctx.catalog, rel);
                let fill_req = CatalogFillRequest {
                    catalog: ctx.catalog,
                    relation: rel,
                    demand: &demand,
                    provider: &provider,
                    facts: &worker_group.fact_cache,
                    timing: FillTiming::Eager,
                };
                let _res = self.catalog.fill_catalog_relation::<S, F>(
                    &fill_req,
                    &mut worker_group.buffers,
                    &mut worker_group.dictionary,
                );
            }
            worker_group.file_word_cache = word_cache_cell.into_inner();
        }
    }
}
