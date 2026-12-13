# Rust SDK proposal

Register `idiomatic.arch/sdk` at `api` once. These commands create the public resource tree and its first operation.

```sh
tm scaffold sdk --at api --set resource=maps --set entry=locate
tm scaffold idiomatic.arch/entry --at api/src/resources/maps/locate
```

```text
api/src/
├── factory.rs
├── resources.rs
└── resources/
    ├── maps.rs
    └── maps/
        ├── locate.rs
        └── locate/
            ├── composition.rs
            ├── entry.rs
            ├── entry_test.rs
            ├── errors.rs
            ├── schemas.rs
            └── schemas_test.rs
```

Declare `pub mod factory;` in `src/lib.rs`. As in every crate, `src/factory.rs` exposes public constructors that return opaque contracts. For example, `factory::locator(inputs)` can bind a configured operation and return a callable accepting `LocateRequest`. The entry’s private `composition.rs` chooses the workflow and passes its configuration to the workflow’s factory.

The SDK owns `resources.rs`, `maps.rs` and `locate.rs`. The nested entry owns the six files under `locate/`. Crate packaging and the library root remain with the crate spec.

`maps.rs` keeps the operation module private and exports `locate`, `LocateInputs`, `LocateEntry` and `LocateError`. Fill two named blanks to export the public `LocateRequest` and `LocateReport`. The handle takes its workflow through `LocateEntry::new(workflow)`. Each call receives only request data. Bind the real workflow in the operation’s composition module.

## How the caller keeps a configured operation

This abridged proposal uses the coordinates workflow from the example below. The SDK publishes the request, report and error through `maps`. The workflow owns `LocateUseCase` and the checked input. Imports, schema conversion and error conversion implementations are omitted.

```rust
// src/lib.rs
pub mod factory;
mod resources;
pub use resources::maps;

// src/factory.rs
pub fn locator(
    inputs: LocateInputs,
) -> impl Fn(LocateRequest) -> Result<LocateReport, LocateError> {
    let entry = crate::maps::locate(inputs);
    move |request| entry.locate(request)
}

// resources/maps/locate/entry.rs
pub struct LocateInputs { pub configuration: u32 }

pub fn locate(inputs: LocateInputs) -> LocateEntry<impl LocateUseCase> {
    super::composition::build(inputs)
}

pub struct LocateEntry<U: LocateUseCase> {
    workflow: U,
}

impl<U: LocateUseCase> LocateEntry<U> {
    pub(crate) fn new(workflow: U) -> Self {
        Self { workflow }
    }

    pub fn locate(&self, request: LocateRequest) -> Result<LocateReport, LocateError> {
        let checked = CheckedRequest::try_from(LocateSchema { input: request.input })?;
        self.workflow.locate(checked).map_err(Into::into)
    }
}

// resources/maps/locate/composition.rs
pub(crate) fn build(inputs: LocateInputs) -> LocateEntry<impl LocateUseCase> {
    let workflow = coordinates::factory::locate(inputs.configuration);
    compose(MapsLocateParts { workflow })
}

pub(crate) fn compose<U: LocateUseCase>(parts: MapsLocateParts<U>) -> LocateEntry<U> {
    LocateEntry::new(parts.workflow)
}
```

The caller can reuse the returned function. It owns the entry, which owns the workflow. Each invocation borrows the same workflow and takes a fresh request.

```rust
let locate = api::factory::locator(api::maps::LocateInputs { configuration: 9 });
let report = locate(api::maps::LocateRequest { input: 4 })?;
```

Only the private `build` chooses the coordinates implementation. A test can inject a substitute through `compose` and exercise the same validation and error mapping.

The SDK checks module declarations, reachable operations, public exports, type ownership and composition boundaries. Each owner reports its own unfilled slots. Before the shared crate factory, the isolated example produced 32 slot diagnostics in both `tm check` and a Rust test build with a minimal module root. Other structural checks remain active, including missing crate registration. The completed integration still needs a product build and tests.

To add a sibling, run `tm scaffold idiomatic.arch/entry --at api/src/resources/maps/orient`. Declare and export it in the existing resource module. Scaffolding preserves authored files.

## Earlier filled example

These results predate the shared crate factory.

The public selector `maps::locate(LocateInputs { configuration: 9 })` delegates to the private builder. The injected workflow returns 13 for input 4. A replacement through the same composition path returned 12. Changing its multiplier made it return 16 and the assertion failed.

The isolated SDK and coordinates workflow passed TM with zero suppressions. Three unit tests and two doctests passed offline, including zero refusal, overflow conversion and a compile failure for private builder access. The example case runner warned about two unused variants. TM rejected making composition public and calling the builder from the shared injection path. Repeating both scaffold commands preserved all nine filled files. The real product build remains outstanding.
