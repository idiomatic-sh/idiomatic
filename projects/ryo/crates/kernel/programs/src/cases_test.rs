//! Verify the shared domain helper against an independently known result.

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
    let refusals = ryo_operators::prepare::service::refused(&plan);
    let ordinals: Vec<_> = refusals.iter().map(|fault| u32::from(fault.rule)).collect();
    assert_eq!(ordinals, [0, 1]);
}
