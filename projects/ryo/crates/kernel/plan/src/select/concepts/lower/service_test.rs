//! Unit and contract proofs for `select::concepts::lower::interface::LowerServicePort`.

use super::factory;
use super::interface::LowerServicePort;
use crate::query_builder::schema::{CaptureBinding, MatchQueryStage, RuleArm, Shape};
use crate::select::types::{CountPred, MatchKey, NodeVar, PropRef, Property};
use crate::select::types::{CountSelector, CrossSelector, Query, Selector};
use instrumentation::Off;

/// Shared contract checker exercising `LowerServicePort::lower` across all query kinds.
fn check(service: &impl LowerServicePort) {
    let single = service
        .lower(Selector::ast("ident"))
        .expect("lower AST selector");
    let MatchQueryStage::Present(spec) = single.match_query else {
        panic!("expected Present match_query");
    };
    let RuleArm::Emit { clause, .. } = &spec.arms[0] else {
        panic!("expected Emit arm");
    };
    let Shape::Auto(root) = &clause.root else {
        panic!("expected AutoAnchor root");
    };
    assert_eq!(root.auto_bind, CaptureBinding::Named("_root".into()));

    let with_excl = service
        .lower(Query::unless(
            Query::of(Selector::ast("ident")),
            Selector::ast("comment"),
        ))
        .expect("lower query builder with exclusion");
    let MatchQueryStage::Present(qspec) = with_excl.match_query else {
        panic!("expected Present match_query");
    };
    assert_eq!(qspec.arms.len(), 2_usize);

    let dir = Selector::glob("**/rules/*/")
        .has_file("rule.cfg")
        .no_file("cases.cfg");
    let multi = service
        .lower(dir)
        .expect("lower directory companion selector");
    assert_eq!(multi.compares.len(), 1_usize);

    let gmulti = service
        .lower(CountSelector::count_by(
            Selector::ast("export"),
            PropRef::text(NodeVar::root()),
            CountPred::gt(1_usize),
        ))
        .expect("lower count_by selector");
    assert_eq!(gmulti.extracts.len(), 1_usize);

    let cmulti = service
        .lower(CrossSelector::without(
            Selector::ast("export"),
            Selector::ast("import"),
            MatchKey::same_prop(Property::Text),
        ))
        .expect("lower cross selector");
    assert_eq!(cmulti.extracts.len(), 2_usize);
}

#[test]
fn lower_service_contract_covers_all_methods() {
    check(&factory::new(Off));
}
