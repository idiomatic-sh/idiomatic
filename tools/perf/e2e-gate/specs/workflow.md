# nu-hex workflow proposal

The workflow crate composes `idiomatic.arch/nu-hex`. In an isolated workspace with the spec registered at `workflows/{workflow}`, name the inbound operation and the application service independently. Generate the optional parts explicitly.

```sh
tm scaffold idiomatic.arch/nu-hex --at workflows/atlas --set application=weigh --set use-case=plan --set port=archive
tm scaffold idiomatic.arch/application-service --at workflows/atlas/src/application/weigh
tm scaffold idiomatic.arch/use-case --at workflows/atlas/src/inbound/use_cases/plan
```

```text
workflows/atlas
└── src
    ├── application
    │   ├── weigh
    │   │   ├── interface.rs
    │   │   ├── service.rs
    │   │   └── service_test.rs
    │   └── weigh.rs
    ├── application.rs
    ├── factory.rs
    ├── inbound
    │   ├── use_cases
    │   │   ├── plan
    │   │   │   ├── acceptance.feature
    │   │   │   ├── acceptance.rs
    │   │   │   ├── errors.rs
    │   │   │   ├── fixtures
    │   │   │   │   └── contract.rs
    │   │   │   ├── fixtures.rs
    │   │   │   ├── interface.rs
    │   │   │   ├── service.rs
    │   │   │   ├── service_test.rs
    │   │   │   ├── types.rs
    │   │   │   ├── use_case.rs
    │   │   │   └── use_case_test.rs
    │   │   └── plan.rs
    │   └── use_cases.rs
    ├── inbound.rs
    ├── outbound.rs
    └── outbound/
        ├── archive.rs
        └── archive/
```

Declare `pub mod factory;` and `pub mod inbound;` in `src/lib.rs`. Keep application and outbound modules private. As in every crate, `src/factory.rs` exposes public constructors. The edge chooses the dependencies and instruments. The factory binds them and returns `impl PlanUseCase`. The port’s own `outbound/archive/factory.rs` constructs the private adapter.

**Application service.** `WeighService::new(dependency, kit)` retains the collaborator and instruments. Bind the collaborator trait and the operation’s actual request, report and error types. Implement the service contract with a request-only method. Supply the behavioral proof through that contract.

**Inbound use case.** `PlanUseCaseImpl::new(operation, kit)` binds the operation and instruments once. `PlanUseCase::plan(&self, request)` accepts only caller data. Define `PlanRequest`, `PlanReport` and `PlanError`, implement orchestration and translate the result into the inbound vocabulary. Select implementations at composition. No name links `plan` to `weigh` automatically. Keep the optional local service and its proof only for an implementation private to this use case.

**Evidence.** Supply accepted and refused cases in `fixtures/contract.rs`, exercise the injected subject, supply the acceptance steps and populate the feature examples. Check each remaining slot with `tm check`. After filling and wiring the crate, run the owning crate’s tests. To verify independent discovery, repeat the commands under `workflows/stream` with `pace` and `order`. Omitting `--set application=…` skips the application namespace.

## Outbound port and adapter

The owning workflow discovers the port and its adapters by directory. Run these commands from the workspace root. Scaffold the implementation before generating the factory so it can name the constructor.

```sh
tm scaffold idiomatic.arch/port/interface --at workflows/atlas/src/outbound/archive
tm scaffold idiomatic.arch/adapter --at workflows/atlas/src/outbound/archive/adapters/disk
tm scaffold adapter-module --at workflows/atlas/src/outbound/archive --set implementation=disk
tm scaffold idiomatic.arch/port/adapters --at workflows/atlas/src/outbound/archive
tm scaffold port --at workflows/atlas/src/outbound/archive
tm scaffold port-module --at workflows/atlas --set port=archive
tm scaffold outbound --at workflows/atlas --set port=archive
```

```text
src/outbound/archive/
├── adapters.rs
├── adapters/
│   ├── disk.rs
│   └── disk/
│       ├── adapter.rs
│       ├── adapter_test.rs
│       └── settings.rs
├── errors.rs
├── factory.rs
├── fixtures.rs
├── fixtures/
│   ├── contract.rs
│   ├── fake.rs
│   └── fake_test.rs
├── interface.rs
└── types.rs
```

