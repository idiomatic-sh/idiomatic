//! Verify the shared domain helper against an independently known result.
use ryo_operators::prepare::types::PreparedOverview;

#[test]
fn succeeds() {
    assert_eq!(crate::cases::rule_id("alpha").to_string(), "alpha");
    assert_eq!(crate::cases::rule_id("beta").to_string(), "beta");
}

#[path = "../tests/support/lower/fixtures.rs"]
pub(crate) mod lower_fixture;

/// A refusal fixture must reject just the requested rules, including nonzero ordinals.
#[test]
fn prepared_fixture_preserves_the_requested_refusals() {
    let plan = lower_fixture::prepared_with_refused_rules(&[0.into(), 1.into()]);
    let refusals = PreparedOverview::from(&plan).refused;
    let ordinals: Vec<_> = refusals.iter().map(|fault| u32::from(fault.rule)).collect();
    assert_eq!(ordinals, [0, 1]);
}
#[path = "../tests/support/selection/factory.rs"]
pub(crate) mod composition;

#[path = "../tests/support/graph/factory.rs"]
pub(crate) mod graph;

#[path = "../tests/support/prepare/factory.rs"]
pub(crate) mod prepare;
