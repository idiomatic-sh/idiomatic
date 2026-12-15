//! Resolve and intern file selections for each worker before scanning.
//! Unioning, covering, and resolving whole-relation [`Demand`] values before filling shared
//! per-file `FileFactCache` slots so partial-column optimizations work without under-filling
//! shared tables or caching key-narrowed rows.

use crate::scan::concepts::answers::types::AnswerText;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::{
    FileDemand, FrozenScan, GroupKey, InitialRefusal, PreparedGroup, ScanScratchCore, SelectionKey,
};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{EnabledRules, FileLanguage, HostSource, ScanOutcome, ScanPoint};
use crate::screen::concepts::screen_plan::interface::ScreenPlan as _;
use rustc_hash::FxHashMap;
use ryo_language::FileRelation;
use ryo_operators::{ColumnSet, Demand};
use ryo_plan::{lower::types::BindingNumber, partition::types::RuleCut};
use ryo_programs::TreeNeed;
use ryo_programs::{BoundPrograms, InputSource};
use ryo_relations::catalog::types::Relation;
use ryo_table::{table::{schema::ColumnNumber, types::Count}, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::collections::{BTreeMap, hash_map::Entry};

/// Internal whole-relation demand summary for one `BoundPrograms` group before fallback widening.
enum GroupDemand<'a> {
    /// No demand entry in the group referenced `InputSource::Filled(target)`.
    Unknown,
    /// At least one entry referenced `target`, and all of them requested `Demand::Exists`.
    Exists,
    /// Union of column sets required by entries in the group (already widened to all columns if
    /// any entry carried `Demand::Key`).
    Columns(Cow<'a, Demand>),
}

/// Appends any column in `extra` not already present in `acc`.
fn extend_unique_columns(acc: &mut Vec<ColumnNumber>, extra: &[ColumnNumber]) {
    for &col in extra {
        if !acc.contains(&col) {
            acc.push(col);
        }
    }
}

/// Builds a full-width [`Demand::Columns`] covering every column of `target` in `catalog` (or
/// [`Demand::Exists`] if `target` has zero columns).
#[must_use = "Pass the full-width Demand into CatalogFillRequest."]
pub(crate) fn full_columns(catalog: &CatalogSnapshot, target: Relation) -> Demand {
    let width = catalog.kinds(target).len();
    if width == 0_usize {
        return Demand::Exists;
    }
    let cols: Box<[ColumnNumber]> = (0_usize..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Ensures a whole-relation cache fill never receives [`Demand::Key`] row narrowing by widening
/// any keyed demand to [`full_columns`].
#[must_use = "Pass the widened Demand into FactAccess::fill."]
pub(crate) fn safe_whole_demand<'a>(
    catalog: &CatalogSnapshot,
    target: Relation,
    demand: &'a Demand,
) -> Cow<'a, Demand> {
    match demand {
        Demand::Key { .. } => Cow::Owned(full_columns(catalog, target)),
        Demand::Columns(_) | Demand::Exists => Cow::Borrowed(demand),
    }
}

/// Reports whether a table filled under `filled` supplies every column required by `needed`.
#[must_use = "Only copy a peer group's cached table when its filled Demand covers the target group."]
pub(crate) fn demand_covers(filled: &Demand, needed: &Demand) -> Presence {
    match needed {
        Demand::Exists => Presence::Present,
        Demand::Columns(needed_cols) => match filled {
            Demand::Columns(filled_cols)
                if needed_cols.0.iter().all(|col| filled_cols.0.contains(col)) =>
            {
                Presence::Present
            }
            Demand::Columns(_) | Demand::Exists | Demand::Key { .. } => Presence::Absent,
        },
        Demand::Key { .. } => Presence::Absent,
    }
}

/// Collects the raw whole-relation demand summary across all `RelationInput`s in `bound` that
/// resolve to `InputSource::Filled(target)`.
fn collect_group_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
) -> GroupDemand<'a> {
    let mut saw_match = Presence::Absent;
    let mut borrowed: Option<&'a Demand> = None;
    let mut merged: Option<Vec<ColumnNumber>> = None;

    for entry in ryo_operators::prepare::service::demands(ryo_programs::bound_plan(bound)) {
        if ryo_programs::input(bound, entry.input) != InputSource::Filled(target) {
            continue;
        }
        saw_match = Presence::Present;
        match &entry.demand {
            // `Demand::Key` narrows rows, not columns — widen to all columns of `target`.
            Demand::Key { .. } => {
                return GroupDemand::Columns(Cow::Owned(full_columns(catalog, target)));
            }
            Demand::Exists => {}
            Demand::Columns(cols) => {
                if let Some(acc) = merged.as_mut() {
                    extend_unique_columns(acc, &cols.0);
                } else if let Some(Demand::Columns(first_cols)) = borrowed {
                    if !cols.0.iter().all(|col| first_cols.0.contains(col)) {
                        let mut acc = first_cols.0.to_vec();
                        extend_unique_columns(&mut acc, &cols.0);
                        merged = Some(acc);
                    }
                } else {
                    borrowed = Some(&entry.demand);
                }
            }
        }
    }

    if let Some(acc) = merged {
        GroupDemand::Columns(Cow::Owned(Demand::Columns(ColumnSet(
            acc.into_boxed_slice(),
        ))))
    } else if let Some(first) = borrowed {
        GroupDemand::Columns(Cow::Borrowed(first))
    } else if saw_match == Presence::Present {
        GroupDemand::Exists
    } else {
        GroupDemand::Unknown
    }
}