`ArchiveOutboundPort::archive(&self, request: ArchiveRequest)` returns `Result<ArchiveReport, ArchiveError>`. Fill the public data fields and typed failures. The composition root supplies settings, a client and instruments to `factory::disk`, which calls `ArchiveDiskAdapter::new` and returns `impl ArchiveOutboundPort`. Bind the owner’s data and error types, implement the operation and map failures into the port error.

The fake and real adapter both call the port's `fixtures::contract::check` in tests. Supply independent success and failure expectations, implement the fake and bind the real test dependencies. Register the modules in the owning crate. Run `tm check` and `cargo test` there. TM checks the owner binding, factory shape, plain data, error declaration, contract calls and each open slot. The existing filled error declaration requires `thiserror::Error`.

## Atlas from the caller’s side

The edge opens a file and chooses the offset, instruments and constructor. A request supplies just a record number. At offset one the first record contains 42, so the disk-backed operation returns 84. The embedded implementation answers the same request with 61.

```rust
use atlas::factory;
use atlas::inbound::use_cases::plan::{
    errors::PlanError, interface::PlanUseCase, types::{PlanReport, PlanRequest},
};
use std::io::Write;
let mut file = tempfile::tempfile().unwrap();
file.write_all(&[0, 42]).unwrap();
let operation = factory::build(file, 1, instrumentation::Off);
assert_eq!(operation.plan(PlanRequest { input: 0 }), Ok(PlanReport { output: 84 }));
assert_eq!(operation.plan(PlanRequest { input: 1 }), Err(PlanError::Missing));
assert_eq!(
    operation.plan(PlanRequest { input: u64::MAX }),
    Err(PlanError::Unavailable(std::io::ErrorKind::InvalidInput)),
);
let embedded = factory::embedded(instrumentation::Off);
assert_eq!(embedded.plan(PlanRequest { input: 0 }), Ok(PlanReport { output: 61 }));
```

### Public interface and factory

Paths below are relative to `workflows/atlas`. The excerpts combine adjacent files and omit some imports, attributes and comments. A `pub` item under the private `application` or `outbound` module stays internal to Atlas.

```rust
// src/lib.rs
mod application;
pub mod factory;
pub mod inbound;
mod outbound;

// src/inbound/use_cases/plan/types.rs
pub struct PlanRequest { pub input: u64 }
pub struct PlanReport { pub output: u16 }

// src/inbound/use_cases/plan/errors.rs
pub enum PlanError {
    Missing,
    Unavailable(std::io::ErrorKind),
}

// src/inbound/use_cases/plan/interface.rs
pub trait PlanUseCase {
    fn plan(&self, request: PlanRequest) -> Result<PlanReport, PlanError>;
}
```

Both constructors return `impl PlanUseCase`. The disk path gives the archive to `WeighService`. The embedded path supplies the use case’s local `PlanService` instead.

```rust
// src/factory.rs
use crate::application::weigh::service::WeighService;
use crate::inbound::use_cases::plan::{
    interface::PlanUseCase, service::PlanService, use_case::PlanUseCaseImpl,
};
use instrumentation::Instruments;

pub fn build(client: std::fs::File, offset: u64, kit: impl Instruments) -> impl PlanUseCase {
    let archive = crate::outbound::archive::factory::disk(
        offset,
        crate::outbound::archive::factory::Connection(client),
        kit.clone(),
    );
    let operation = WeighService::new(archive, kit.clone());
    PlanUseCaseImpl::new(operation, kit)
}

pub fn embedded(kit: impl Instruments) -> impl PlanUseCase {
    PlanUseCaseImpl::new(PlanService::new(kit.clone()), kit)
}
```

### Reading a record

The private port factory wraps the settings and calls `ArchiveDiskAdapter::new`. The disk adapter retains the client, settings and instruments. Its Unix positional read reports overflow and I/O failures in the port’s own vocabulary.

