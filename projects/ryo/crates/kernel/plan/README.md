# idiomatic-sh-ryo-plan

This crate turns checked RyoQL rules into query plans. It maps each rule’s steps to nodes in a shared program so several rules can reuse the same computation.

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::factory::QuerySessions;
use ryo_plan::typing::interface::Typing as _;
use ryo_plan::typing::types::{LocatedFault, TypedQuery};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::CheckedQuery;

fn validate(query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
    let checker = ryo_plan::factory::new((
        CatalogService,
        DescriptionService,
        TermsService,
        QuerySessions(Off),
    )).typing();
    checker.check(query)
}
```
