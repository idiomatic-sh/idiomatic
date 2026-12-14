# idiomatic-sh-ryo-language

This crate defines how language providers recognize files and report syntax and project data to Ryo. It gives provider authors shared tools for tasks such as checking that each name in a language’s fixed vocabulary is unique.

## Usage example

```rust
use ryo_language::{CheckedNames, FixedNamesError, NameText};

let names = [NameText::from("import"), NameText::from("import")];
assert!(matches!(
    CheckedNames::try_from(names.as_slice()),
    Err(FixedNamesError::Twice { .. })
));
```
