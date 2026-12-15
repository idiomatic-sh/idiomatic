//! Round trips retain the original source text and structurally share expression storage.
use super::types::{AliasName, PlanExpression, PlanNumber, RegexReason, SharedExpression};

#[test]
fn alias_retains_its_non_ascii_bytes_and_expression_clones_share_the_backing() {
    let original = String::from("δ");
    let name = AliasName::from(original.clone());
    assert_eq!(name.as_ref(), original);
    assert_eq!(String::from(name), original);
    let expr = PlanExpression::Number(PlanNumber::Whole(7.into()));
    let shared = SharedExpression::from(expr.clone());
    let second = shared.clone();
    assert_eq!(second.as_ref(), &expr);
    assert!(std::ptr::eq(shared.as_ref(), second.as_ref()));
}

#[test]
fn round_trips_regex_reason() {
    let reason = RegexReason::from(String::from("bad"));
    assert_eq!(reason.as_ref(), "bad");
    assert_eq!(String::from(reason), "bad");
}
