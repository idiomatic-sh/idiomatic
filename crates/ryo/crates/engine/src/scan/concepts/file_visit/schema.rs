//! Per-selection file demand computation and worker-local common-selection memoization.

use super::types::{
    FileDemand, FrozenScan, GroupKey, InitialRefusal, PreparedGroup, ScanScratchCore, SelectionKey,
};
use crate::scan::concepts::answers::types::AnswerText;
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{EnabledRules, FileLanguage, HostSource, Selection};
use rustc_hash::FxHashSet;
use ryo_language::FileRelation;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_programs::TreeNeed;
use ryo_relations::Relation;
use ryo_table::{Count, Tables};
use ryo_tree::{Locate, Presence};
use std::collections::BTreeMap;

/// Accumulates one runnable binding's relation, named, and tree demands into `demand`.
fn accumulate_binding_demand(
    group: &PreparedGroup,
    binding_num: BindingNumber,
    lang_decls: &'static [FileRelation],
    seen_relations: &mut FxHashSet<Relation>,
    named_by_name: &mut BTreeMap<AnswerText, &'static FileRelation>,
    demand: &mut FileDemand,
) -> Result<(), BindingRefusal> {
    let reads = ryo_programs::reads(&group.bound, binding_num)
        .map_err(|err| BindingRefusal::from(err.to_string()))?;
    demand.has_plan = Presence::Present;
    if matches!(
        ryo_programs::bound_cut(&group.bound, binding_num),
        RuleCut::Split(_)
    ) {
        demand.has_cut = Presence::Present;
    }
    for filled in &reads.filled {
        if seen_relations.insert(filled.relation) {
            demand.relations.push(filled.relation);
        }
    }
    for decl_name in &reads.declared {
        if let Some(schema) = lang_decls
            .iter()
            .find(|candidate| <&str>::from(candidate.name) == decl_name.as_ref())
        {
            let key = AnswerText::from(<&str>::from(schema.name).to_owned());
            let _old = named_by_name.insert(key, schema);
            demand.needs_native = Presence::Present;
        }
    }
    for &need in reads
        .tree
        .iter()
        .chain(group.screens.tree_needs(binding_num).iter())
    {
        match need {
            TreeNeed::Fields => demand.needs_fields = Presence::Present,
            TreeNeed::Words => demand.needs_words = Presence::Present,
            TreeNeed::Render => demand.needs_native = Presence::Present,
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
fn resolve_binding_for_demand<'s, S, H>(
    shared: &'s FrozenScan<'s, H>,
    host_tables: &BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    language: FileLanguage,
    binding: crate::scan::concepts::outcomes::types::BindingPlace,
) -> Result<ResolvedBinding<'s>, FileRefusal>
where
    S: Tables,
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
        .find_map(|src| match host_tables.get(src) {
            Some(Err(err)) => Some(err.clone()),
            Some(Ok(_)) | None => None,
        })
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
pub(crate) fn compute_file_demand<S, H>(
    shared: &FrozenScan<'_, H>,
    host_tables: &BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    language: FileLanguage,
    rules: EnabledRules<'_>,
) -> FileDemand
where
    S: Tables,
{
    let mut demand = FileDemand::default();
    let mut seen_relations: FxHashSet<Relation> = FxHashSet::default();
    let mut named_by_name: BTreeMap<AnswerText, &'static FileRelation> = BTreeMap::new();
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
        let resolved =
            resolve_binding_for_demand::<S, H>(shared, host_tables, language, enabled.binding)
                .and_then(|found| {
                    accumulate_binding_demand(
                        found.group,
                        found.binding,
                        lang_decls,
                        &mut seen_relations,
                        &mut named_by_name,
                        &mut demand,
                    )
                    .map_err(FileRefusal::Unbound)
                });
        if let Err(refusal) = resolved {
            demand.initial_refusals.push(InitialRefusal {
                rule_index: Count::from(rule_idx),
                binding: enabled.binding,
                is_cut,
                refusal,
            });
        }
    }
    if demand.needs_words == Presence::Present
        && let Some(syntax_tree) = shared.state().catalog.syntax_tree
        && seen_relations.insert(syntax_tree)
    {
        demand.relations.push(syntax_tree);
    }
    demand.named = named_by_name.into_values().collect();
    demand
}

/// Resolves per-file demand, caching [`Selection::Common`] selections across files and discarding
/// [`Selection::Individual`] selections at file end.
#[must_use = "Use the resolved FileDemand to drive the file visit."]
pub(crate) fn resolve_file_demand<S, L, H>(
    core: &mut ScanScratchCore<'_, S, L, H>,
    language: FileLanguage,
    rules: EnabledRules<'_>,
) -> FileDemand
where
    S: Tables,
    L: Locate,
{
    match rules.selection {
        Selection::Common(selection) => {
            let key = SelectionKey {
                language,
                selection,
            };
            if let Some(cached) = core.common_demands.get(&key) {
                return cached.clone();
            }
            let built =
                compute_file_demand::<S, H>(core.shared, &core.host_tables, language, rules);
            let _old = core.common_demands.insert(key, built.clone());
            built
        }
        Selection::Individual => {
            compute_file_demand::<S, H>(core.shared, &core.host_tables, language, rules)
        }
    }
}
