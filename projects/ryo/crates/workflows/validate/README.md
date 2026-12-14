# idiomatic-sh-ryo-validate

This workflow checks a RyoQL query against built-in relations, host schemas and language vocabularies. Callers can catch errors and inspect the relations and operators a query uses before scanning any files.

## Usage example

```rust
use instrumentation::Instruments;
use ryo_ryoql::RyoQlQuery;
use ryo_validate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{CheckOutboundPort, JudgeOutboundPort, ValidateError, ValidateRequest, factory};

fn reads_files<I: Instruments>(
    check: impl CheckOutboundPort,
    judge: impl JudgeOutboundPort,
    languages: impl ValidationLanguagesServicePort<Instruments = I>,
    kit: I,
    queries: impl IntoIterator<Item = RyoQlQuery>,
) -> Result<bool, ValidateError> {
    let validator = factory::new(check, judge, languages, kit);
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