/// Computes the union of whole-relation column demands across all `RelationInput`s in `bound`
/// that resolve to `target`, widening to [`full_columns`] when no entry matches (unknown) or any
/// entry carries [`Demand::Key`].
#[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
pub(crate) fn group_whole_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
) -> Cow<'a, Demand> {
    match collect_group_demand(bound, catalog, target) {
        GroupDemand::Columns(demand) => demand,
        GroupDemand::Exists => Cow::Borrowed(&Demand::Exists),
        GroupDemand::Unknown => Cow::Owned(full_columns(catalog, target)),
    }
}

/// Resolves the whole-relation [`Demand`] to pass to `FactSource::fill` when populating the shared
/// `FileFactCache` slot for `target`.
///
/// - Widens any [`Demand::Key`] (incoming or in `bound`) to [`full_columns`] so the shared cache
///   never holds key-narrowed rows or missing non-key columns.
/// - Unions `incoming` column requirements with the group's demands so multiple rules reading
///   different column subsets of the same relation in one file never under-fill the cached table.
#[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
pub(crate) fn resolve_whole_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
    incoming: &'a Demand,
) -> Cow<'a, Demand> {
    if matches!(incoming, Demand::Key { .. }) {
        return Cow::Owned(full_columns(catalog, target));
    }
    let group = collect_group_demand(bound, catalog, target);
    let Demand::Columns(extra) = incoming else {
        return match group {
            GroupDemand::Columns(demand) => demand,
            GroupDemand::Exists => Cow::Borrowed(&Demand::Exists),
            GroupDemand::Unknown => Cow::Owned(full_columns(catalog, target)),
        };
    };
    match group {
        GroupDemand::Columns(Cow::Borrowed(demand @ Demand::Columns(group_cols))) => {
            if extra.0.iter().all(|col| group_cols.0.contains(col)) {
                Cow::Borrowed(demand)
            } else {
                let mut merged = group_cols.0.to_vec();
                extend_unique_columns(&mut merged, &extra.0);
                Cow::Owned(Demand::Columns(ColumnSet(merged.into_boxed_slice())))
            }
        }
        GroupDemand::Columns(Cow::Owned(Demand::Columns(group_cols))) => {
            if extra.0.iter().all(|col| group_cols.0.contains(col)) {
                Cow::Owned(Demand::Columns(group_cols))
            } else {
                let mut merged = group_cols.0.into_vec();
                extend_unique_columns(&mut merged, &extra.0);
                Cow::Owned(Demand::Columns(ColumnSet(merged.into_boxed_slice())))
            }
        }
        GroupDemand::Unknown | GroupDemand::Exists | GroupDemand::Columns(_) => {
            Cow::Borrowed(incoming)
        }
    }
}

