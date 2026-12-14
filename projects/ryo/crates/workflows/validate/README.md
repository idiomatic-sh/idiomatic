# idiomatic-sh-ryo-validate

This workflow checks a RyoQL query against built-in relations, host schemas and language vocabularies. Callers can catch errors and inspect the relations and operators a query uses before scanning any files.

## Usage example

```rust
use ryo_ryoql::RyoQlQuery;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateRequest};

fn reads_files(validator: &impl ValidateUseCase, text: RyoQlQuery) -> Result<bool, ValidateError> {
    let report = validator.validate(ValidateRequest {
        text,
        hosted: vec![],
        observations: vec![],
        named: vec![],
    })?;
    Ok(report
        .relations
        .iter()
        .any(|name| name.as_ref() == "filesystem.file"))
}
```
