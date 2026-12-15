//! Tests for `CostService` witness test ordering and family classification.

use super::interface::CostServicePort;
use crate::screen::concepts::compact;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::compile::types::{
    DomainId, ExactEligibility, FactAvailability, FactSlot, NeedId, ScreenDomain, ScreenNeed,
    WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use instrumentation::Off;
use ryo_relations::{CatalogService, catalog::interface::Catalog as _};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{KindBits, Presence};

#[test]
fn domain_and_need_families_classify_shape_and_logic() {
    let families = std::sync::Mutex::new(Vec::new());
    let service = super::factory::new(
        compact::factory::new(Off),
        |family| {
            families.lock().expect("record prices").push(family);
            Count::from(family)
        },
        Off,
    );
    let mut program = WitnessProgram::empty();
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    program.needs.push(ScreenNeed::Some(DomainId(2_usize)));
    program.roots.extend([NeedId(2_usize), NeedId(0_usize)]);
    service.arrange(&mut program);
    assert_eq!(
        *families.lock().expect("read prices"),
        [
            WitnessFamily::Shape,
            WitnessFamily::Shape,
            WitnessFamily::Logic,
        ]
    );
}

/// Capture the scheduled costs before compaction, without modifying the program.
struct Capture<'a>(&'a std::sync::Mutex<Vec<Count>>);
impl CompactServicePort for Capture<'_> {
    fn compact(&self, program: &mut WitnessProgram, costs: &[Count]) {
        assert_eq!(program.needs.len(), costs.len());
        self.0
            .lock()
            .expect("scheduled costs")
            .extend_from_slice(costs);
    }
}

#[test]
fn replacement_compactor_receives_only_reachable_costs() {
    let costs = std::sync::Mutex::new(Vec::new());
    let service = super::factory::new(
        Capture(&costs),
        |family| {
            assert_eq!(family, WitnessFamily::Logic);
            Count::from(13_usize)
        },
        Off,
    );
    let mut program = WitnessProgram::empty();
    program.roots.push(NeedId(1_usize));
    service.arrange(&mut program);
    assert_eq!(
        *costs.lock().expect("read costs"),
        [Count::from(0_usize), Count::from(13_usize)]
    );
}

#[test]
fn arrangement_preserves_tests_and_orders_cheaper_first() {
    check(&super::factory::new(
        compact::factory::new(Off),
        Count::from,
        Off,
    ));
}

fn check(service: &impl CostServicePort) {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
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
    // Leave one unreachable need so the check observes the compactor remapping this root.
    state.needs.push(ScreenNeed::Any);
    let both = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: need_fact,
        right: need_shape,
    });
    state.roots.push(both);

    let expected = vec![NeedId(4_usize)];
    assert_ne!(program.roots, expected);
    service.arrange(&mut program);
    assert_eq!(program.roots, expected);
    assert_eq!(
        program.roots.len(),
        1_usize,
        "arrangement must preserve every root"
    );
    let root_id = program.roots.first().copied().unwrap_or(NeedId(0_usize));
    let ordered = matches!(
        program.needs.get(root_id.0),
        Some(ScreenNeed::Both { left, right })
            if matches!(
                program.needs.get(left.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.domains.get(dom.0), Some(ScreenDomain::Kind(_)))
            ) && matches!(
                program.needs.get(right.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.domains.get(dom.0), Some(ScreenDomain::Fact { .. }))
            )
    );
    assert!(
        ordered,
        "CostService must order cheaper Shape test before Schedule Fact test"
    );
}
