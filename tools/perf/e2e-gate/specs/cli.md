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

The local scaffold generated the component factory and interface. Its behavior slots still need the owning domain’s types and implementation.

```text
apps/prism
├── LICENSE
├── src
│   ├── edge.rs
│   ├── factory.rs
│   ├── lib.rs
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
│   │   │   │   ├── connections_test.rs
│   │   │   │   ├── factory.rs
│   │   │   │   ├── interface.rs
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

The binary selects each workflow, typed settings and output once. The library exports `factory::new`, the command tree, and the typed startup and command-line values. The runner returned by the public factory keeps these choices until the resource tree finishes parsing. The selected command’s match arm owns the setup slot. For a command with clients, call its `connections::connect(&settings)` there, handle a failed connection and pass prepared inputs to `composition::build`. A refusal during argument parsing opens nothing.

```rust
// main.rs, after startup has selected the dependencies
let run = beacon::factory::new(
    beacon::resources::StartDirectory(start),
    beacon::resources::BuildIdentity(env!("CARGO_PKG_VERSION")),
    (operation, settings, output),
);
run(beacon::resources::CommandLine(std::env::args_os().collect()))
```

The public factory returns `impl FnOnce(CommandLine) -> ExitCode`. The command interface owns its parser arguments and service port. The selected composition passes the supplied dependencies to the private command factory. The command receives only its arguments.

The caller supplies the output implementation at construction. Pass a schema value implementing `Display` and `serde::Serialize` to presentation. The output module serializes JSON directly to its stream. Verify exact bytes including the final newline and distinguish a closed pipe from a failed write.

Implement presentation, error remedies, timing, progress, paging and dry-run behavior. Supply the parser and runtime dependencies in the owning crate. Complete the unit, binary, tree, README and installation tests. The tree test writes the required `tests/command_tree/surface.txt` when run with `SNAPSHOTS=overwrite`. The example below injects a caller-owned test output. A CLI that owns a renderer uses the [outbound adapter layout](workflow.md#outbound-port-and-adapter) under `src/outbound/output/adapters/<implementation>/`. The renderer factory returns `impl OutputOutboundPort`.

## CLI with a render adapter

When the CLI owns `src/output/render.rs`, TM discovers the adapter. The runner must support console output and byte capture through one command tree. The scaffold adds these roles to the command layout above.

```text
src
├── factory.rs                 public factory::new
├── main.rs                    process choices
├── output
│   └── render.rs              presentation boundary
├── resources.rs               CliRunnerServicePort and CommandLine
└── resources
    ├── factory.rs             private runner construction
    ├── service.rs             shared dispatch
    └── service_test.rs        both destinations and repeated use
```

The binary supplies the recorder alongside the startup values and command dependencies. The factory binds them once. The command line is the only input to each invocation.

```rust
use beacon::resources::{BuildIdentity, CliRunnerServicePort as _, CommandLine, StartDirectory};

let runner = beacon::factory::new(
    StartDirectory(start),
    BuildIdentity(env!("CARGO_PKG_VERSION")),
    kit,
    (operation, settings, output),
);
runner.run(CommandLine(std::env::args_os().collect()))
```

The crate factory returns `impl CliRunnerServicePort`. The component factory owns the concrete constructor. Callers can store the runner in a field parameterized by the port. They can also call `run_captured` on the same runner in a test or replay.

```rust
pub trait CliRunnerServicePort {
    fn run(&self, arguments: CommandLine) -> std::process::ExitCode;
    fn run_captured(&self, arguments: CommandLine) -> (std::process::ExitCode, Vec<u8>);
}
```

Both methods call `self.dispatch`. Allocate a fresh buffer per captured invocation. Measure dispatch with the injected recorder, including parsing and command execution. Treat this duration as inclusive of child spans. Check exact output, exit status, lazy connection after parsing, and recorder balance on failures. The command tree test checks the global dry-run flag for commands declared to write.

## How the command receives its operation

The public `factory::new` accepts the caller’s choices. Each command has one production entry in `composition.rs`. Its `build` gathers the typed parts and calls `compose(parts, super::factory::new)`. The adjacent command factory constructs the command from those parts. Keep private calculations local. A second builder that selects a parser, worker pool or output would create a separate path for tests to miss.

Exercise `build` with distinguishable inputs to check the production choices. Use `compose` with an observing constructor to verify the exact workflow, settings and output reach the command. Both paths use the same field forwarding.

This single-file example isolates the command contract below the binary runner. It groups the command files under the resource name. Save it as `lamp.rs` and run `rustc --edition=2024 lamp.rs && ./lamp`. The binary supplies the workflow, output and settings once. In a workspace, construct the workflow with `lighting::factory::new(client, kit)` before passing it to the CLI. Each invocation supplies only the parsed arguments.

```rust
// The workflow owns LightUseCase, its request, report and failure.
pub mod lamp {
    #[derive(Debug, PartialEq, Eq)]
    pub struct Brightness(pub u8);
    pub struct LightRequest { pub level: Brightness }
    pub struct LightReport { pub applied: Brightness }
    pub enum LightError { Offline }

