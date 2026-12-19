//! Tests for `CostService` witness test ordering and family classification.
use super::interface::CostServicePort;
use super::types::ClassifiedFamily;
use crate::scan::service_test as wiring;
use crate::screen::concepts::compact;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::compile::constants::NEED_ANY;
use crate::screen::concepts::compile::types::{
    DomainId, ExactEligibility, FactAvailability, FactSlot, NeedId, ScreenDomain, ScreenNeed,
    WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{KindBits, Presence};
use std::sync::Mutex;

#[test]
fn domain_and_need_families_classify_shape_and_logic() {
    let kind_dom = ScreenDomain::Kind(KindBits::from(1_u16));
    assert_eq!(
        ClassifiedFamily::from((&kind_dom, &[][..])).0,
        WitnessFamily::Shape,
        "Kind domain must belong to WitnessFamily::Shape"
    );
    assert_eq!(
        ClassifiedFamily::from((
            &ScreenNeed::Some(DomainId(0_usize)),
            &[kind_dom][..],
            &[][..]
        ))
        .0,
        WitnessFamily::Shape,
        "Some(Kind) need must inherit WitnessFamily::Shape"
    );
    assert_eq!(
        ClassifiedFamily::from((&ScreenNeed::Any, &[][..], &[][..])).0,
        WitnessFamily::Logic,
        "Any need must belong to WitnessFamily::Logic"
    );
}

/// Capture the scheduled costs before compaction, without modifying the program.
struct Capture<'a>(&'a Mutex<Vec<Count>>);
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
fn replacement_compactor_receives_one_cost_per_need_and_zero_for_unreachable() {
    let costs = Mutex::new(Vec::new());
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
    // A duplicate universal need folds to the stable sentinel, regardless of arena layout.
    let mut duplicate = WitnessProgram::empty();
    duplicate.roots.push(NeedId(duplicate.needs.len()));
    duplicate.needs.push(ScreenNeed::Any);
    let canonical = vec![NEED_ANY];
    assert_ne!(duplicate.roots, canonical);
    service.arrange(&mut duplicate);
    assert_eq!(duplicate.roots, canonical);

    let mut program = WitnessProgram::empty();
    let state = &mut program;
    if let Some(&rel) = wiring::relations(Off).all().first() {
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

    let uncompressed = program.needs.len();
    service.arrange(&mut program);
    assert_eq!(program.needs.len(), uncompressed.saturating_sub(1));
    assert_eq!(
        program.roots.len(),
        1_usize,
        "arrangement must preserve every root"
    );
    let root_id = *program.roots.first().expect("surviving root");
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
