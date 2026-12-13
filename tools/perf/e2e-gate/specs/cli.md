# Rust CLI proposal

In a Rust workspace that depends on `idiomatic.arch`, register one CLI entry alongside the owning crate. This example renders the binary `beacon` into `apps/prism`. The resource and verb come from the scaffold invocation.

```toml
[[specs]]
spec = "idiomatic.arch/cli"
include = ["apps/{app}"]
params = { product = "beacon", library = "beacon", probe = "light", languages = "none", markdown = "absent", writes = [] }
```

```sh
tm scaffold idiomatic.arch/cli --at apps/prism --set resource=lamp --set command=light
```

```text
apps/prism
├── LICENSE
├── src
│   ├── edge.rs
│   ├── main.rs
│   ├── outcome
│   │   ├── remedy.rs
│   │   └── remedy_test.rs
│   ├── outcome.rs
│   ├── outcome_test.rs
│   ├── output
│   │   ├── dry_run.rs
│   │   ├── dry_run_test.rs
│   │   ├── pager.rs
│   │   ├── pager_test.rs
│   │   ├── progress.rs
│   │   └── progress_test.rs
│   ├── output.rs
│   ├── output_test.rs
│   ├── resources
│   │   ├── lamp
│   │   │   ├── light
│   │   │   │   ├── command.rs
│   │   │   │   ├── command_test.rs
│   │   │   │   ├── composition.rs
│   │   │   │   ├── composition_test.rs
│   │   │   │   ├── connections.rs
│   │   │   │   ├── fixtures.rs
│   │   │   │   ├── schemas.rs
│   │   │   │   └── schemas_test.rs
│   │   │   └── light.rs
│   │   └── lamp.rs
│   ├── resources.rs
│   ├── timings
│   │   ├── phases.rs
│   │   └── phases_test.rs
│   ├── timings.rs
│   └── timings_test.rs
└── tests
    ├── command_line.rs
    ├── command_tree.rs
    ├── readme.rs
    └── smoke.rs
```

Fill the allocator and process startup in `main.rs`. Define the project, working directory, store, build and write policy types that the CLI needs in `Edge`. Parse options once in `resources.rs`, build the edge and dispatch to the selected resource. Each command's composition root selects concrete dependencies and passes its operation, settings and output to the constructor. The CLI owns no shared composition module.

Implement presentation, error remedies, timing, progress, paging and dry-run behavior. Supply the parser and runtime dependencies in the owning crate. Complete the unit, binary, tree, README and installation tests. The tree test writes the required `tests/command_tree/surface.txt` when run with `SNAPSHOTS=overwrite`. A CLI with its own `src/output/render.rs` uses the caller-driven presentation layout and omits the local timing and dry-run modules.

The isolated CLI and command scaffold produced 34 files. Released `tm check` reported all 112 named slots once each, including 68 owned by the CLI. Rust rejected all 68 CLI slots and all 44 command slots in test builds of the generated files. The filled product integration is still open. Repeating the command preserved every file. Run `tm check` and the crate's tests after filling the slots and registering modules in the crate root.

## Command

Register `idiomatic.arch/command` once with `include = ["src/{resource}/{part}"]` in a Rust workspace that depends on `idiomatic.arch`. Run the following from its root.

```sh
tm scaffold command --at src/journals/post
```

```text
src/journals/post/
├── command.rs
├── command_test.rs
├── composition.rs
├── composition_test.rs
├── connections.rs
├── fixtures.rs
├── schemas.rs
└── schemas_test.rs
```

Import the inbound trait as `PostUseCase` with parent visibility. The composition root's `build` selects the implementation. `compose` forwards the operation, settings and output from `JournalsPostParts<U>` to `PostCommand::new`. The command stores them privately. Only `PostArguments` enters `run(&self, arguments)`.

Fill the parser and argument fields, settings, output and outcome types. Convert `PostSchema` into the checked request, call the supplied operation and present its answer. Supply handle types and opening logic when needed. Connections, composition tests and fixtures are optional placements. Remove unused optional files and their references. Register modules in the owning crate and fill the case tables, subjects and fixtures with real inputs and observable expectations.

Run `tm check` and the owning crate's `cargo test`. Each remaining `compile_error!("TM: …")` is a separate finding. Existing checks cover the Clap arguments declaration, schema conversion and visibility, module reachability, composition boundaries, fixtures, case tables and matching runners. Scaffold a sibling with `tm scaffold command --at src/orders/review` using the same registration.
