# idiomatic-sh-ryo-binding-starlark-runtime

Starlark host-language binding workflow translating `.star` query scripts with native fluent Ryo SDK globals, recursive `params` injection, and frozen library imports into typed Ryo rules.

## Usage example

```rust
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{ScriptEntry, ScriptFile, Request, Source};
use std::collections::BTreeMap;

let loader = ryo_binding_starlark_runtime::factory::new(instrumentation::Off);
let rules = loader
    .load(Request {
        entries: vec![ScriptEntry {
            id: "demo/no-eval".into(),
            path: ScriptFile::from("rules/no_eval.star"),
            source: Source::from(
                "QUERY = query(select.ast(\"call\").has(field(\"callee\", \"ident\", text = \"eval\")))",
            ),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
    .expect("valid Starlark query");

assert_eq!(rules.0.len(), 1);
assert_eq!(rules.0[0].id.0.as_ref(), "demo/no-eval");
```
