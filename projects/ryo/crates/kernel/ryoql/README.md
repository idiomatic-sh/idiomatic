# idiomatic-sh-ryo-ryoql

This crate reads RyoQL rules and links them to named fragments. It checks declarations and references before planning so errors can point back to the original source. Use the parser factory to bind a chosen grammar and recorder for a whole batch.

## Usage example

```rust
use ryo_ryoql::ryo_ql_syntax::{
    errors::QueryBundleError,
    schema::{QueryModuleCatalog, QueryModuleSource},
    types::QueryModuleText,
};

let text =
    r#"output relation<file:file>; let hits = select file from "function"; return hits;"#;
let module = QueryModuleSource::try_from(QueryModuleText { id: "files".into(), text: text.into() }).unwrap();
let result = QueryModuleCatalog::try_from(vec![module.clone(), module]);
assert!(matches!(
    result,
    Err(QueryBundleError::DuplicateSourceId { .. })
));
```