    pub trait LightUseCase {
        fn light(&self, request: LightRequest) -> Result<LightReport, LightError>;
    }

    // CLI vocabulary
    pub struct LightArguments { pub level: Brightness }
    pub struct Settings { pub maximum: Brightness }
    #[derive(Debug, PartialEq, Eq)]
    pub enum Outcome { Applied(Brightness), Refused, Unavailable }
    pub trait OutputOutboundPort {
        fn present(&self, result: Result<LightReport, LightError>) -> Outcome;
    }

    // interface.rs
    mod interface {
        use super::{LightArguments, Outcome};

        pub trait LightCommandServicePort {
            fn run(&self, arguments: LightArguments) -> Outcome;
        }
    }
    pub use interface::LightCommandServicePort;

    mod command {
        use super::interface::LightCommandServicePort;
        use super::*;
        pub(super) struct LightCommandService<U, O> {
            operation: U,
            settings: Settings,
            output: O,
        }

        impl<U: LightUseCase, O: OutputOutboundPort> LightCommandService<U, O> {
            pub(super) fn new(operation: U, settings: Settings, output: O) -> Self {
                Self { operation, settings, output }
            }

        }

        impl<U: LightUseCase, O: OutputOutboundPort> LightCommandServicePort for LightCommandService<U, O> {
            fn run(&self, arguments: LightArguments) -> Outcome {
                if arguments.level.0 > self.settings.maximum.0 {
                    return Outcome::Refused;
                }
                let request = LightRequest { level: arguments.level };
                self.output.present(self.operation.light(request))
            }
        }
    }

    pub(crate) mod factory {
        use super::*;

        pub(crate) fn new(operation: impl LightUseCase, settings: Settings, output: impl OutputOutboundPort) -> impl LightCommandServicePort {
            command::LightCommandService::new(operation, settings, output)
        }
    }

    pub(crate) mod composition {
        use super::*;

        pub(crate) struct LampLightParts<U: LightUseCase, O: OutputOutboundPort> {
            pub(crate) operation: U,
            pub(crate) settings: Settings,
            pub(crate) output: O,
        }

        pub(crate) fn compose<U: LightUseCase, O: OutputOutboundPort, T: LightCommandServicePort>(
            parts: LampLightParts<U, O>,
            bind: impl FnOnce(U, Settings, O) -> T,
        ) -> T {
            bind(parts.operation, parts.settings, parts.output)
        }

        pub(crate) fn build(
            operation: impl LightUseCase,
            settings: Settings,
            output: impl OutputOutboundPort,
        ) -> impl LightCommandServicePort {
            compose(LampLightParts { operation, settings, output }, super::factory::new)
        }
    }
}

// src/factory.rs
pub mod factory {
    use super::lamp::*;

    pub fn new(operation: impl LightUseCase, settings: Settings, output: impl OutputOutboundPort) -> impl LightCommandServicePort {
        super::lamp::composition::build(operation, settings, output)
    }
}

// Caller
use lamp::{LightCommandServicePort, Brightness, LightArguments, LightError, LightReport, LightRequest,
           LightUseCase, Outcome, OutputOutboundPort, Settings};

