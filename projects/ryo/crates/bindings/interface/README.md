# idiomatic-sh-ryo-bindings

Host-language query binding contract defining the single-method `BindingServicePort`, recursive `ParamValue` request types, closed `BindingError` vocabulary, and measured request validation service.

## Usage example

```rust
use ryo_bindings::binding::types::{ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source};
use ryo_bindings::validation::interface::ValidationServicePort as _;
use std::collections::BTreeMap;

let validator = ryo_bindings::factory::new(instrumentation::Off);
let request = Request {
    entries: vec![ScriptEntry {
        id: "demo/r0".into(),
        path: ScriptFile::from("rules/r0.star"),
        source: Source::from("QUERY = query(select.ast(\"ident\"))"),
        params: BTreeMap::from([(ParamKey::from("name"), ParamValue::from("eval"))]),
    }],
    libraries: BTreeMap::new(),
};
assert_eq!(validator.validate(&request), Ok(()));
```
