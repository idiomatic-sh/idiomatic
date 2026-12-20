# idiomatic-sh-ryo-sdk

The Ryo Rust SDK lets applications validate queries, collect findings and retrieve rows. It connects the registered language providers to the query engine so callers can work directly with Rust values. For a custom validation workflow and recorder, add `idiomatic-sh-ryo-validate` and `idiomatic-instrumentation` at versions compatible with the SDK. Pass implementations of `ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase` and `instrumentation::Instruments` to `ryo::factory::new`, then import `ryo::query::ValidateEntryServicePort` to call `validate`. Custom report sinks implement `ryo::query::report::ReportEntryServicePort` and are wrapped via `ryo::query::ReportAdapter::custom`. For persistent storage, pass `LinterCache::At(directory.into())` with a `PathBuf`.

## Usage example

```rust
use ryo::query::{
    LanguageBundle as _, LanguageRegistrations, LinterCache, LinterPool, MemoryBudget,
    QueryTextSchema, RyoQlQuery, ValidateRequest,
};

let languages = LanguageRegistrations::new().into_bundle();
let validator = languages.build_validator();
let linter = languages.build_linter(
    LinterPool::CurrentThread, MemoryBudget::Machine, LinterCache::Off,
);
assert!(linter.lint(Vec::new()).is_empty());
let source = r#"let files = select path from "filesystem.file";
emit files subject "path" key("path");"#;
let request = ValidateRequest {
    text: RyoQlQuery::try_from(QueryTextSchema::from(source.to_owned())).unwrap(),
    hosted: vec![],
    observations: vec![],
    named: vec![],
};

let report = validator.validate(request).unwrap();
assert_eq!(report.relations.len(), 1);
assert_eq!(report.relations[0].as_ref(), "filesystem.file");
```