/// Mutable accumulator passed while folding runnable binding demands for one file selection.
struct DemandAccumulator {
    /// Named schemas declared by the active language, keyed by relation name.
    named_by_name: BTreeMap<AnswerText, &'static FileRelation>,
    /// Named schemas declared only by other registered languages, keyed by relation name.
    absent_by_name: BTreeMap<AnswerText, &'static FileRelation>,
    /// Output per-file demand under construction.
    demand: FileDemand,
}

/// Accumulates one runnable binding's relation, named, and tree demands into `accum`.
fn accumulate_binding_demand<H, I>(
    shared: &FrozenScan<'_, H, I>,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    lang_decls: &'static [FileRelation],
    accum: &mut DemandAccumulator,
) -> Result<(), BindingRefusal>
where
    I: instrumentation::Instruments,
{
    let reads = ryo_programs::reads(&group.bound, binding_num)
        .map_err(|err| BindingRefusal::from(err.to_string()))?;
    accum.demand.has_plan = Presence::Present;
    if matches!(
        ryo_programs::bound_cut(&group.bound, binding_num),
        RuleCut::Split(_)
    ) {
        accum.demand.has_cut = Presence::Present;
    }
    for decl_name in &reads.declared {
        if let Some(schema) = lang_decls
            .iter()
            .find(|candidate| <&str>::from(candidate.name) == decl_name.as_ref())
        {
            let key = AnswerText::from(<&str>::from(schema.name).to_owned());
            let _old = accum.named_by_name.insert(key, schema);
            accum.demand.needs_native = Presence::Present;
        } else if let Some(schema) = shared
            .state()
            .languages
            .iter()
            .flat_map(|lang| lang.connection.walk().named_declarations())
            .find(|candidate| <&str>::from(candidate.name) == decl_name.as_ref())
        {
            let key = AnswerText::from(<&str>::from(schema.name).to_owned());
            let _old = accum.absent_by_name.insert(key, schema);
        } else {
            // Declared relation is unknown to all registered languages; nothing to materialize.
        }
    }
    for &need in &reads.tree {
        match need {
            TreeNeed::Fields => accum.demand.needs_fields = Presence::Present,
            TreeNeed::Render => accum.demand.needs_native = Presence::Present,
            TreeNeed::Words => {}
        }
    }
    let gate_tree = ryo_programs::gate_reads(&group.bound, binding_num)
        .map_or(reads.tree.as_ref(), |gate| gate.gate_tree);
    for &need in gate_tree
        .iter()
        .chain(group.screens.tree_needs(binding_num).iter())
    {
        match need {
            TreeNeed::Fields => accum.demand.needs_fields = Presence::Present,
            TreeNeed::Words => accum.demand.needs_words = Presence::Present,
            TreeNeed::Render => accum.demand.needs_native = Presence::Present,
        }
    }
    Ok(())
}

/// Resolved prepared group and dense binding ordinal for demand accumulation.
struct ResolvedBinding<'s> {
    /// Owning prepared group.
    group: &'s PreparedGroup,
    /// Dense per-group binding ordinal.
    binding: BindingNumber,
}

