# idiomatic-sh-ryo-binding-starlark

Public Rust SDK loading authored Starlark `.star` rule scripts and shared libraries into typed [`ryo::query::Rule`] definitions with bounded VM execution and zero internal type leakage.

## Usage example

```rust
use ryo_binding_starlark::rules::{Client as _, Entry, ModulePath, ParamKey, ParamValue, Request, Source};
use std::collections::BTreeMap;

let client = ryo_binding_starlark::factory::new();
let rules = client
    .load(Request {
        entries: vec![Entry {
            id: "demo/no-eval".into(),
            path: ModulePath::from("rules/no_eval.star"),
            source: Source::from(
                "QUERY = query(select.ast(\"call\").has(field(\"callee\", \"ident\", text = params[\"fn\"])))",
            ),
            params: BTreeMap::from([(ParamKey::from("fn"), ParamValue::from("eval"))]),
        }],
        libraries: BTreeMap::new(),
    })
    .expect("valid Starlark rule");

assert_eq!(rules.len(), 1);
assert_eq!(rules[0].id.0.as_ref(), "demo/no-eval");
```
