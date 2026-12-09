//! Tests for witness algebra domain and need builder simplification.

use super::service::{CompileTarget, WitnessBuilder};
use super::types::{
    DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY, ScreenDomain, ScreenNeed, WitnessProgram,
};
use crate::screen::concepts::patterns::types::PatternMemo;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::{CompareService, PreparedProgram};
use ryo_programs::LoadEntry;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes};
use ryo_tree::KindBits;

#[test]
fn witness_builder_simplifies_identity_and_empty_combinators() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(b"".as_slice()));
    let programs = ryo_programs::load::service::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::<LoadEntry>::new(),
    );
    let plan = PreparedProgram::default();
    let target = CompileTarget {
        offers: FxHashMap::default(),
    };
    let memo = PatternMemo::default();
    let compare = CompareService::new(Off);
    let mut builder = WitnessBuilder {
        program: WitnessProgram::empty(),
        loaded: &programs,
        plan: &plan,
        target: &target,
        memo: &memo,
        compare: &compare,
        catalog: &CatalogService,
        description: &DescriptionService,
        fact_by_relation: FxHashMap::default(),
        nodes: FxHashMap::default(),
    };
    let kind_dom = builder.add_domain(ScreenDomain::Kind(KindBits::from(2_u16)));
    assert_eq!(
        builder.add_domain(ScreenDomain::Both {
            left: DOMAIN_ANY,
            right: kind_dom,
        }),
        kind_dom,
        "Both(ANY, d) must simplify to d"
    );
    assert_eq!(
        builder.add_domain(ScreenDomain::Both {
            left: DOMAIN_EMPTY,
            right: kind_dom,
        }),
        DOMAIN_EMPTY,
        "Both(EMPTY, d) must simplify to EMPTY"
    );
    let some_kind = builder.add_need(ScreenNeed::Some(kind_dom));
    assert_eq!(
        builder.add_need(ScreenNeed::Either {
            left: NEED_ANY,
            right: some_kind,
        }),
        NEED_ANY,
        "Either(ANY, n) must simplify to ANY"
    );
    assert_eq!(
        builder.add_need(ScreenNeed::Both {
            left: NEED_EMPTY,
            right: some_kind,
        }),
        NEED_EMPTY,
        "Both(EMPTY, n) must simplify to EMPTY"
    );
}
