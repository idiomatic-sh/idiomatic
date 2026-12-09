//! Compiles admitted bindings and crossing domain roots into a shared [`WitnessProgram`].

use crate::screen::concepts::compile::service::{CompileTarget, WitnessBuilder};
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, CrossingDomainRoot, FactAvailability, FactColumnFilter, RootIndex,
    ScreenDomain, ScreenNeed, WitnessProgram,
};
use crate::screen::concepts::exact::service::build_certificate;
use crate::screen::concepts::patterns::types::PatternMemo;
use rustc_hash::FxHashMap;
use ryo_operators::{Compare, InputNumber, RuleOrdinal, StepNumber};
use ryo_plan::{BindingNumber, CrossingBound, Cut, NodeDemand, RuleCut};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{Catalog, Class, Description, FactForm, Relation, RowScope};
use ryo_table::Count;
use ryo_tree::{KindBits, Presence};
use std::collections::BTreeSet;

/// Compiled witness program together with the provider relations to fill before checks.
#[derive(Debug)]
pub(crate) struct CompiledWitness {
    /// Compiled witness program for all admitted bindings.
    pub program: WitnessProgram,
    /// Relations to fill in one provider call before checks run.
    pub asked_first: Box<[Relation]>,
}

/// One admitted binding prepared for witness compilation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AdmittedBinding {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
}

/// Shared collaborators and inputs bundled for [`compile_witness_program`].
pub(crate) struct CompileContext<'a, C, Cat, Desc> {
    /// Loaded programs (provides `FrozenDictionary` spellings).
    pub programs: &'a Programs,
    /// Merged bound programs for this target.
    pub bound: &'a BoundPrograms,
    /// Admitted non-refused bindings to compile.
    pub admitted: &'a [AdmittedBinding],
    /// Target relation offers.
    pub target: &'a CompileTarget,
    /// Shared pattern memo.
    pub memo: &'a PatternMemo,
    /// Injected pattern compiler.
    pub compare: &'a C,
    /// Injected catalog lookup.
    pub catalog: &'a Cat,
    /// Injected relation description lookup.
    pub description: &'a Desc,
    /// Unique scope tag for the worker 4096-slot cache.
    pub scope_tag: Count,
}

/// Collects every `StepNumber` referenced by a [`NodeDemand`] tree.
fn collect_demand_steps(demand: &NodeDemand, out: &mut Vec<StepNumber>) {
    match demand {
        NodeDemand::Column { step, .. } => out.push(*step),
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => collect_demand_steps(inner, out),
        NodeDemand::Union(items) => {
            for item in items {
                collect_demand_steps(item, out);
            }
        }
    }
}

/// Resolves the single file-local origin step of a crossing bound, ignoring `BelowAncestorDomain`.
#[must_use = "Use the resolved StepNumber to build a crossing's dead-origin witness root."]
pub(crate) fn single_domain_step(bound: &CrossingBound) -> Option<StepNumber> {
    let nodes = match bound {
        CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => nodes,
        CrossingBound::All | CrossingBound::BelowAncestorDomain(_) => return None,
    };
    let mut steps = Vec::new();
    collect_demand_steps(nodes, &mut steps);
    steps.sort_unstable();
    steps.dedup();
    if steps.len() == 1_usize {
        steps.first().copied()
    } else {
        None
    }
}

/// Compiles a split rule's crossing roots and optional single-origin domain roots.
fn compile_split_binding<C, Cat, Desc>(
    builder: &mut WitnessBuilder<'_, C, Cat, Desc>,
    bound: &BoundPrograms,
    entry: AdmittedBinding,
    split: &Cut,
    filled_reads: Box<[Relation]>,
    has_late_reads: Presence,
) where
    C: Compare,
    Cat: Catalog,
    Desc: Description,
{
    let bound_crossings = ryo_programs::bind::service::crossings(bound, entry.binding);
    let mut roots = Vec::with_capacity(split.crossing.len());
    let mut domain_roots = Vec::new();
    for (cross_idx, crossing) in split.crossing.iter().enumerate() {
        let cross_node = ryo_programs::bind::service::node(bound, entry.binding, crossing.step);
        let mut witness = builder.compile_node(cross_node);
        if let Some(bound_cross) = bound_crossings.get(cross_idx)
            && let Some(fact_slot) = witness.fact_slot
        {
            for key in &bound_cross.keys {
                let f_dom = builder.add_domain(ScreenDomain::Fact {
                    slot: fact_slot,
                    filter: Some(FactColumnFilter {
                        column: key.column,
                        literals: vec![key.word].into_boxed_slice(),
                    }),
                });
                let f_need = builder.add_need(ScreenNeed::Some(f_dom));
                witness.need = builder.add_need(ScreenNeed::Both {
                    left: witness.need,
                    right: f_need,
                });
            }
        }
        let root_idx = RootIndex(builder.program.as_ref().roots.len());
        builder.program.as_mut().roots.push(witness.need);
        roots.push(root_idx);
        if let Some(domain_step) = single_domain_step(&crossing.bound) {
            let dom_node = ryo_programs::bind::service::node(bound, entry.binding, domain_step);
            let dom_witness = builder.compile_node(dom_node);
            let dom_root = RootIndex(builder.program.as_ref().roots.len());
            builder.program.as_mut().roots.push(dom_witness.need);
            domain_roots.push(CrossingDomainRoot {
                input: InputNumber::from(cross_idx),
                root: dom_root,
            });
        }
    }
    let _old = builder.program.as_mut().by_binding.insert(
        entry.binding,
        BindingWitnessPlan {
            rule: entry.rule,
            roots: roots.into_boxed_slice(),
            crossing_count: Count::from(split.crossing.len()),
            domain_roots: domain_roots.into_boxed_slice(),
            filled_reads,
            has_late_reads,
        },
    );
}

