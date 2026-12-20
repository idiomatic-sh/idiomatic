//! Up-front relation collection and filling executed between `Screen::contents` and `Screen::checks`.
use super::interface::{GroupFillServicePort, GroupSyncServicePort};
use super::types::{FillStage, UpfrontFillContext};
use crate::project_tables::interface::WitnessServicePort;
use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CapturedShape, CatalogView};
use crate::scan::concepts::file_inputs::interface::{
    CatalogFillServicePort as _, FileCacheServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::FailedRelations;
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, GroupCopyServicePort as _, RelationWriteServicePort as _,
};
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_operators::run::interface::RunServicePort;
use ryo_programs::bind::types::BoundGateReadsView;

use super::types::UpfrontRelations;
use crate::answers::types::AbsentWord;
use crate::completeness::types::RulePartials;
use crate::demand::interface::DemandServicePort as _;
use crate::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, UpfrontIndexState, UpfrontMaskWord,
    UpfrontRelationIndex,
};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::concepts::file_inputs::types::{
    CatalogFillRequest, FillTiming, LentProvider, RelationCoverage, RelationSlot,
};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, EngineFillPartial, EngineFillRequest, EngineRelationKind, ExtentBounds,
    GroupTableCopy,
};
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, LanguageWalkSnapshot, ScanPoint};
use crate::screen::types::Verdict;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::{FactForm, Relation, RowScope};
use ryo_relations::description::types::RelationName;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileSummary, Presence};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

/// Stack-resident bitmask capacity in 64-bit words (covers up to 256 upfront relations with zero heap allocation).
const INLINE_UPFRONT_WORDS: usize = 4_usize;