/// Resolves one enabled binding into its [`ResolvedBinding`] or a [`FileRefusal`].
fn resolve_binding_for_demand<'s, H, I>(
    shared: &'s FrozenScan<'s, H, I>,
    host_refusals: &BTreeMap<HostSource, FileRefusal>,
    language: FileLanguage,
    binding: BindingPlace,
) -> Result<ResolvedBinding<'s>, FileRefusal>
where
    I: instrumentation::Instruments,
{
    let binding_spec = shared
        .state()
        .bindings
        .get(usize::from(binding.0))
        .ok_or_else(|| {
            FileRefusal::Unbound(BindingRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned()))
        })?;
    if let Some(refusal) = binding_spec
        .hosted
        .iter()
        .find_map(|src| host_refusals.get(src).cloned())
    {
        return Err(refusal);
    }
    let group_key = GroupKey {
        load: binding_spec.load,
        language,
    };
    let group = shared.state().groups.get(&group_key).ok_or_else(|| {
        FileRefusal::Unbound(BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))
    })?;
    if let Some(refusal) = group.refusals.get(&binding) {
        return Err(FileRefusal::Unbound(refusal.clone()));
    }
    let &binding_num = group.place_to_binding.get(&binding).ok_or_else(|| {
        FileRefusal::Unbound(BindingRefusal::from(MSG_BINDING_MISSING.to_owned()))
    })?;
    Ok(ResolvedBinding {
        group,
        binding: binding_num,
    })
}

/// Computes the per-file [`FileDemand`] for one selection of enabled bindings against `shared`.
#[must_use = "Inspect FileDemand to determine whether to lend the file and what relations to request."]
pub(crate) fn compute_file_demand<H, I>(
    shared: &FrozenScan<'_, H, I>,
    host_refusals: &BTreeMap<HostSource, FileRefusal>,
    language: FileLanguage,
    rules: EnabledRules<'_>,
) -> FileDemand
where
    I: instrumentation::Instruments,
{
    let mut accum = DemandAccumulator {
        named_by_name: BTreeMap::new(),
        absent_by_name: BTreeMap::new(),
        demand: FileDemand::default(),
    };
    let lang_decls: &'static [FileRelation] = match language {
        FileLanguage::Claimed(lang_num) => shared
            .state()
            .languages
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .map_or(&[], |lang| lang.connection.walk().named_declarations()),
        FileLanguage::Unclaimed => &[],
    };

    for (rule_idx, enabled) in rules.rules.iter().enumerate() {
        let is_cut = if shared.state().cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let resolved = resolve_binding_for_demand(shared, host_refusals, language, enabled.binding)
            .and_then(|found| {
                accumulate_binding_demand(
                    shared,
                    found.group,
                    found.binding,
                    lang_decls,
                    &mut accum,
                )
                .map_err(FileRefusal::Unbound)
            });
        if let Err(refusal) = resolved {
            accum.demand.initial_refusals.push(InitialRefusal {
                rule_index: Count::from(rule_idx),
                binding: enabled.binding,
                is_cut,
                refusal,
            });
        }
    }
    accum.demand.named = accum.named_by_name.into_values().collect();
    accum.demand.absent_named = accum.absent_by_name.into_values().collect();
    accum.demand
}

/// Resolves and interns one worker's per-file selection demand.
pub(crate) struct FileDemandService<I> {
    /// Measuring adapter selected by the scan service.
    instruments: I,
}

impl<I> FileDemandService<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the scan service is constructed.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Resolves per-file demand, interning by `(language, selection)` and borrowing directly without
    /// cloning on cache hit.
    #[must_use = "Use the borrowed FileDemand to drive the file visit."]
    pub(crate) fn resolve_file_demand<'a, S, L, H, K>(
        &self,
        common_demands: &'a mut FxHashMap<SelectionKey, FileDemand>,
        core: &ScanScratchCore<'_, S, L, H, K>,
        language: FileLanguage,
        rules: EnabledRules<'_>,
    ) -> &'a FileDemand
    where
        S: Tables,
        K: instrumentation::Instruments,
    {
        let point = ScanPoint::ScanDemand.into();
        let start = self.instruments.enter(point);

        let key = SelectionKey {
            language,
            selection: rules.selection,
        };

        let (demand, outcome) = match common_demands.entry(key) {
            Entry::Occupied(entry) => (entry.into_mut(), ScanOutcome::Reused),
            Entry::Vacant(entry) => (
                entry.insert(compute_file_demand(
                    core.shared,
                    &core.host_refusals,
                    language,
                    rules,
                )),
                ScanOutcome::Computed,
            ),
        };
        self.instruments.leave(start, &[]);
        self.instruments.outcome(point, outcome.into());
        demand
    }
}
