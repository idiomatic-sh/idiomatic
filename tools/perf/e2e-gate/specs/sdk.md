# Rust SDK proposal

Register `idiomatic.arch/sdk` at `api` once. These commands create the public resource tree and its first operation.

```sh
tm scaffold sdk --at api --set resource=maps --set entry=locate
tm scaffold idiomatic.arch/entry --at api/src/resources/maps/locate
```

The local scaffold generated the component factory and interface. Its behavior slots still need the owning domain’s types and implementation.

```text
api/src/
├── lib.rs
├── factory.rs
├── resources.rs
└── resources/
    ├── maps.rs
    └── maps/
        ├── locate.rs
        └── locate/
            ├── composition.rs
            ├── factory.rs
            ├── interface.rs
            ├── entry.rs
            ├── entry_test.rs
            ├── errors.rs
            ├── schemas.rs
            └── schemas_test.rs
```

Declare `pub mod factory;` in `src/lib.rs`. The only public constructor is `factory::new`. The caller selects the workflow and settings. The private entry factory binds them once, and the SDK returns an opaque contract. Each call takes a fresh request. With several resources, the one public constructor returns an SDK facade implementing the resource contracts. Each private entry factory still returns its own contract.

The SDK owns `resources.rs`, `maps.rs` and `locate.rs`. The nested entry owns the files under `locate/`. Crate packaging and the library root remain with the crate spec. Keep the operation module private. Publish the request, report and error through the resource module.

The library keeps the resource list private and exports the named resource. The compiled consumer checks the exported trait against the owning operation directory. A sibling’s trait with the same name fails.

```rust
// src/lib.rs
pub mod factory;
mod resources;
pub use resources::maps;
```

The filled scaffold compiled with warnings denied. Its external caller exercised success, an input refusal and a substituted workflow failure. The boundary probe accepted eight imports and found no missing publications.

## How the caller keeps a configured operation

The SDK’s public `factory::new` accepts the caller’s workflow and typed inputs. For each entry, `composition::build` passes the selected parts to `compose(parts, super::factory::new)`. The adjacent entry factory constructs the entry once. Each operation call then takes only its request.

Exercise `build` to check the production entry. An observing constructor passed to the same `compose` can also verify that the original workflow and inputs reach the entry. Keep calculations private and use one production path for every invocation of that entry.

This single-file example groups the entry files under the resource name. Save it as `maps.rs` and run `rustc --edition=2024 maps.rs && ./maps`. Here the caller supplies a checked addition workflow. In a workspace, pass an operation built by the workflow crate’s own `factory::new`.

```rust
// The workflow owns these types. It imports nothing from the SDK.
pub mod workflow {
    pub struct Location(pub u32);
    pub struct FindRequest { pub start: Location }
    pub struct Overflow;
    pub trait LocateUseCase {
        fn locate(&self, request: FindRequest) -> Result<Location, Overflow>;
    }
}

// SDK vocabulary from src/resources/maps.rs
pub mod maps {
    use super::workflow::{FindRequest, LocateUseCase, Location, Overflow};
    #[derive(Debug, PartialEq, Eq)]
    pub struct Coordinate(pub u32);
    pub struct LocateInputs { pub minimum: Coordinate }
    pub struct LocateRequest { pub input: Coordinate }
    #[derive(Debug, PartialEq, Eq)]
    pub struct LocateReport { pub output: Coordinate }
    #[derive(Debug, PartialEq, Eq)]
    pub enum LocateError { BelowMinimum, Overflow }

    // interface.rs
    mod interface {
        use super::{LocateError, LocateReport, LocateRequest};

        pub trait LocateEntryServicePort {
            fn locate(&self, request: LocateRequest) -> Result<LocateReport, LocateError>;
        }
    }
    pub use interface::LocateEntryServicePort;

    mod entry {
        use super::interface::LocateEntryServicePort;
        use super::*;
        pub(super) struct LocateEntryService<U> {
            workflow: U,
            inputs: LocateInputs,
        }

        impl<U: LocateUseCase> LocateEntryService<U> {
            pub(super) fn new(workflow: U, inputs: LocateInputs) -> Self {
                Self { workflow, inputs }
            }

        }

        impl<U: LocateUseCase> LocateEntryServicePort for LocateEntryService<U> {
            fn locate(&self, request: LocateRequest) -> Result<LocateReport, LocateError> {
                if request.input.0 < self.inputs.minimum.0 {
                    return Err(LocateError::BelowMinimum);
                }
                self.workflow.locate(FindRequest { start: Location(request.input.0) })
                    .map(|location| LocateReport { output: Coordinate(location.0) })
                    .map_err(|Overflow| LocateError::Overflow)
            }
        }
    }

    pub(crate) mod factory {
        use super::*;

        pub(crate) fn new(workflow: impl LocateUseCase, inputs: LocateInputs) -> impl LocateEntryServicePort {
            entry::LocateEntryService::new(workflow, inputs)
        }
    }

    pub(crate) mod composition {
        use super::*;

        pub(crate) struct MapsLocateParts<U: LocateUseCase> {
            pub(crate) workflow: U,
            pub(crate) inputs: LocateInputs,
        }

        pub(crate) fn compose<U: LocateUseCase, T: LocateEntryServicePort>(
            parts: MapsLocateParts<U>,
            bind: impl FnOnce(U, LocateInputs) -> T,
        ) -> T {
            bind(parts.workflow, parts.inputs)
        }

        pub(crate) fn build(
            workflow: impl LocateUseCase,
            inputs: LocateInputs,
        ) -> impl LocateEntryServicePort {
            compose(MapsLocateParts { workflow, inputs }, super::factory::new)
        }
    }
}

// src/factory.rs
pub mod factory {
    use super::maps::*;
    use super::workflow::LocateUseCase;

    pub fn new(workflow: impl LocateUseCase, inputs: LocateInputs) -> impl LocateEntryServicePort {
        super::maps::composition::build(workflow, inputs)
    }
}

// Caller
use maps::{LocateEntryServicePort, Coordinate, LocateError, LocateInputs, LocateReport, LocateRequest};
use workflow::{FindRequest, LocateUseCase, Location, Overflow};

struct Offset(u32);

struct Add { offset: Offset }
impl LocateUseCase for Add {
    fn locate(&self, request: FindRequest) -> Result<Location, Overflow> {
        request.start.0.checked_add(self.offset.0).map(Location).ok_or(Overflow)
    }
}

fn main() {
    let workflow = Add { offset: Offset(9) };
    let locate = factory::new(workflow, LocateInputs { minimum: Coordinate(1) });
    let request = LocateRequest { input: Coordinate(4) };
    assert_eq!(locate.locate(request), Ok(LocateReport { output: Coordinate(13) }));
    assert_eq!(locate.locate(LocateRequest { input: Coordinate(0) }), Err(LocateError::BelowMinimum));
    assert_eq!(locate.locate(LocateRequest { input: Coordinate(4_294_967_295) }), Err(LocateError::Overflow));

    let other = factory::new(Add { offset: Offset(2) }, LocateInputs { minimum: Coordinate(1) });
    let request = LocateRequest { input: Coordinate(4) };
    assert_eq!(other.locate(request), Ok(LocateReport { output: Coordinate(6) }));
}
```

