# idiomatic-sh-ryo-operators

Ryo uses this catalog of relational operators to resolve query names, check output schemas and prepare calls that workers can execute.

## Usage example

```rust
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::interface::OperatorCatalog;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorLookup, OperatorName, UnionArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_operators::{OperatorCatalogService, OperatorItems};

let catalog = OperatorCatalogService::new(OperatorItems::all(), instrumentation::Off);
assert!(matches!(
    catalog.find("join".into()),
    OperatorLookup::Named(OperatorName::Join)
));
let first = StepNumber::from(3);
let second = StepNumber::from(1);
let call = OperatorCall::Union(UnionArguments {
    left: first,
    right: second,
    extra: Vec::new(),
});
assert_eq!(catalog.name(&call), OperatorName::Union);
assert_eq!(catalog.inputs(&call), StepInputs(vec![first, second]));
```