/// Whether `rel` must be populated before `Screen::checks` rather than filled lazily on first demand.
///
/// Language-provided file-scoped semantic relations (`FactForm::Filled`, `RowScope::File`, non-Engine,
/// covered by the walk) are NEVER upfront: cheap syntax witnesses run first in `Screen::checks` and
/// semantic relations fill lazily only when a surviving rule reaches them.
#[must_use = "Check upfront eligibility before eagerly filling a catalog relation."]
fn is_upfront_relation(
    catalog: &CatalogSnapshot,
    walk: &LanguageWalkSnapshot,
    rel: Relation,
) -> Presence {
    let eligible = matches!(
        CatalogView::from((catalog, rel)).fact_form,
        Some(FactForm::NodeTable(_))
    ) || walk.absent_coverage.contains(&rel)
        || CatalogView::from((catalog, rel)).engine_kind.is_some()
        || CatalogView::from((catalog, rel)).scope == RowScope::Project;
    if eligible {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Precomputes the per-binding bitmask over upfront-eligible non-semantic relations once per group during `share`.
#[must_use = "Store the built UpfrontRelationIndex on PreparedGroup for zero-allocation upfront relation collection."]
fn build_upfront_relation_index(
    catalog: &CatalogSnapshot,
    walk: &LanguageWalkSnapshot,
    bound: &BoundPrograms,
    binding_count: Count,
) -> UpfrontRelationIndex {
    let count = usize::from(binding_count);
    let mut eligible_set = BTreeSet::new();
    for dense_idx in 0_usize..count {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let Ok(gate) = BoundGateReadsView::from((bound, binding_num)).0 else {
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
        let Ok(gate) = BoundGateReadsView::from((bound, binding_num)).0 else {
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
fn collect_upfront_relations(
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
        let Ok(gate) = BoundGateReadsView::from((&group.bound, binding_num)).0 else {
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
/// Resolve the reserved word from the group that owns it.
fn absent_word(groups: &BTreeMap<GroupKey, PreparedGroup>, key: GroupKey) -> AbsentWord {
    groups
        .get(&key)
        .map_or(AbsentWord::Missing, |group| group.absent)
}
/// File inputs bound to the recorder used when building group indices.
#[derive(Clone, Debug)]
pub(super) struct UpfrontFillService<W, I> {
    /// Services for relation slots and partial reads.
    catalog: W,
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}
impl<W, I: Instruments> UpfrontFillService<W, I> {
    /// Keep the selected collaborators for this worker’s lifetime.
    pub(super) const fn new(words: W, instruments: I) -> Self {
        Self {
            catalog: words,
            instruments,
        }
    }
}
impl<W: FileInputsServicePort, I: Instruments> UpfrontFillServicePort for UpfrontFillService<W, I> {
    type Words = W;
    type Instruments = I;
    fn words(&self) -> &Self::Words {
        &self.catalog
    }
    fn collect_upfront_relations(
        &self,
        catalog: &CatalogSnapshot,
        group: &PreparedGroup,
        binding_nums: &[BindingNumber],
        verdicts: &[Verdict],
    ) -> UpfrontRelations {
        UpfrontRelations(collect_upfront_relations(
            catalog,
            group,
            binding_nums,
            verdicts,
        ))
    }
    type Sync<'a, 's, S, R>
        = GroupSyncWriter<'a, 's, Self, S, R>
    where
        Self: 'a,
        's: 'a,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a;
    type Fill<'a, 'l, 'f, S, R, P, F>
        = GroupFillWriter<'a, 'l, 'f, Self, S, R, P, F>
    where
        Self: 'a,
        'l: 'a,
        'f: 'l,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a,
        P: ProjectTablesServicePort<Self::Instruments> + 'a,
        F: FactAccess + 'l;
    fn build(
        &self,
        catalog: &CatalogSnapshot,
        walk: &LanguageWalkSnapshot,
        bound: &BoundPrograms,
        binding_count: Count,
    ) -> UpfrontRelationIndex {
        self.instruments
            .measure(ScanPoint::ShareUpfront.into(), || {
                build_upfront_relation_index(catalog, walk, bound, binding_count)
            })
    }
}

/// Exclusive borrow of this group's worker state.
pub(super) struct GroupSyncWriter<'a, 's, Policy, S, R>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Policy chosen when the worker opened.
    policy: &'a Policy,
    /// Immutable group metadata prepared at open.
    shared: &'a FrozenScan<'s>,
    /// Read handle for tables shared between groups.
    reader_store: &'a S,
    /// Local groups whose relation slots may be synchronized.
    groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S, R>>,
}
impl<'a, 's, Policy, S, R> GroupSyncWriter<'a, 's, Policy, S, R>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(
        policy: &'a Policy,
        shared: &'a FrozenScan<'s>,
        reader_store: &'a S,
        groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S, R>>,
    ) -> Self {
        Self {
            policy,
            shared,
            reader_store,
            groups,
        }
    }
}
impl<'a, 's, Policy, S, R>
    From<(
        &'a Policy,
        &'a FrozenScan<'s>,
        &'a S,
        &'a mut BTreeMap<GroupKey, GroupWorkerState<S, R>>,
    )> for GroupSyncWriter<'a, 's, Policy, S, R>
where
    S: Tables,
    R: RunServicePort<S>,
{
    fn from(
        (policy, shared, reader_store, groups): (
            &'a Policy,
            &'a FrozenScan<'s>,
            &'a S,
            &'a mut BTreeMap<GroupKey, GroupWorkerState<S, R>>,
        ),
    ) -> Self {
        Self::with(policy, shared, reader_store, groups)
    }
}
/// Exclusive borrow of this group's worker state.
pub(super) struct GroupFillWriter<'a, 'l, 'f, Policy, S, R, P, F>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Policy chosen when the worker opened.
    policy: &'a Policy,
    /// Rule entries and source extent for this pass.
    ctx: &'a UpfrontFillContext<'a>,
    /// Suppliers in project layout order.
    projects: &'a [P],
    /// Worker that owns the destination slots.
    worker_group: &'a mut GroupWorkerState<S, R>,
    /// Optional file model borrowed for screening.
    lend: &'a mut FileLend<'l, 'f, F>,
}
impl<'a, 'l, 'f, Policy, S, R, P, F> GroupFillWriter<'a, 'l, 'f, Policy, S, R, P, F>
where
    S: Tables,
    R: RunServicePort<S>,
{
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(
        policy: &'a Policy,
        ctx: &'a UpfrontFillContext<'a>,
        projects: &'a [P],
        worker_group: &'a mut GroupWorkerState<S, R>,
        lend: &'a mut FileLend<'l, 'f, F>,
    ) -> Self {
        Self {
            policy,
            ctx,
            projects,
            worker_group,
            lend,
        }
    }
}
impl<'a, 'l, 'f, Policy, S, R, P, F>
    From<(
        &'a Policy,
        &'a UpfrontFillContext<'a>,
        &'a [P],
        &'a mut GroupWorkerState<S, R>,
        &'a mut FileLend<'l, 'f, F>,
    )> for GroupFillWriter<'a, 'l, 'f, Policy, S, R, P, F>
where
    S: Tables,
    R: RunServicePort<S>,
{
    fn from(
        (policy, ctx, projects, worker_group, lend): (
            &'a Policy,
            &'a UpfrontFillContext<'a>,
            &'a [P],
            &'a mut GroupWorkerState<S, R>,
            &'a mut FileLend<'l, 'f, F>,
        ),
    ) -> Self {
        Self::with(policy, ctx, projects, worker_group, lend)
    }
}
impl<Policy: UpfrontFillServicePort, S: Tables, R: RunServicePort<S>>
    GroupSyncWriter<'_, '_, Policy, S, R>
{
    /// Returns `Presence::Present` iff `peer_slot` can safely be copied into `target_key`'s group
    /// without under-filling any column required by `target_key`.
    fn peer_slot_covers_target<T>(
        &self,
        catalog: &CatalogSnapshot,
        groups: &BTreeMap<GroupKey, PreparedGroup>,
        target_key: GroupKey,
        peer_key: GroupKey,
        rel: Relation,
        peer_slot: &RelationSlot<T>,
    ) -> Presence {
        if !matches!(peer_slot, RelationSlot::Table(_)) {
            return Presence::Present;
        }
        let Some(target_group) = groups.get(&target_key) else {
            return Presence::Present;
        };
        let Some(peer_group) = groups.get(&peer_key) else {
            return Presence::Absent;
        };
        let demands = self.policy.words().demands();
        let needed = demands.group_whole_demand(&target_group.bound, (catalog, rel).into());
        let filled = demands.group_whole_demand(&peer_group.bound, (catalog, rel).into());
        demands.demand_covers(&filled, &needed)
    }
}

impl<W: FileInputsServicePort, I: Instruments, S: Tables, R: RunServicePort<S>> GroupSyncServicePort
    for GroupSyncWriter<'_, '_, UpfrontFillService<W, I>, S, R>
{
    fn sync_group_fact_cache(self, target_key: GroupKey) {
        let Some(mut target) = self.groups.remove(&target_key) else {
            return;
        };
        let catalog = &self.shared.catalog;
        let prepared_groups = &self.shared.groups;
        let dst_absent = absent_word(&prepared_groups.0, target_key);
        let empty_shape = Shape::from(Vec::new());
        for &rel in catalog.all {
            let slot = usize::from(CatalogView::from((catalog, rel)).number);
            match target.fact_cache.slots.get(slot) {
                Some(existing) if existing.get().is_none() => {}
                _ => continue,
            }
            for (&peer_key, peer) in self.groups.iter() {
                if peer_key.language != target_key.language {
                    continue;
                }
                let Some(peer_slot) = peer.fact_cache.slots.get(slot).and_then(OnceCell::get)
                else {
                    continue;
                };
                if self.peer_slot_covers_target(
                    catalog,
                    &prepared_groups.0,
                    target_key,
                    peer_key,
                    rel,
                    peer_slot,
                ) == Presence::Absent
                {
                    continue;
                }
                let shape = CapturedShape::from((catalog, rel))
                    .0
                    .unwrap_or(&empty_shape);
                let src_absent = absent_word(&prepared_groups.0, peer_key);
                if RelationCoverage::from((&peer.fact_cache, rel)) == RelationCoverage::Partial {
                    let mut rel_partials = RulePartials::default();
                    let _added = self.policy.words().extend_partials_for(
                        &peer.fact_cache,
                        rel,
                        &mut rel_partials,
                    );
                    for partial in rel_partials.0 {
                        self.policy
                            .words()
                            .record_partial(&mut target.fact_cache, rel, partial);
                    }
                }
                let copied = match peer_slot {
                    RelationSlot::Table(src_tbl) => {
                        let copy = GroupTableCopy {
                            src_table: src_tbl,
                            shape,
                            src_dict: &peer.dictionary,
                            src_absent,
                            dst_absent,
                        };
                        let tbl = <W::Relations as FileRelationsServicePort>::Copy::from((
                            self.policy.words().relations(),
                            &mut target.buffers.writes(),
                            self.reader_store,
                        ))
                        .copy_table_across_groups(&copy, &mut target.dictionary);
                        if CatalogView::from((catalog, rel)).engine_kind
                            == Some(EngineRelationKind::Line)
                        {
                            target.lines_interned = Presence::Present;
                        }
                        RelationSlot::Table(tbl)
                    }
                    RelationSlot::Absent(_) => {
                        let prepared = target.buffers.writes().prepare(shape);
                        let empty = target
                            .buffers
                            .writes()
                            .write(&prepared, RowCount::from(0_usize))
                            .finish();
                        RelationSlot::Absent(empty)
                    }
                    RelationSlot::Refused(err) => {
                        if FailedRelations::from(&peer.fact_cache).0.contains(&rel) {
                            self.policy
                                .words()
                                .record_lazy_failure(&mut target.fact_cache, rel);
                        }
                        RelationSlot::Refused(err.clone())
                    }
                };
                if let Some(destination) = target.fact_cache.slots.get(slot) {
                    let _set = destination.set(copied);
                }
                break;
            }
        }
        let _old = self.groups.insert(target_key, target);
    }
}
impl<
    Policy: UpfrontFillServicePort,
    S: Tables,
    R: RunServicePort<S>,
    P: ProjectTablesServicePort<Policy::Instruments>,
    F: FactAccess,
> GroupFillWriter<'_, '_, '_, Policy, S, R, P, F>
{
    /// Populate the selected witness only when every entry selects the same supplier.
    fn fill_project(self, rel: Relation) -> Self {
        let (ctx, projects, worker_group) = (self.ctx, self.projects, &mut *self.worker_group);
        let (entries, file, catalog) = (ctx.entries, ctx.file, ctx.catalog);
        let mut selected_idx: Option<Count> = None;
        for entry in entries {
            if let BindingLayout::Selected(idx) = entry.layout {
                match selected_idx {
                    None => selected_idx = Some(idx),
                    Some(prev) if prev == idx => {}
                    Some(_) => return self,
                }
            }
        }
        let Some(project_tables) = selected_idx.and_then(|idx| projects.get(usize::from(idx)))
        else {
            return self;
        };
        let empty_shape = Shape::from(Vec::new());
        let shape = CapturedShape::from((catalog, rel))
            .0
            .unwrap_or(&empty_shape);
        let prepared = worker_group.buffers.writes().prepare(shape);
        let mut filler = worker_group.buffers.writes().write_filled(&prepared);
        let availability = WitnessServicePort::witness(
            P::Witness::from((project_tables, &mut filler)),
            rel,
            file.path,
            file.file,
            &mut worker_group.dictionary,
        );
        if availability != WitnessAvailability::Known {
            return self;
        }
        let ord = CatalogView::from((catalog, rel)).number;
        let slot_value = match FillWriterServicePort::filled(filler) {
            Ok(validated) => {
                let table = worker_group.buffers.writes().bound(&validated);
                RelationSlot::Table(table)
            }
            Err(error) => {
                let relation = CapturedName::from((catalog, rel))
                    .0
                    .unwrap_or_else(|| RelationName::from(String::new()));
                RelationSlot::Refused(FileRefusal::Fill { relation, error })
            }
        };
        if let Some(cell) = worker_group.fact_cache.slots.get(usize::from(ord)) {
            let _set = cell.set(slot_value);
        }
        self
    }
    /// Materialize a built-in filesystem relation at most once.
    fn fill_engine(self, rel: Relation, engine_kind: EngineRelationKind) -> Self {
        let (ctx, policy, worker_group) = (self.ctx, self.policy, &mut *self.worker_group);
        let ord = CatalogView::from((ctx.catalog, rel)).number;
        if worker_group
            .fact_cache
            .slots
            .get(usize::from(ord))
            .and_then(OnceCell::get)
            .is_some()
        {
            return self;
        }
        let res = <<Policy::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Write::from((
            policy.words().relations(),
            &mut worker_group.buffers.writes(),
        ))
        .fill_engine_relation(
            ctx.catalog,
            EngineFillRequest {
                kind: engine_kind,
                relation: rel,
                file_id: ctx.file.file,
                read: ctx.file.read,
                executable: ctx.file.executable,
            },
            &mut worker_group.dictionary,
        );
        if engine_kind == EngineRelationKind::Line {
            worker_group.lines_interned = Presence::Present;
        }
        if let EngineFillPartial::Partial(part) = res.partial {
            policy
                .words()
                .record_partial(&mut worker_group.fact_cache, rel, part);
        }
        if let Some(cell) = worker_group.fact_cache.slots.get(usize::from(ord)) {
            let _set = cell.set(RelationSlot::Table(res.table));
        }
        self
    }
}
impl<
    W: FileInputsServicePort,
    I: Instruments,
    S: Tables,
    R: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    F: FactAccess,
> GroupFillServicePort for GroupFillWriter<'_, '_, '_, UpfrontFillService<W, I>, S, R, P, F>
{
    fn fill(mut self, stage: FillStage) {
        let ctx = self.ctx;
        if stage == FillStage::Tail {
            let mut seen: FxHashSet<Relation> = FxHashSet::default();
            for (&verdict, &binding_num) in ctx.verdicts.iter().zip(ctx.binding_nums.iter()) {
                if !matches!(verdict, Verdict::Run | Verdict::Absent) {
                    continue;
                }
                let Ok(gate) = BoundGateReadsView::from((&ctx.group.bound, binding_num)).0 else {
                    continue;
                };
                for filled in gate.tail_filled {
                    let rel = filled.relation;
                    if !seen.insert(rel) {
                        continue;
                    }
                    if let Some(engine_kind) = CatalogView::from((ctx.catalog, rel)).engine_kind {
                        self = self.fill_engine(rel, engine_kind);
                    } else if CatalogView::from((ctx.catalog, rel)).scope == RowScope::Project {
                        let ord = CatalogView::from((ctx.catalog, rel)).number;
                        if self
                            .worker_group
                            .fact_cache
                            .slots
                            .get(usize::from(ord))
                            .and_then(OnceCell::get)
                            .is_none()
                        {
                            self = self.fill_project(rel);
                        }
                    } else {
                        // Provider-filled tail relations fill lazily on first operator demand.
                    }
                }
            }
            return;
        }
        let upfront = UpfrontFillServicePort::collect_upfront_relations(
            self.policy,
            ctx.catalog,
            ctx.group,
            ctx.binding_nums,
            ctx.verdicts,
        );
        let mut provider_fills = Vec::new();
        for rel in upfront.0 {
            if let Some(engine_kind) = CatalogView::from((ctx.catalog, rel)).engine_kind {
                self = self.fill_engine(rel, engine_kind);
            } else if CatalogView::from((ctx.catalog, rel)).scope == RowScope::Project {
                self = self.fill_project(rel);
            } else {
                provider_fills.push(rel);
            }
        }

        let Self {
            policy,
            worker_group,
            lend,
            ..
        } = self;
        if let FileLend::Lent(num_file) = lend
            && !provider_fills.is_empty()
        {
            let bounds = ExtentBounds {
                home: ctx.file.file,
                elements: Count::from(usize::from(FileSummary::from(num_file.tree).elements)),
                bytes: ctx.source_bytes,
            };
            let mut provider = LentProvider {
                facts: num_file.facts,
                file_words: num_file.fact_words,
                language: ctx.language_name,
                bounds,
                reserved: &worker_group.reserved,
                word_cache: &mut worker_group.file_word_cache,
            };
            for rel in provider_fills {
                let demand = policy
                    .catalog
                    .demands()
                    .group_whole_demand(&ctx.group.bound, (ctx.catalog, rel).into());
                let fill_req = CatalogFillRequest {
                    catalog: ctx.catalog,
                    relation: rel,
                    demand: &demand,
                    timing: FillTiming::Eager,
                };
                let _res = W::Fill::from((
                    &policy.catalog,
                    &mut worker_group.buffers.writes(),
                    &mut provider,
                ))
                .fill_catalog_relation(
                    &fill_req,
                    (&mut worker_group.fact_cache).into(),
                    &mut worker_group.dictionary,
                );
            }
        }
    }
}
impl Debug for UpfrontFillContext<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(UpfrontFillContext))
            .field(stringify!(language_name), &self.language_name)
            .field(stringify!(source_bytes), &self.source_bytes)
            .field(stringify!(entries), &self.entries.len())
            .finish_non_exhaustive()
    }
}
