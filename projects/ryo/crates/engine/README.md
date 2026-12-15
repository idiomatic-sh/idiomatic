# idiomatic-sh-ryo-engine

Ryo’s in-memory engine screens files, scans each candidate and combines results across files. Callers can control memory use by supplying a budget that the engine checks before each cross-file rule.

## Usage example

```rust
use ryo_engine::BudgetCheck;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::cross_file::interface::RuleBudgetServicePort as _;
use ryo_operators::RuleOrdinal;

let budget = ryo_engine::factory::new(instrumentation::Off).budget();
let first_rule = RuleOrdinal::from(0_u32);
assert_eq!(budget.check(first_rule).unwrap(), BudgetCheck::Fits);
```

## Screen composition

Import `selection::interface::SelectionServicePort` to select a product after
`factory::new` binds its inputs. Budget callers now select `.budget()`.
Use `.screen()` with `ScreenParts` and accept the resulting `ScreenServicePort`
where a worker previously named `ScreenService<Env>`. Select the content pass
with `.clauses()`. Configure `.witness_run()` with the row guard from `.probe()`
or another `ProbeServicePort`. A `screen::types::CostInputs` value supplies
the compactor, price policy and recorder for `.cost()`. `Count::from` maps each
`WitnessFamily` to its build 139 rank. Select `.compact()` for the engine's
reachable-instruction compaction and syntax metadata.
