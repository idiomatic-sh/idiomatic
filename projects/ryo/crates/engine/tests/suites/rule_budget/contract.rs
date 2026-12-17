//! Caller-selected budget measurements are isolated per engine.
use crate::recorder::PointLog;
use crate::subject::rule_budget::interface::RuleBudgetServicePort as _;
use crate::subject::rule_budget::types::BudgetCheck;

#[test]
fn public_contract() {
    let first = PointLog::default();
    let second = PointLog::default();
    let left = crate::subject::rule_budget::factory::new(first.clone());
    let right = crate::subject::rule_budget::factory::new(second.clone());
    assert_eq!(left.check(0_u32.into()), Ok(BudgetCheck::Fits));
    assert_eq!(left.check(1_u32.into()), Ok(BudgetCheck::Fits));
    assert_eq!(right.check(0_u32.into()), Ok(BudgetCheck::Fits));
    let point = "cross_file.budget.check";
    assert_eq!(first.pair(point), (2, 2));
    assert_eq!(first.outcomes(point), ["fits", "fits"]);
    assert_eq!(second.pair(point), (1, 1));
    assert_eq!(second.outcomes(point), ["fits"]);
    first.assert_all_balanced();
    second.assert_all_balanced();
}
