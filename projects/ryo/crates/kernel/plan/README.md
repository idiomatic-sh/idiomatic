# idiomatic-sh-ryo-plan

This crate validates checked RyoQL queries and turns rules into execution plans. Use `factory::new` for typing and `lower::factory::new` with `LowerParts` and `LowerStages` for planning. When merging rules, build `LogicalInputs::from(&prepared)` from the result of `logical` and pass both references to `program`.

## Usage example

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
