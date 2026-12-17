//! Repeated unbounded policy checks must allocate nothing.
use crate::subject::rule_budget::types::BudgetCheck;
use crate::subject::rule_budget::interface::RuleBudgetServicePort as _;
use dhat::HeapStats;
use instrumentation::Off;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let budget = crate::subject::rule_budget::factory::new(Off);
    let _profiler = crate::profile("rule-budget/check");
    let before = HeapStats::get();
    for ordinal in 0_u32..1024 {
        let rule = std::hint::black_box(ordinal.into());
        assert_eq!(
            std::hint::black_box(budget.check(rule)),
            Ok(BudgetCheck::Fits)
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
