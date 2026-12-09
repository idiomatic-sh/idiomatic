//! Tests for `PriceService` witness test ordering and family classification.

use super::interface::Price as _;
use super::service::{PriceService, domain_family, need_family};
use crate::screen::concepts::compile::types::{
    DomainId, ExactEligibility, FactAvailability, FactSlot, NeedId, ScreenDomain, ScreenNeed,
    WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use instrumentation::Off;
use ryo_relations::{Catalog as _, CatalogService};
use ryo_tree::{KindBits, Presence};

#[test]
fn domain_and_need_families_classify_shape_and_logic() {
    let kind_dom = ScreenDomain::Kind(KindBits::from(1_u16));
    assert_eq!(
        domain_family(&kind_dom, &[]),
        WitnessFamily::Shape,
        "Kind domain must belong to WitnessFamily::Shape"
    );
    assert_eq!(
        need_family(&ScreenNeed::Some(DomainId(0_usize)), &[kind_dom], &[]),
        WitnessFamily::Shape,
        "Some(Kind) need must inherit WitnessFamily::Shape"
    );
    assert_eq!(
        need_family(&ScreenNeed::Any, &[], &[]),
        WitnessFamily::Logic,
        "Any need must belong to WitnessFamily::Logic"
    );
}

#[test]
fn arrangement_preserves_tests_and_orders_cheaper_first() {
    let service = PriceService::new(Off);
    let cloned = service.clone();
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
    if let Some(&rel) = CatalogService.all().first() {
        state.facts.push(WitnessFact {
            relation: rel,
            family: WitnessFamily::Schedule,
            key_column: None,
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Ineligible,
        });
    }
    let fact_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let shape_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(7_u16)));
    let need_fact = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(fact_dom));
    let need_shape = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(shape_dom));
    let both = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: need_fact,
        right: need_shape,
    });
    state.roots.push(both);

    cloned.arrange(&mut program);
    assert_eq!(
        program.as_ref().roots.len(),
        1_usize,
        "arrangement must preserve every root"
    );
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
        "PriceService must order cheaper Shape test before Schedule Fact test"
    );
}
