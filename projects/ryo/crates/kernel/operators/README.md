# idiomatic-sh-ryo-operators

Ryo uses this catalog of relational operators to resolve query names, check output schemas and prepare calls that workers can execute.

## Usage example

```rust
use ryo_operators::{
    OperatorCatalog, OperatorCatalogService, OperatorItems, OperatorLookup, OperatorName,
};

let catalog = OperatorCatalogService::new(OperatorItems::all(), instrumentation::Off);
assert!(matches!(
    catalog.find("join".into()),
    OperatorLookup::Named(OperatorName::Join)
));
```
