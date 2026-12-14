# idiomatic-sh-ryo-engine

Ryo’s in-memory engine screens files, scans each candidate and combines results across files. Callers can control memory use by supplying a budget that the engine checks before each cross-file rule.

## Usage example

```rust
use ryo_engine::{BudgetCheck, RuleBudget, UnboundedBudget};
use ryo_operators::RuleOrdinal;

let budget = UnboundedBudget::new(instrumentation::Off);
let first_rule = RuleOrdinal::from(0_u32);
assert_eq!(budget.check(first_rule).unwrap(), BudgetCheck::Fits);
```
