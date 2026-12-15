# idiomatic-sh-ryo-sdk

The Ryo Rust SDK lets applications validate queries, collect findings and retrieve rows. It connects the registered language providers to the query engine so callers can work directly with Rust values. For a custom validation workflow and recorder, add `idiomatic-sh-ryo-validate` and `idiomatic-instrumentation` at versions compatible with the SDK. Pass implementations of `ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase` and `instrumentation::Instruments` to `ryo::factory::new`, then import `ryo::query::ValidateEntryServicePort` to call `validate`. Custom schedulers now implement `ryo::query::SchedulerOutboundPort`, and report sinks implement `ryo::query::report::SessionReportOutboundPort`. Custom findings stores that implement `ryo::query::cache::KeptRun` must also implement its renamed supertrait, `ryo_query::CacheOutboundPort` from the `idiomatic-sh-ryo-query` crate. The old trait names have no aliases.

## Usage example

```rust
use ryo::query::{LanguageRegistrations, QueryText, RyoQlQuery, ValidateRequest, Validator};

let validator = Validator::new(LanguageRegistrations::instrumented(ryo::query::InstrumentsOff));
let source = r#"let files = select path from "filesystem.file";
emit files subject "path" key("path");"#;
let request = ValidateRequest {
    text: RyoQlQuery::try_from(QueryText::from(source.to_owned())).unwrap(),
    hosted: vec![],
    observations: vec![],
    named: vec![],
};

let report = validator.validate(request).unwrap();
assert_eq!(report.relations.len(), 1);
assert_eq!(report.relations[0].as_ref(), "filesystem.file");
```