```rust
// src/outbound/archive/types.rs
pub struct ArchiveRequest { pub input: u64 }
pub struct ArchiveReport { pub output: u8 }

// src/outbound/archive/errors.rs
pub enum ArchiveError { Failure(std::io::ErrorKind) }

// src/outbound/archive/interface.rs
pub trait ArchiveOutboundPort {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError>;
}

// src/outbound/archive/adapters/disk/settings.rs
pub(crate) struct ArchiveDiskSettings { pub(crate) value: u64 }

// src/outbound/archive/adapters/disk/connection.rs
pub(crate) struct Connection(pub(crate) std::fs::File);

// src/outbound/archive/factory.rs
pub(crate) use super::adapters::disk::connection::Connection;
/// The disk archive adapter, built from the clients the edge passes.
#[must_use]
pub fn disk(
    settings: u64,
    client: Connection,
    kit: impl instrumentation::Instruments,
) -> impl crate::outbound::archive::interface::ArchiveOutboundPort {
    super::adapters::disk::adapter::ArchiveDiskAdapter::new(
        super::adapters::disk::settings::ArchiveDiskSettings { value: settings },
        client,
        kit,
    )
}
```

```rust
// src/outbound/archive/adapters/disk/adapter.rs
use super::connection::Connection as Client;
use super::settings::ArchiveDiskSettings;

pub(crate) struct ArchiveDiskAdapter<I: Instruments> {
    kit: I,
    settings: ArchiveDiskSettings,
    client: Client,
}

impl<I: Instruments> ArchiveDiskAdapter<I> {
    pub(crate) fn new(settings: ArchiveDiskSettings, client: Client, kit: I) -> Self {
        Self {
            settings,
            client,
            kit,
        }
    }
}

impl<I: Instruments> ArchiveOutboundPort for ArchiveDiskAdapter<I> {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError> {
        self.kit
            .measure(instrumentation::point_literal(b"archive.read"), || {
                use std::os::unix::fs::FileExt;
                let offset = self
                    .settings
                    .value
                    .checked_add(request.input)
                    .ok_or(ArchiveError::Failure(std::io::ErrorKind::InvalidInput))?;
                let mut bytes = [0];
                self.client
                    .0
                    .read_exact_at(&mut bytes, offset)
                    .map_err(|err| ArchiveError::Failure(err.kind()))?;
                Ok(ArchiveReport { output: bytes[0] })
            })
    }
}
```

### Weighing a record

Add `pub(crate) mod errors;` to `src/application/weigh.rs` for the application’s own error. The service doubles the byte after widening it to `u16`. An unexpected end of file means the weight is missing. Other failures retain the error kind.

```rust
// src/application/weigh/errors.rs
pub enum WeighError {
    Missing,
    Unavailable(std::io::ErrorKind),
}

// src/application/weigh/interface.rs
pub trait WeighServicePort {
    fn weigh(&self, request: u64) -> Result<u16, super::errors::WeighError>;
}

// src/application/weigh/service.rs
use super::errors::WeighError;
use super::interface::WeighServicePort;
use crate::outbound::archive::errors::ArchiveError;
use crate::outbound::archive::interface::ArchiveOutboundPort as DependencyPort;
use instrumentation::Instruments;
use std::primitive::{u16 as WeighReport, u64 as WeighRequest};

pub struct WeighService<D: DependencyPort, I: Instruments> {
    dependency: D,
    kit: I,
}

impl<D: DependencyPort, I: Instruments> WeighService<D, I> {
    #[must_use]
    pub fn new(dependency: D, kit: I) -> Self {
        Self { dependency, kit }
    }
}

impl<D: DependencyPort, I: Instruments> WeighServicePort for WeighService<D, I> {
    fn weigh(&self, request: WeighRequest) -> Result<WeighReport, WeighError> {
        self.kit
            .measure(instrumentation::point_literal(b"archive.weigh"), || {
                self.dependency
                    .archive(crate::outbound::archive::types::ArchiveRequest { input: request })
                    .map(|report| u16::from(report.output) * 2)
                    .map_err(|error| match error {
                        ArchiveError::Failure(std::io::ErrorKind::UnexpectedEof) => {
                            WeighError::Missing
                        }
                        ArchiveError::Failure(kind) => WeighError::Unavailable(kind),
                    })
            })
    }
}
```

### Returning the plan

The use case calls the injected operation through `WeighServicePort`. It translates `WeighError` into the public `PlanError` without importing the archive contract.

