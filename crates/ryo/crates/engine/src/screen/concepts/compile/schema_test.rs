//! Tests for witness arrangement, compaction, grouping, and lazy edge compilation.

use super::types::{
    ConjunctionKind, DomainId, ExactEligibility, FactAvailability, FactSlot, NeedId, ReachMode,
    ScreenDomain, ScreenNeed, StepDirection, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::{WitnessFamily, default_family_cost};
use ryo_relations::{Catalog as _, CatalogService};
use ryo_tree::{KindBits, Presence};

#[test]
fn arrange_by_orders_cheaper_branch_first_and_compacts_unreachable() {
    let mut program = WitnessProgram::empty();
    if let Some(&rel) = CatalogService.all().first() {
        program.as_mut().facts.push(WitnessFact {
            relation: rel,
            family: WitnessFamily::Fact,
            key_column: None,
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Ineligible,
        });
    }
    let state = program.as_mut();
    let fact_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let kind_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(3_u16)));
    state.domains.push(ScreenDomain::HasParent);

    let expensive_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(fact_dom));
    let cheap_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_dom));
    let both_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: expensive_need,
        right: cheap_need,
    });
    state.roots.push(both_need);

    program.arrange_by(default_family_cost);
    let root_id = program
        .as_ref()
        .roots
        .first()
        .copied()
        .unwrap_or(NeedId(0_usize));
    let ordered = matches!(
        program.as_ref().needs.get(root_id.0),
        Some(ScreenNeed::Both { left, right })
            if matches!(
                program.as_ref().needs.get(left.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.as_ref().domains.get(dom.0), Some(ScreenDomain::Kind(_)))
            ) && matches!(
                program.as_ref().needs.get(right.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.as_ref().domains.get(dom.0), Some(ScreenDomain::Fact { .. }))
            )
    );
    assert!(
        ordered,
        "cheaper Kind check must be scheduled before Fact check"
    );
    assert!(
        !program.as_ref().domains.contains(&ScreenDomain::HasParent),
        "unreachable domains must be compacted away"
    );
}

#[test]
fn arrange_by_groups_associative_chains_and_compiles_lazy_edges() {
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
    let kind_a = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let kind_b = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let children_b = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Children(kind_b));
    let both_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Both {
        left: kind_a,
        right: children_b,
    });
    let need_a = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_a));
    let need_b = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_b));
    let need_c = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(both_dom));
    let pair_ab = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: need_a,
        right: need_b,
    });
    let triple = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: pair_ab,
        right: need_c,
    });
    state.roots.push(triple);

    program.arrange_by(default_family_cost);
    let root_id = program
        .as_ref()
        .roots
        .first()
        .copied()
        .unwrap_or(NeedId(0_usize));
    assert!(
        matches!(
            program.as_ref().needs.get(root_id.0),
            Some(ScreenNeed::Terms {
                kind: ConjunctionKind::All,
                terms
            }) if terms.len() == 3_usize
        ),
        "three-term single-use Both chain must fold into Need::Terms"
    );
    let has_lazy_edge =
        program.as_ref().edges.iter().flatten().any(|edge| {
            edge.direction == StepDirection::ToParent && edge.reach == ReachMode::Direct
        });
    assert!(
        has_lazy_edge,
        "Both(Kind, Children(Kind)) must compile a lazy parent edge"
    );
}
