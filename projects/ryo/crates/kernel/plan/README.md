# idiomatic-sh-ryo-plan

This crate turns checked RyoQL rules into query plans. It maps each rule’s steps to nodes in a shared program so several rules can reuse the same computation.

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::factory::{self, QuerySessions};
use ryo_plan::{LocatedFault, TypedQuery, Typing as _};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::CheckedQuery;

fn validate(query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
    let checker = factory::new(
        CatalogService,
        DescriptionService,
        TermsService,
        QuerySessions(Off),
        Off,
    );
    checker.check(query)
}
```
