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
│   ├── factory.rs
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

Declare `pub mod factory;` in `src/lib.rs`. As in every crate, `src/factory.rs` exposes public constructors that accept the edge’s choices and return opaque contracts. Each command keeps its wiring private in `src/resources/<resource>/<command>/composition.rs`.

Fill the allocator and process startup in `main.rs`. Define the project, working directory, store, build and write policy types that the CLI needs in `Edge`. Parse options once in `resources.rs`, build the edge and dispatch to the selected resource. Each command's composition root selects concrete dependencies and passes its operation, settings and output to the constructor. The CLI owns no shared composition module.

Implement presentation, error remedies, timing, progress, paging and dry-run behavior. Supply the parser and runtime dependencies in the owning crate. Complete the unit, binary, tree, README and installation tests. The tree test writes the required `tests/command_tree/surface.txt` when run with `SNAPSHOTS=overwrite`. A CLI with its own `src/output/render.rs` uses the caller-driven presentation layout and omits the local timing and dry-run modules.

## How the command receives its operation

This abridged proposal fills the lamp example with a workflow named `lighting`. The workflow owns the public `LightUseCase` contract and its request, report and error. The CLI owns argument checking, presentation and process status. Imports, parser derives and error presentation are omitted.

```rust
// lighting/src/inbound/use_cases/light/interface.rs
pub trait LightUseCase {
    fn light(&self, request: LightRequest) -> Result<LightReport, LightError>;
}

// apps/prism/src/factory.rs
pub fn light(client: impl LampClient, kit: impl Instruments) -> impl LightUseCase {
    lighting::factory::light(client, kit)
}

// resources/lamp/light/composition.rs
pub(crate) fn build(
    connections: LampLightConnections, settings: Settings, output: Output,
) -> LightCommand<impl LightUseCase> {
    let operation = crate::factory::light(connections.client, settings.kit.clone());
    compose(LampLightParts { operation, settings, output })
}

pub(crate) fn compose<U: LightUseCase>(parts: LampLightParts<U>) -> LightCommand<U> {
    LightCommand::new(parts.operation, parts.settings, parts.output)
}

// resources/lamp/light/command.rs
pub(crate) struct LightCommand<U: LightUseCase> {
    operation: U,
    settings: Settings,
    output: Output,
}

impl<U: LightUseCase> LightCommand<U> {
    pub(crate) fn new(operation: U, settings: Settings, output: Output) -> Self {
        Self { operation, settings, output }
    }

    pub(crate) fn run(&self, arguments: LightArguments) -> Outcome {
        let schema = LightSchema { input: arguments.input };
        let request = match LightRequest::try_from(schema) {
            Ok(request) => request,
            Err(error) => return self.output.refusal(error),
        };
        self.output.present(self.operation.light(request), &self.settings)
    }
}
```

The resource dispatcher opens the client before construction and calls the command in one line.

```rust
light::composition::build(connections, settings, output).run(arguments)
```

A test can pass a fake `LightUseCase` to `compose` in the same parts struct. The constructor moves that exact operation into the command. Calling `run` borrows it and consumes only the arguments.

### Earlier CLI and command verification

These results predate the shared crate factory.

Verified the combined specs on the released `tm 0.1.4` binary. The new CLI rule inspects executable calls inside their owning functions, including the declared library’s command entry and the binding passed to resource dispatch. The command rule accepts `pub` and `pub(crate)` argument types. The template separately requires the parser derive. These syntax checks complement compilation and runtime tests. They do not prove arbitrary control flow.

- A fresh `tm scaffold idiomatic.arch/cli --at apps/lantern --set resource=lamp --set command=light` produced 34 files, with 68 CLI blanks and 45 command blanks. All 113 received individual findings. No dedicated renderer or product feature appeared.
- A disposable copy of Asymptote’s CLI used its real core and values crates. The isolated TM manifest applied the current CLI and crate specs. To migrate the copy, I renamed `Remedy` and `Encoded` to their `ServicePort` names, gated the command fixtures with `cfg(test)`, and removed ignore directives for rules outside this isolated check. No production files changed.
- The filled copy passed `tm check` with zero findings or suppressions. `cargo test --locked --offline -p idiomatic-sh-asymptote --lib --test command_line --test command_tree` passed 56 library, 7 binary and 11 command tree tests.
- Changing the startup library, disconnecting `run_from`, forwarding a different edge and restricting command arguments to `pub(super)` produced four separate findings. Restoring the copy returned it to zero.
- Replacing its timing module and phase files with the new scaffold and running `cargo test --locked --offline -p idiomatic-sh-asymptote --lib --no-run` rejected all eight observer and observer-test blanks without enabling a feature. The two observer blanks were also reached during the ordinary library build.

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