```rust
// src/inbound/use_cases/plan/use_case.rs
use super::errors::PlanError;
use super::interface::PlanUseCase;
use super::types::{PlanReport, PlanRequest};

use crate::application::weigh::errors::WeighError;
use crate::application::weigh::interface::WeighServicePort as OperationServicePort;
use instrumentation::Instruments;

pub(crate) struct PlanUseCaseImpl<S: OperationServicePort, I: Instruments> {
    operation: S,
    kit: I,
}

impl<S: OperationServicePort, I: Instruments> PlanUseCaseImpl<S, I> {
    #[must_use]
    pub(crate) fn new(operation: S, kit: I) -> Self {
        Self { operation, kit }
    }
}

impl<S: OperationServicePort, I: Instruments> PlanUseCase for PlanUseCaseImpl<S, I> {
    fn plan(&self, request: PlanRequest) -> Result<PlanReport, PlanError> {
        let result = self
            .kit
            .measure(instrumentation::point_literal(b"archive.plan"), || {
                self.operation.weigh(request.input)
            });
        match result {
            Ok(output) => Ok(PlanReport { output }),
            Err(WeighError::Missing) => Err(PlanError::Missing),
            Err(WeighError::Unavailable(kind)) => Err(PlanError::Unavailable(kind)),
        }
    }
}
```

The alternative service lives beside this use case. It implements the same application contract and needs only the instruments.

```rust
// src/inbound/use_cases/plan/service.rs
use crate::application::weigh::errors::WeighError as Error;
use crate::application::weigh::interface::WeighServicePort as OperationServicePort;
use instrumentation::Instruments;
use std::primitive::{u16 as Report, u64 as Request};

pub(crate) struct PlanService<I: Instruments> {
    kit: I,
}

impl<I: Instruments> PlanService<I> {
    #[must_use]
    pub(crate) fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> OperationServicePort for PlanService<I> {
    fn weigh(&self, request: Request) -> Result<Report, Error> {
        self.kit.measure(
            instrumentation::point_literal(b"embedded.weigh"),
            || match request {
                0 => Ok(61),
                _ => Err(Error::Missing),
            },
        )
    }
}
```

### Rust verification

The isolated Atlas example passed seven tests, including the shared fake and disk contract and a three-step Cucumber scenario. The caller doctest above passed. Five compile-fail doctests checked that callers cannot import either service, `WeighError`, the use case implementation or the disk adapter. The case runner warned about two unused variants.

## Factory verification

The filled Atlas example passed TM 0.1.4 without suppressions. Seven Rust tests, three acceptance steps and the public caller doctest passed. Five compile-fail doctests covered the inbound implementation, its local service, the application service, the application error and the disk adapter. The case runner warned about two unused variants. No inbound module refers to `ArchiveError`.

## Earlier workflow verification

The following historical results predate the shared crate factory.

Two independent workflows generated 35 files each. After adding a library root declaring private application and outbound modules and public inbound and composition modules, both TM and a Rust test build rejected all 53 named blanks in each workflow. A second scaffold preserved the file hashes. The test build caught a missing link to the acceptance module during development. The generated module now includes that test.

The first render has no third-party imports. Filled error declarations still require a binding for the error derive. Production integration remains open.

### Earlier filled example

An isolated workflow filled all 35 files and added an optional connection wrapper for a caller-supplied file. The composition root supplied the same instruments to the disk adapter, application service and inbound operation. The optional local service implements the application contract’s `weigh` method. Its name must match that contract when filling the scaffold.

TM passed with zero suppressions. Seven Rust tests, a public caller doctest and four compile-fail doctests passed. The tests included the fake and real disk adapter through the same contract and a three-step Cucumber scenario. Scaffolding again preserved every source file hash.

A separate caller read the byte 42 through the public operation and received a weight of 84. Reading past the end returned `PlanError::Missing`. The alternate implementation returned 61 for the same request. Importing either service, the inbound implementation or the disk adapter failed with E0603.

Changing the multiplier from two to three failed the application test, inbound contract and acceptance scenario with 126 instead of 84. Restoring it returned the suite to green. This example used Unix positional reads. The shared case runner warned about two unused variants.