// Test doubles supplied by the caller.
struct LocalLamp;
impl LightUseCase for LocalLamp {
    fn light(&self, request: LightRequest) -> Result<LightReport, LightError> {
        Ok(LightReport { applied: request.level })
    }
}

struct Console;
impl OutputOutboundPort for Console {
    fn present(&self, result: Result<LightReport, LightError>) -> Outcome {
        match result {
            Ok(report) => Outcome::Applied(report.applied),
            Err(LightError::Offline) => Outcome::Unavailable,
        }
    }
}

fn main() {
    assert_eq!(Console.present(Err(LightError::Offline)), Outcome::Unavailable);
    let settings = Settings { maximum: Brightness(80) };
    let run = factory::new(LocalLamp, settings, Console);
    assert_eq!(run.run(LightArguments { level: Brightness(72) }), Outcome::Applied(Brightness(72)));
    assert_eq!(run.run(LightArguments { level: Brightness(90) }), Outcome::Refused);

    let settings = Settings { maximum: Brightness(95) };
    let other = factory::new(LocalLamp, settings, Console);
    assert_eq!(other.run(LightArguments { level: Brightness(90) }), Outcome::Applied(Brightness(90)));
}
```

## Verification

A separate filled scaffold compiled with warnings denied. An external caller ran two choices through the generated runner and confirmed refusal before connection setup. The compiled API check accepted seven imports and found no missing publications. The parser, output and workflow were simplified for this trial.

The single-file example compiled with warnings denied and passed the caller assertions. Importing the private command from the caller failed with E0603. This checks Rust visibility and execution. The generated multi-file layout and the complete product build still need verification.

## Ryo provider registration

The generic command spec owns the command, its unit cases and its composition test. If the domain needs a connection, its connection test is mandatory too. The [Ryo CLI spec](../../../../projects/ryo/tastemaker/specs/cli-crate) adds a build script, the registry module and a test of the linked providers. Only the build script writes `src/languages.rs`. Cargo packages reuse the generated file.

The current registry discovers each adapter from its Cargo manifest. It binds the selected file classifier and observation context to each project reader. A provider that declares `src/settings.rs` also receives its typed default settings in the last factory argument. The registry generator has no list of language names.

```rust
use ryo_language::ProjectInputsServicePort as _;

let registered = LanguageRegistry::new(
    kit,
    |kit| ryo_language::factory::new(kit).files(),
    |kit| ryo_language::factory::new(kit).context(),
).connect()?;
```

The substitution test runs both the native classifier and a classifier that recognizes a single custom manifest through every discovered provider. It checks the custom path and a second path that must remain source.

### Target worker selection

The edge supplies named inputs. The generated code takes care of the generic parameters and calls each discovered provider once. Adding another directory requires an entry in Cargo dependencies and a value for its field at the call site. There is no separate provider list in TM.

```rust
let providers = languages::Providers {
    ryo_falcon: (falcon(), Dict),
    ryo_wren: (ChooseSyntax(wren()), Dict),
};
let connections = languages::register(kit.clone(), &mut registrar, providers)?;
```

The example substitutes one syntax service. When a provider declares settings, supply the typed value as the third element of its tuple. The generated call forwards that value after the registrar. The fixed grammar in this example takes four arguments.

```rust
ryo_wren::factory::new(
    kit.clone(),
    providers.ryo_wren.0,
    providers.ryo_wren.1,
    registrar,
)?
```

The local two-provider proof compiled the generated registry with warnings denied. Both configurations returned `[[10, 12, 10], [19, 21, 19]]`. Recorder counts distinguished the substitution. Rust rejected the wrong dictionary instrument type and a private import. The build rejected a third provider missing from Cargo dependencies, linked it after the declaration and refused to overwrite an authored file. This used stand-in providers. A second generated registry combined a fixed grammar and a configured grammar. Swapping the settings file between providers moved the fifth argument with it. With warnings denied, the configured factory received the selected value and Rust rejected a bare integer in its place. The production CLI selects typed defaults until its worker migration.
