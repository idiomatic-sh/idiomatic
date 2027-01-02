# idiomatic-sh-ryo-bindings

Pure host-language query binding interface defining `BindingServicePort`, recursive `ParamValue` request types, parameter bounds, and the closed `BindingError` vocabulary.

## Usage example

```rust
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{
    LoadedRules, ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use std::collections::BTreeMap;

struct EmptyLoader;

impl BindingServicePort for EmptyLoader {
    fn load(&self, _request: Request) -> Result<LoadedRules, BindingError> {
        Ok(LoadedRules(Vec::new()))
    }
}

let request = Request {
    entries: vec![ScriptEntry {
        id: "demo/r0".into(),
        path: ScriptFile::from("rules/r0.star"),
        source: Source::from("QUERY = query(select.ast(\"ident\"))"),
        params: BTreeMap::from([(ParamKey::from("name"), ParamValue::from("eval"))]),
    }],
    libraries: BTreeMap::new(),
};
assert!(EmptyLoader.load(request).is_ok());
```