/// Compiles one admitted binding into `builder.program`.
fn compile_binding<C, Cat, Desc>(
    builder: &mut WitnessBuilder<'_, C, Cat, Desc>,
    bound: &BoundPrograms,
    entry: AdmittedBinding,
) where
    C: Compare,
    Cat: Catalog,
    Desc: Description,
{
    let Ok(reads) = ryo_programs::bind::service::reads(bound, entry.binding) else {
        return;
    };
    let filled_reads: Box<[Relation]> = reads.filled.iter().map(|item| item.relation).collect();
    let has_late_reads = if !reads.declared.is_empty() || !reads.hosted.is_empty() {
        Presence::Present
    } else {
        Presence::Absent
    };
    match ryo_programs::bind::service::cut(bound, entry.binding) {
        RuleCut::FileLocal => {
            let emit = ryo_programs::bind::service::emit(bound, entry.binding);
            let witness = builder.compile_node(emit.node);
            let root_idx = RootIndex(builder.program.as_ref().roots.len());
            builder.program.as_mut().roots.push(witness.need);
            if let Some(exact_row) = &witness.exact
                && let Some(cert) = build_certificate(&builder.program, root_idx, exact_row)
            {
                builder.program.as_mut().exact.push(cert);
            }
            let _old = builder.program.as_mut().by_binding.insert(
                entry.binding,
                BindingWitnessPlan {
                    rule: entry.rule,
                    roots: vec![root_idx].into_boxed_slice(),
                    crossing_count: Count::from(0_usize),
                    domain_roots: Box::new([]),
                    filled_reads,
                    has_late_reads,
                },
            );
        }
        RuleCut::ProjectOnly => {
            let _old = builder.program.as_mut().by_binding.insert(
                entry.binding,
                BindingWitnessPlan {
                    rule: entry.rule,
                    roots: Box::new([]),
                    crossing_count: Count::from(0_usize),
                    domain_roots: Box::new([]),
                    filled_reads,
                    has_late_reads,
                },
            );
        }
        RuleCut::Split(split) => {
            compile_split_binding(builder, bound, entry, split, filled_reads, has_late_reads);
        }
    }
}

/// Compiles the admitted bindings in `ctx` into a [`CompiledWitness`].
#[must_use = "Store the compiled WitnessProgram and asked_first list in Screens."]
pub(crate) fn compile_witness_program<C, Cat, Desc>(
    ctx: &CompileContext<'_, C, Cat, Desc>,
) -> CompiledWitness
where
    C: Compare,
    Cat: Catalog,
    Desc: Description,
{
    let plan = ryo_programs::bind::service::plan(ctx.bound);
    let mut builder = WitnessBuilder {
        program: WitnessProgram::empty(),
        loaded: ctx.programs,
        plan,
        target: ctx.target,
        memo: ctx.memo,
        compare: ctx.compare,
        catalog: ctx.catalog,
        description: ctx.description,
        fact_by_relation: FxHashMap::default(),
        nodes: FxHashMap::default(),
    };
    builder.program.as_mut().scope_tag = ctx.scope_tag;
    let _kind_witness = ScreenDomain::Kind(KindBits::from(0_u16));
    for &entry in ctx.admitted {
        compile_binding(&mut builder, ctx.bound, entry);
    }

    let mut asked_first = BTreeSet::new();
    for fact in &builder.program.as_ref().facts {
        if fact.available == FactAvailability::Available
            && ctx.catalog.scope_of(fact.relation) == RowScope::File
            && ctx.description.class_of(fact.relation) != Class::Engine
            && matches!(
                ctx.catalog.fact_form(fact.relation),
                FactForm::Filled { .. }
            )
        {
            let _inserted = asked_first.insert(fact.relation);
        }
    }
    let state = builder.program.as_mut();
    state.exact.sort_unstable_by_key(|cert| cert.root);
    state.exact.dedup_by_key(|cert| cert.root);
    CompiledWitness {
        program: builder.program,
        asked_first: asked_first.into_iter().collect(),
    }
}
