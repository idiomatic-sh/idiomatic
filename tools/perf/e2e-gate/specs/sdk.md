# Rust SDK proposal

Register `idiomatic.arch/sdk` at `api` once. These commands create the public resource tree and its first operation.

```sh
tm scaffold sdk --at api --set resource=maps --set entry=locate
tm scaffold idiomatic.arch/entry --at api/src/resources/maps/locate
```

```text
api/src/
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

The SDK owns `resources.rs`, `maps.rs` and `locate.rs`. The nested entry owns the six files under `locate/`. Crate packaging and the library root remain with the crate spec.

`maps.rs` keeps the operation module private and exports `LocateEntry` and `LocateError`. Fill two named blanks to export the public `LocateRequest` and `LocateReport`. The handle takes its workflow through `LocateEntry::new(workflow)`. Each call receives only request data. Bind the real workflow in the operation’s composition module.

The SDK checks module declarations, reachable operations, public exports, type ownership and composition boundaries. Each owner reports its own unfilled slots. The isolated example produced 32 slot diagnostics in both `tm check` and a Rust test build with a minimal module root. Other structural checks remain active, including missing crate registration. The completed integration still needs a product build and tests.

To add a sibling, run `tm scaffold idiomatic.arch/entry --at api/src/resources/maps/orient`. Declare and export it in the existing resource module. Scaffolding preserves authored files.

## Rust SDK entry

With `idiomatic.arch/sdk` registered at `api`, scaffold the entry by its directory. The qualified name selects the full spec.

```sh
tm scaffold idiomatic.arch/entry --at api/src/resources/maps/locate
```

```text
api/src/resources/maps/
├── locate.rs
└── locate/
    ├── composition.rs
    ├── entry.rs
    ├── entry_test.rs
    ├── errors.rs
    ├── schemas.rs
    └── schemas_test.rs
```

`LocateEntry<U: LocateUseCase>` stores a private workflow passed to `new(workflow: U)`. The public interface is `locate(&self, request: LocateRequest) -> Result<LocateReport, LocateError>`. Import the inbound trait where the entry and its composition use it. The workflow owns that contract. The SDK adds no parallel trait.

Fill the following inputs.

- Define the public request, report and typed failures. Convert the request through schemas and map refusals before invoking the workflow.
- Specify the caller’s construction inputs and build the workflow in `build`. The shared `compose` path passes the supplied workflow from `MapsLocateParts` to the constructor.
- Supply the schema fields, refusal variants and checked conversion. Fill the case table types, inputs, expected results, workflow setup and conversion under test.

Each of the 30 entry blanks emits a named Rust compilation error and a Tastemaker finding. The entry also checks imports, composition wiring, schema placement and visibility, module reachability, test cases and runners. A fresh sibling produced another 30 findings without a manifest change. Filling a request slot removed one finding, and scaffolding again kept the edit. The filled workflow still needs compilation and behavioral tests against the real implementation.
