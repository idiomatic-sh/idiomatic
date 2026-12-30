# `idiomatic-sh-ryo-starlark`

Starlark host-language binding adapter translating `.star` query scripts into typed [`ryo::query::QueryPackSpec`] and [`ryo::query::MultiFilePackSpec`] specifications.

Every `.star` script automatically receives the 5-concept Ryo Query Builder prelude (`node`, `element`, `token`, `line_anchor`, `file_anchor`, `edge`, `field`, `clause`, `emit`, `exclude`, `query`, `extract`, `compare`, `multi_query`, etc.), typed `params` bindings, and deterministic `load(...)` library imports.

```rust
use ryo::query::SdkRuleName;
use ryo_bindings::{
    BindingLoadRequest, BindingModule, BindingModulePath, BindingRuleEntry, BindingSourceText,
    QueryBindingServicePort as _,
};

use ryo_starlark::StarlarkBindingService;

let binding = StarlarkBindingService::create();
let pack = binding
    .load_queries(BindingLoadRequest {
        entries: vec![BindingRuleEntry {
            rule_name: SdkRuleName(String::from("demo/no-eval")),
            entry_module: BindingModule {
                path: BindingModulePath(Box::from("rules/no_eval.star")),
                source: BindingSourceText(Box::from(
                    "QUERY = query(emit(clause(node(\"call\", bind = \"c\", fields = {\"callee\": node(\"ident\", text = \"eval\")})), \"c\"))",
                )),
            },
            params: Vec::new(),
        }],
        libraries: Vec::new(),
        settings: Vec::new(),
    })
    .expect("valid Starlark query");

assert_eq!(pack.pack_rules.len(), 1);
assert_eq!(pack.pack_rules[0].rule_name.0, "demo/no-eval");
```
