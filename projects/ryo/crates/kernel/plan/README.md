# idiomatic-sh-ryo-plan

This crate turns checked RyoQL rules into plans. Use `lower::interface::LowerServicePort` and `typing::interface::TypingServicePort` in place of `Lower` and `Typing`. Choose the statement sessions with `factory::new(kit).sessions()` or supply a `typing_sessions::interface::TypingSessionsServicePort`. The fields of `lower::types::LowerParts` determine the lowerer's collaborators. For merged plans, use `StepNodes::from(bindings)`, `nodes[(binding, step)]`, `BindingNodes::from((&nodes, binding))` and `nodes.as_ref()` in place of `lower::service` helpers.

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
use ryo_plan::typing::types::{LocatedFault, TypedQuery};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::CheckedQuery;

fn validate(query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>> {
    let checker = ryo_plan::factory::new((
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::new(Off).sessions(),
    )).typing();
    checker.check(query)
}
```
