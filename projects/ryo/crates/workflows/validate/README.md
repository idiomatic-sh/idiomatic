# idiomatic-sh-ryo-validate

This workflow checks a RyoQL query against built-in relations, host schemas and language vocabularies. Callers can catch errors and inspect the relations and operators a query uses before scanning any files.

## Usage example

```rust
use instrumentation::Instruments;
use ryo_ryoql::RyoQlQuery;
use ryo_language::LanguagePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_ryoql::Check;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::{errors::ValidateError, types::ValidateRequest};
use ryo_validate::factory;

fn reads_files<I: Instruments>(
    check: impl Check,
    lower: impl LowerServicePort,
    languages: impl LanguagePort<Instruments = I>,
    kit: I,
    queries: impl IntoIterator<Item = RyoQlQuery>,
) -> Result<bool, ValidateError> {
    let validator = factory::new(check, lower, languages, kit);
    for text in queries {
        let report = validator.validate(ValidateRequest {
            text,
            hosted: vec![],
            observations: vec![],
            named: vec![],
        })?;
        if report.relations.iter().any(|name| name.as_ref() == "filesystem.file") {
            return Ok(true);
        }
    }
    Ok(false)
}
```
