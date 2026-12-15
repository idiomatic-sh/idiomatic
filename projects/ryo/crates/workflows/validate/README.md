# idiomatic-sh-ryo-validate

This workflow checks a RyoQL query against built-in relations, host schemas and language vocabularies. Callers can catch errors and inspect the relations and operators a query uses before scanning any files.

## Usage example

Import `ValidationFactory` to construct each component. Pass the same recorder to `factory::new((checker, kit.clone())).check()`, `factory::new((lower, kit.clone())).judge()` and `factory::new((language, kit.clone())).languages()`. You can replace any of the three with your own implementation of its contract. Bind the selected components once and reuse the validator across requests.

```rust
use instrumentation::Instruments;
use ryo_ryoql::RyoQlQuery;
use ryo_validate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::{errors::ValidateError, types::ValidateRequest};
use ryo_validate::outbound::{check::interface::CheckOutboundPort, judge::interface::JudgeOutboundPort};
use ryo_validate::factory::{self, ValidationFactory};

fn reads_files<I: Instruments>(
    check: impl CheckOutboundPort,
    judge: impl JudgeOutboundPort,
    languages: impl ValidationLanguagesServicePort<Instruments = I>,
    kit: I,
    queries: impl IntoIterator<Item = RyoQlQuery>,
) -> Result<bool, ValidateError> {
    let validator = factory::new((check, judge, languages, kit)).validate();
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
