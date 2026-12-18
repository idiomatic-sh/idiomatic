# idiomatic-sh-ryo-engine

Ryo’s in-memory engine screens files, scans each candidate and combines results across files. Callers can control memory use by supplying a budget that the engine checks before each cross-file rule.

## Usage example

```rust
use ryo_engine::rule_budget::interface::RuleBudgetServicePort as _;
use ryo_engine::rule_budget::types::BudgetCheck;

let budget = ryo_engine::rule_budget::factory::new(instrumentation::Off);
assert_eq!(budget.check().unwrap(), BudgetCheck::Fits);
```
