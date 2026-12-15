# idiomatic-sh-ryo-ryoql

This crate reads RyoQL rules and links them to named fragments. It checks declarations and references before planning so errors can point back to the original source. For batch admission, replace `ParseService::new` with `ryo_ryoql::factory::new` and use `parse::interface::ParseServicePort` instead of `Parse`. Borrow the module map, program and refusal text with `.as_ref()`.

## Usage example

```rust
use ryo_ryoql::{QueryBundleError, query_module_catalog_try_new, query_module_source_try_new};

let text =
    r#"output relation<file:file>; let hits = select file from "function"; return hits;"#;
let module = query_module_source_try_new("files".into(), text.into()).unwrap();
let result = query_module_catalog_try_new([module.clone(), module]);
assert!(matches!(
    result,
    Err(QueryBundleError::DuplicateSourceId { .. })
));
```
