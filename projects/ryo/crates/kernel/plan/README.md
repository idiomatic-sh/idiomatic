# idiomatic-sh-ryo-plan

This crate validates checked RyoQL queries and turns rules into execution plans.
Use `factory::new` to assemble a checker with the chosen relation catalog,
statement sessions and instrumentation. The catalog supplies matching
descriptions and terms.

```rust
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
use ryo_plan::typing::types::{LocatedFault, TypedQuery};
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_ryoql::check::types::CheckedQuery;

fn validate(
    query: &CheckedQuery,
    catalog: impl CatalogServicePort + Send + Sync,
    sessions: impl TypingSessionsServicePort,
) -> Result<TypedQuery, Box<LocatedFault>> {
    let description = catalog.description();
    let terms = catalog.terms();
    let checker = ryo_plan::factory::new(catalog, description, terms, sessions, Off);
    checker.check(query)
}
```

For lowering, select the workers in [`lower::types::LowerParts`] and
[`lower::interface::LowerStages`] and pass both to [`lower::factory::new`].
The [`lower::interface::LowerServicePort`] contract covers lowering a load,
judging a single query and merging worker rules.

To prepare a merged program, keep the result of `logical` alive while the
program borrows it. Build `LogicalInputs::from(&prepared)` and pass both
references to `program`. After that borrow ends, `StepNodes::from(prepared)`
extracts the mapping from each binding's original steps to their merged nodes.