## Verification

The single-file example compiled with warnings denied and passed the caller assertions. Importing the private entry from the caller failed with E0603. This checks Rust visibility and execution. The generated multi-file layout and the complete product build still need verification.

## Current SDK recorder and provider registration

Create the registration bundle with the recorder you want to observe. The SDK uses that recorder to register providers, build worker dictionaries and trees, and run or validate queries. Clones of the recorder must share its state. Keep a clone if you need to inspect the recorded events.

This example uses the `recording` feature of `idiomatic-instrumentation`.

```rust
use instrumentation::recording::Recorder;
use ryo::query::{LanguageRegistrations, Linter, MemoryBudget, Runner, Validator, WorkerPool, cache, report};

let recorder = Recorder::default();
let languages = LanguageRegistrations::instrumented(recorder.clone());
let pool = WorkerPool::current_thread(recorder.clone());
let validator = Validator::instrumented(languages.clone());
let runner = Runner::instrumented(languages.clone(), pool.clone(), MemoryBudget::Unbounded);
let linter = Linter::instrumented(languages, pool, cache::off(), report::off());
```

To read Rust files, register the Rust provider before constructing the entries. The SDK supplies its recorder, dictionary service and ordinary registrar. The caller selects the manifest classifier and observation context.

```rust
languages.register_provider(|kit, dictionaries, registrar| {
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::ProjectInputsServicePort::files(ryo_language::factory::new(kit.clone())),
        context: ryo_language::ProjectInputsServicePort::context(ryo_language::factory::new(kit.clone())),
    };
    ryo_rust::factory::new(kit, dependencies, dictionaries, registrar)
})?;
```

For a custom provider, use `languages.register_walk(name, build, make_factory, make_project)`. The SDK invokes `make_factory` once with its instruments and selected dictionary service. Bind both to the worker factory. Each reader gets its own walk. The SDK validates the vocabulary and shares the same choice of dictionary service with the query workers. Providers with settings can use `register_provider` with a closure that forwards the supplied kit, dictionary service and registrar to their factory and passes the typed settings last.

### Migrating existing SDK callers

- Select the recorder once with `LanguageRegistrations::instrumented(kit)`. The instrumented constructors for `Linter`, `Runner`, and `Validator` now use the bundle's recorder. Remove the separate kit argument from those calls. A single bundle can no longer mix different instrument types or select a second recorder for execution.
- Call the provider's `factory::new` inside `languages.register_provider`. For custom languages, pass constructors for the worker factory and project engine to `register_walk`. Invalid vocabulary now returns `RegistrationError::FixedNames`.
- For silent applications, replace `LanguageRegistrations::default()` with `LanguageRegistrations::instrumented(instrumentation::Off)`. Let Rust infer the dictionary service type. A custom walk factory now takes `|kit, dictionaries|` and the project constructor still takes `|kit|`.
