# `idiomatic-sh-ryo-bindings`

Host-language binding contract translating authored query scripts (Starlark, Python, TypeScript, etc.) into typed [`ryo::query::QueryPackSpec`] and [`ryo::query::MultiFilePackSpec`] specifications.

Binding adapters depend exclusively on `idiomatic-sh-ryo-bindings` and `idiomatic-sh-ryo-sdk`, keeping Ryo's kernel, engine, and language providers completely decoupled from any host scripting runtime.

```rust
use ryo_bindings::{
    BindingAdapterId, BindingError, BindingFileExtension, BindingLoadRequest,
    BindingMultiLoadRequest, QueryBindingServicePort,
};
use ryo::query::{MultiFilePackSpec, QueryPackSpec};

struct DemoBinding;

impl QueryBindingServicePort for DemoBinding {
    fn adapter_id(&self) -> BindingAdapterId {
        BindingAdapterId(Box::from("demo"))
    }

    fn file_extension(&self) -> BindingFileExtension {
        BindingFileExtension(Box::from(".demo"))
    }

    fn load_queries(&self, request: BindingLoadRequest) -> Result<QueryPackSpec, BindingError> {
        ryo_bindings::validate_load_request(&request)?;
        Ok(QueryPackSpec {
            pack_rules: Vec::new(),
            pack_settings: request.settings,
        })
    }

    fn load_multi_queries(
        &self,
        request: BindingMultiLoadRequest,
    ) -> Result<MultiFilePackSpec, BindingError> {
        ryo_bindings::validate_multi_load_request(&request)?;
        Ok(MultiFilePackSpec {
            multi_rules: Vec::new(),
            hosted_specs: request.hosted_specs,
        })
    }
}

let binding = DemoBinding;
assert_eq!(binding.adapter_id().0.as_ref(), "demo");
assert_eq!(binding.file_extension().0.as_ref(), ".demo");
```
