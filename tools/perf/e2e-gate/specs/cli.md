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

Declare `pub mod factory;` in `src/lib.rs`. The single public constructor `factory::new` accepts the caller’s workflow, settings and output and returns an opaque contract. The final caller chooses the dependencies in `src/resources/<resource>/<command>/composition.rs`.

Fill the allocator and process startup in `main.rs`. Define the project, working directory, store, build and write policy types that the CLI needs in `Edge`. Parse options once in `resources.rs`, build the edge and dispatch to the selected resource. The composition code passes its chosen operation, settings and output to the constructor. A multi-command CLI returns a single dispatch contract. It owns the commands returned by their private factories and routes typed arguments to the selected command. The CLI owns no shared composition module.

Implement presentation, error remedies, timing, progress, paging and dry-run behavior. Supply the parser and runtime dependencies in the owning crate. Complete the unit, binary, tree, README and installation tests. The tree test writes the required `tests/command_tree/surface.txt` when run with `SNAPSHOTS=overwrite`. The example below injects a caller-owned test output. A CLI that owns a renderer uses the [outbound adapter layout](workflow.md#outbound-port-and-adapter) under `src/outbound/output/adapters/<implementation>/`. The renderer factory returns `impl OutputOutboundPort`.

## How the command receives its operation

This single-file example groups the command files under the resource name. Save it as `lamp.rs` and run `rustc --edition=2024 lamp.rs && ./lamp`. The binary supplies the workflow, output and settings once. In a workspace, construct the workflow with `lighting::factory::new(client, kit)` before passing it to the CLI. Each invocation supplies only the parsed arguments.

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
    pub trait LightCommandServicePort {
        fn run(&self, arguments: LightArguments) -> Outcome;
    }

    mod command {
        use super::*;
        pub(super) struct LightCommand<U, O> {
            operation: U,
            settings: Settings,
            output: O,
        }

        impl<U: LightUseCase, O: OutputOutboundPort> LightCommand<U, O> {
            pub(super) fn new(operation: U, settings: Settings, output: O) -> Self {
                Self { operation, settings, output }
            }

        }

        impl<U: LightUseCase, O: OutputOutboundPort> LightCommandServicePort for LightCommand<U, O> {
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
            command::LightCommand::new(operation, settings, output)
        }
    }
}

// src/factory.rs
pub mod factory {
    use super::lamp::*;

    pub fn new(operation: impl LightUseCase, settings: Settings, output: impl OutputOutboundPort) -> impl LightCommandServicePort {
        super::lamp::factory::new(operation, settings, output)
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

The single-file example compiled with warnings denied and passed the caller assertions. Importing the private command from the caller failed with E0603. This checks Rust visibility and execution. The generated multi-file layout and the complete product build still need verification.
