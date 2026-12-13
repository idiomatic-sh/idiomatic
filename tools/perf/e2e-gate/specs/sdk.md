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

`maps.rs` keeps the operation module private and exports `locate`, `LocateInputs`, `LocateEntry` and `LocateError`. Fill two named blanks to export the public `LocateRequest` and `LocateReport`. The handle takes its workflow through `LocateEntry::new(workflow)`. Each call receives only request data. Bind the real workflow in the operation’s composition module.

The SDK checks module declarations, reachable operations, public exports, type ownership and composition boundaries. Each owner reports its own unfilled slots. The isolated example produced 32 slot diagnostics in both `tm check` and a Rust test build with a minimal module root. Other structural checks remain active, including missing crate registration. The completed integration still needs a product build and tests.

To add a sibling, run `tm scaffold idiomatic.arch/entry --at api/src/resources/maps/orient`. Declare and export it in the existing resource module. Scaffolding preserves authored files.

## Filled example

The public selector `maps::locate(LocateInputs { configuration: 9 })` delegates to the private builder. The injected workflow returns 13 for input 4. A replacement through the same composition path returned 12. Changing its multiplier made it return 16 and the assertion failed.

The isolated SDK and coordinates workflow passed TM with zero suppressions. Three unit tests and two doctests passed offline, including zero refusal, overflow conversion and a compile failure for private builder access. The example case runner warned about two unused variants. TM rejected making composition public and calling the builder from the shared injection path. Repeating both scaffold commands preserved all nine filled files. The real product build remains outstanding.
