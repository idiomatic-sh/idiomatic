# nu-hex workflow proposal

This example keeps weighing private to Atlas. See [external composition](composition.md) for the verified split that lets the final caller replace the whole weighing service as well as its source.

The workflow crate composes `idiomatic.arch/nu-hex`. From the Ryo workspace root, name the operation, service, port and implementation. The names are independent. On TM 0.1.7 a single command generates all 47 files. Fill in the domain behavior, dependencies and independent evidence before running the crate.

```sh
tm scaffold idiomatic.ryo/workflow-crate --at crates/workflows/atlas --set use-case=plan --set application=weigh --set port=archive --set implementation=positional
```

Add `--set case=walk/input` to the same command for a 48th file, the capture manifest. Fill the capture with the actual input and expected answer. [The child selection fix](https://github.com/idiomatic-sh/idiomatic/pull/854) added the 27 nested files that 0.1.6 missed.

For a port with multiple adapters, add `--set adapter=positional` to request a nested replay for that implementation. A single implementation uses the flat port replay. If ports share ambiguous adapter names, complete the checked slot in the outbound index. A later scaffold preserves an existing index, including any manual edits.

The generated replay modules are drafts. To include a capture manifest in the same invocation, add `--set case=atlas/boundary` to the first command. Supply the real input, an independently checked result and the production measurement points. The test runner must still execute each selector.

```text
workflows/atlas
├── Cargo.toml
├── README.md
├── benches
│   ├── application
│   │   └── weigh.rs
│   ├── application.rs
│   ├── inbound
│   │   └── use_cases
│   │       └── plan.rs
│   ├── inbound.rs
│   ├── outbound
│   │   └── archive.rs
│   ├── outbound.rs
│   └── performance.rs
├── src
│   ├── application
│   │   ├── weigh
│   │   │   ├── factory.rs
│   │   │   ├── interface.rs
│   │   │   ├── service.rs
│   │   │   └── service_test.rs
│   │   └── weigh.rs
│   ├── application.rs
│   ├── cases.rs
│   ├── factory.rs
│   ├── inbound
│   │   ├── use_cases
│   │   │   ├── plan
│   │   │   │   ├── acceptance.feature
│   │   │   │   ├── acceptance.rs
│   │   │   │   ├── errors.rs
│   │   │   │   ├── factory.rs
│   │   │   │   ├── fixtures
│   │   │   │   │   └── contract.rs
│   │   │   │   ├── fixtures.rs
│   │   │   │   ├── interface.rs
│   │   │   │   ├── types.rs
│   │   │   │   ├── use_case.rs
│   │   │   │   └── use_case_test.rs
│   │   │   └── plan.rs
│   │   └── use_cases.rs
│   ├── inbound.rs
│   ├── lib.rs
│   ├── outbound
│   │   ├── archive
│   │   │   ├── adapters
│   │   │   │   ├── positional
│   │   │   │   │   ├── adapter.rs
│   │   │   │   │   ├── adapter_test.rs
│   │   │   │   │   ├── factory.rs
│   │   │   │   │   └── settings.rs
│   │   │   │   └── positional.rs
│   │   │   ├── adapters.rs
│   │   │   ├── errors.rs
│   │   │   ├── fixtures
│   │   │   │   ├── contract.rs
│   │   │   │   ├── fake.rs
│   │   │   │   └── fake_test.rs
│   │   │   ├── fixtures.rs
│   │   │   ├── interface.rs
│   │   │   └── types.rs
│   │   └── archive.rs
│   └── outbound.rs
└── tests
    └── bdd.rs
```

The entry point is `atlas::factory::new`. The caller supplies an archive client implementing `Read + Seek`, its starting offset and an instrumentation kit. The public factory calls three component factories in order. The positional adapter receives the client, converted offset and kit. Weigh receives the archive port and kit. Plan receives the weighing operation and kit. Each factory returns an opaque implementation of its contract. The instrumentation contract requires `Clone`, so the first two constructors receive clones of the caller’s kit. The caller keeps the returned `impl PlanUseCase` and supplies a record identifier on each call.

The example below adds application-specific types and errors. Create their files under `src/application/weigh/` and declare `pub(crate) mod types;` and `pub(crate) mod errors;` in `src/application/weigh.rs`. Declare `pub(crate) mod weigh;` in `src/application.rs`. Keep `application` and `outbound` private in the library root. The gated `cases` module shares its rows and runner with the rest of the crate through `pub(crate)`.

Compile the fixture trees only in test builds. The inbound cases depend on the shared runner, and the archive fixtures use the development dependency `tempfile`.

```rust
// src/lib.rs
#[cfg(test)]
mod cases;

// src/inbound/use_cases/plan.rs
#[cfg(test)]
pub(crate) mod fixtures;

// src/inbound/use_cases/plan/fixtures.rs
pub(crate) mod contract;

// src/outbound/archive.rs
pub(crate) mod adapters;
pub(crate) mod errors;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
```

## Outbound port and adapter

The hosted port command generates the implementation and its adapter module. Additional siblings need a declaration in an existing module list. A second scaffold preserves edits.

```text
src/outbound/archive/
├── adapters.rs
├── adapters/
│   ├── positional.rs
│   └── positional/
│       ├── adapter.rs
│       ├── adapter_test.rs
│       ├── factory.rs
│       └── settings.rs
├── errors.rs
├── fixtures.rs
├── fixtures/
│   ├── contract.rs
│   ├── fake.rs
│   └── fake_test.rs
├── interface.rs
└── types.rs
```

Declare `pub(crate) mod archive;` in `outbound.rs`, `pub(crate) mod adapters;` in `archive.rs` and `pub(crate) mod positional;` in `adapters.rs`. Within each component, declare `pub(crate) mod factory;`. Keep `mod adapter;` and `mod settings;` private to `positional`, `mod service;` private to `weigh` and `mod use_case;` private to `plan`. The owning component’s factory can call its implementation’s `pub(super)` constructor. Other components cannot name the implementation.

## Atlas from the caller’s side

This example uses `instrumentation` (the `idiomatic-instrumentation` package), `thiserror` and the test dependency `tempfile`. The caller first opens a temporary file and starts at byte one to double 42. It then injects an in-memory cursor starting at byte zero to double 30. The same factory and adapter serve both clients. The missing record and overflowing address produce distinct failures.

```rust
use atlas::factory;
use atlas::inbound::use_cases::plan::{
    errors::PlanError, interface::PlanUseCase,
    types::{ArchiveOffset, PlanReport, PlanRequest, RecordId, Weight},
};
use std::io::Write;

let mut file = tempfile::tempfile().unwrap();
file.write_all(&[17, 42]).unwrap();
let plan = factory::new(file, ArchiveOffset(1), instrumentation::Off);
let first = || PlanRequest { record: RecordId(0) };
assert_eq!(plan.plan(first()), Ok(PlanReport { weight: Weight(84) }));
assert_eq!(plan.plan(PlanRequest { record: RecordId(1) }), Err(PlanError::Missing));
let overflow = PlanRequest { record: RecordId(u64::MAX) };
assert_eq!(plan.plan(overflow), Err(PlanError::Unavailable(std::io::ErrorKind::InvalidInput)));

let other = std::io::Cursor::new([30]);
let second = factory::new(other, ArchiveOffset(0), instrumentation::Off);
assert_eq!(second.plan(first()), Ok(PlanReport { weight: Weight(60) }));
```

A record identifier and a starting offset have different meanings. Swapping them fails to compile even though both store an unsigned integer.

```compile_fail,E0308
use atlas::{factory, inbound::use_cases::plan::types::RecordId};
let file = tempfile::tempfile().unwrap();
let plan = factory::new(file, RecordId(1), instrumentation::Off);
```

## Public contract and construction

The library exposes only the factory and inbound modules. The operation owns its request, report and errors. The factory binds every collaborator once.

```rust
// src/lib.rs
#![deny(private_interfaces, private_bounds, unnameable_types)]
mod application;
#[cfg(test)]
mod cases;
pub mod factory;
pub mod inbound;
mod outbound;
```

```rust
// src/inbound/use_cases/plan/types.rs
//! Configuration, request and report for the plan operation.
#[derive(Debug)]
pub struct ArchiveOffset(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordId(pub u64);

#[derive(Debug, PartialEq, Eq)]
pub struct Weight(pub u16);

#[derive(Debug, PartialEq, Eq)]
pub struct PlanRequest {
    pub record: RecordId,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PlanReport {
    pub weight: Weight,
}

// src/inbound/use_cases/plan/errors.rs
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("location has no weight")]
    Missing,
    #[error("cannot read archive: {0}")]
    Unavailable(std::io::ErrorKind),
}

// src/inbound/use_cases/plan/interface.rs
//! What `plan` offers its callers.

use super::errors::PlanError;
use super::types::{PlanReport, PlanRequest};

/// Runs `plan` with dependencies bound at construction.
pub trait PlanUseCase {
    /// # Errors
    ///
    /// Returns the reason the operation failed.
    fn plan(&self, request: PlanRequest) -> Result<PlanReport, PlanError>;
}
```

```rust
// src/factory.rs
use crate::application::weigh;
use crate::inbound::use_cases::plan::{self, interface::PlanUseCase, types::ArchiveOffset};
use crate::outbound::archive::{adapters::positional, types::ArchivePosition};
use instrumentation::Instruments;

pub fn new(
    client: impl std::io::Read + std::io::Seek,
    offset: ArchiveOffset,
    kit: impl Instruments,
) -> impl PlanUseCase {
    let archive = positional::factory::new(client, ArchivePosition(offset.0), kit.clone());
    let operation = weigh::factory::new(archive, kit.clone());
    plan::factory::new(operation, kit)
}
```

## What each component constructs

The positional factory binds the reader and starting position. It accepts any reader that can seek, so the edge controls storage. The application factory sees only an archive port. The plan factory sees only a weighing service. These three constructors are crate-visible. The public factory above is the only path available to another crate.

```rust
// src/outbound/archive/adapters/positional/factory.rs
use super::{adapter::ArchivePositionalAdapter, settings::ArchivePositionalSettings};
use crate::outbound::archive::{interface::ArchiveOutboundPort, types::ArchivePosition};
use instrumentation::Instruments;

pub(crate) fn new(
    client: impl std::io::Read + std::io::Seek,
    start: ArchivePosition,
    kit: impl Instruments,
) -> impl ArchiveOutboundPort {
    ArchivePositionalAdapter::new(ArchivePositionalSettings { start }, client, kit)
}
```

```rust
// src/application/weigh/factory.rs
use super::{interface::WeighServicePort, service::WeighService};
use crate::outbound::archive::interface::ArchiveOutboundPort;
use instrumentation::Instruments;

pub(crate) fn new(
    archive: impl ArchiveOutboundPort,
    kit: impl Instruments,
) -> impl WeighServicePort {
    WeighService::new(archive, kit)
}
```

```rust
// src/inbound/use_cases/plan/factory.rs
use super::{interface::PlanUseCase, use_case::PlanUseCaseImpl};
use crate::application::weigh::interface::WeighServicePort;
use instrumentation::Instruments;

pub(crate) fn new(operation: impl WeighServicePort, kit: impl Instruments) -> impl PlanUseCase {
    PlanUseCaseImpl::new(operation, kit)
}
```

## Reading one record

The workflow exposes its factory and inbound use cases. The private `outbound` module shares each port’s interface, request, report and errors with sibling modules through `pub(crate)`. This keeps those declarations reachable under Rust’s `unreachable_pub` lint.

The port owns its request and result. The adapter checks the sum of its fixed starting offset and the requested index. A mutex keeps each seek and read together. Each request seeks from the beginning, independently of the previous cursor position. The adapter maps an I/O failure to the port’s error.

```rust
// src/outbound/archive/types.rs
//! One record read through the archive port.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArchivePosition(pub(crate) u64);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArchiveRequest(pub(crate) u64);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArchiveReport(pub(crate) u8);

// src/outbound/archive/errors.rs
//! Failures of archive.

#[derive(Debug, PartialEq, thiserror::Error)]
pub(crate) enum ArchiveError {
    #[error("archive unavailable: {0}")]
    Failure(std::io::ErrorKind),
}

// src/outbound/archive/interface.rs
//! The archive port.

use super::errors::ArchiveError;
use super::types::{ArchiveReport, ArchiveRequest};

pub(crate) trait ArchiveOutboundPort {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError>;
}
```

```rust
// src/outbound/archive/adapters/positional/settings.rs
//! Starting byte of the first archive record.
use crate::outbound::archive::types::ArchivePosition;

#[derive(Debug)]
pub(super) struct ArchivePositionalSettings {
    pub(super) start: ArchivePosition,
}
```

```rust
// src/outbound/archive/adapters/positional/adapter.rs
//! The archive port, implemented with positional.

use super::settings::ArchivePositionalSettings;
use crate::outbound::archive::interface::ArchiveOutboundPort;
use crate::outbound::archive::{
    errors::ArchiveError,
    types::{ArchiveReport, ArchiveRequest},
};
use instrumentation::Instruments;

use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

#[derive(Debug)]
pub(super) struct ArchivePositionalAdapter<C: Read + Seek, I: Instruments> {
    kit: I,
    settings: ArchivePositionalSettings,
    client: Mutex<C>,
}

impl<C: Read + Seek, I: Instruments> ArchivePositionalAdapter<C, I> {
    pub(super) fn new(settings: ArchivePositionalSettings, client: C, kit: I) -> Self {
        Self {
            settings,
            client: Mutex::new(client),
            kit,
        }
    }
}

impl<C: Read + Seek, I: Instruments> ArchiveOutboundPort for ArchivePositionalAdapter<C, I> {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError> {
        self.kit
            .measure(instrumentation::point_literal(b"archive.read"), || {
                let offset = self
                    .settings
                    .start
                    .0
                    .checked_add(request.0)
                    .ok_or(ArchiveError::Failure(std::io::ErrorKind::InvalidInput))?;
                let mut bytes = [0];
                let mut client = self
                    .client
                    .lock()
                    .map_err(|_| ArchiveError::Failure(std::io::ErrorKind::Other))?;
                client
                    .seek(SeekFrom::Start(offset))
                    .and_then(|_| client.read_exact(&mut bytes))
                    .map_err(|err| ArchiveError::Failure(err.kind()))?;
                Ok(ArchiveReport(bytes[0]))
            })
    }
}
```

The archive fixture writes the test file and checks a successful read and an unexpected end of file. Both client types and the fake run these assertions.

```rust
// src/outbound/archive/fixtures.rs
//! The test support of the `archive` port: its contract and its fake.

pub(crate) mod contract;
pub(crate) mod fake;

// src/outbound/archive/fixtures/fake.rs
use super::super::errors::ArchiveError;
use super::super::interface::ArchiveOutboundPort;
use super::super::types::{ArchiveReport, ArchiveRequest};

pub(crate) struct ArchiveFake;

impl ArchiveOutboundPort for ArchiveFake {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError> {
        match request.0 {
            0 => Ok(ArchiveReport(42)),
            _ => Err(ArchiveError::Failure(std::io::ErrorKind::UnexpectedEof)),
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

pub(crate) fn sample() -> std::fs::File {
    use std::io::Write;
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&[17, 42]).unwrap();
    file
}

// src/outbound/archive/fixtures/contract.rs
//! What every archive adapter must pass.

use super::super::interface::ArchiveOutboundPort;

/// Runs the shared behavioral contract against any `ArchiveOutboundPort` implementation.
pub(crate) fn check(adapter: &impl ArchiveOutboundPort) {
    let request = super::super::types::ArchiveRequest(0);
    let expected = super::super::types::ArchiveReport(42);
    assert_eq!(adapter.archive(request), Ok(expected));

    let failing = super::super::types::ArchiveRequest(1);
    let error = super::super::errors::ArchiveError::Failure(std::io::ErrorKind::UnexpectedEof);
    assert_eq!(adapter.archive(failing), Err(error));
}
```

The adapter test runs the shared contract once for each client.

```rust
// src/outbound/archive/adapters/positional/adapter_test.rs
//! The positional adapter of the archive port.

use crate::outbound::archive::fixtures::contract::check;

#[test]
fn passes_contract() {
    let adapter = super::factory::new(
        crate::outbound::archive::fixtures::fake::sample(),
        crate::outbound::archive::types::ArchivePosition(1),
        instrumentation::Off,
    );
    check(&adapter);
    let memory = super::factory::new(
        std::io::Cursor::new([42]),
        crate::outbound::archive::types::ArchivePosition(0),
        instrumentation::Off,
    );
    check(&memory);
}
```

## Computing a weight

The service receives an archive through its port. It widens a byte before doubling it. Only an unexpected end of file means that the requested record is missing. Other failures retain their error kind.

```rust
// src/application/weigh/types.rs
//! The application owns its record index and computed weight.
#[derive(Debug)]
pub(crate) struct WeighRequest(pub(crate) u64);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WeighReport(pub(crate) u16);

// src/application/weigh/errors.rs
//! Failures of the weigh operation.

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum WeighError {
    #[error("weight missing")]
    Missing,
    #[error("weight unavailable: {0}")]
    Unavailable(std::io::ErrorKind),
}

// src/application/weigh/interface.rs
//! The `weigh` contract.

use super::types::{WeighReport, WeighRequest};
pub(crate) trait WeighServicePort {
    fn weigh(&self, request: WeighRequest) -> Result<WeighReport, super::errors::WeighError>;
}
```

The [application service template](../../../../tastemaker/specs/application-service/0.2.17/templates/service/template.toml) generates and checks `WeighService`, its `pub(super) fn new` and its implementation of the imported `WeighServicePort`. The domain chooses the operations and their typed inputs. Keep shared declarations visible when `scaffold` is false. A generation-only branch is appropriate for the initial method body and its required blanks.

```rust
// src/application/weigh/service.rs
//! The `weigh` application operation.

use super::errors::WeighError;
use super::interface::WeighServicePort;
use super::types::{WeighReport, WeighRequest};
use crate::outbound::archive::errors::ArchiveError;
use crate::outbound::archive::interface::ArchiveOutboundPort as DependencyPort;
use crate::outbound::archive::types::ArchiveRequest;
use instrumentation::Instruments;

pub(super) struct WeighService<D: DependencyPort, I: Instruments> {
    dependency: D,
    kit: I,
}

impl<D: DependencyPort, I: Instruments> WeighService<D, I> {
    #[must_use = "retain the configured operation to weigh records"]
    pub(super) fn new(dependency: D, kit: I) -> Self {
        Self { dependency, kit }
    }
}

impl<D: DependencyPort, I: Instruments> WeighServicePort for WeighService<D, I> {
    fn weigh(&self, request: WeighRequest) -> Result<WeighReport, WeighError> {
        self.kit
            .measure(instrumentation::point_literal(b"archive.weigh"), || {
                self.dependency
                    .archive(ArchiveRequest(request.0))
                    .map(|report| WeighReport(u16::from(report.0) * 2))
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

The [test template](../../../../tastemaker/templates/service-test/0.1.4/template.toml) requires a private `check` function. The workflow checks that a test invokes it against the application contract. The test supplies the input and the expected result independently.

```rust
// src/application/weigh/service_test.rs
use super::errors::WeighError;
use super::interface::WeighServicePort;
use super::types::{WeighReport, WeighRequest};
use crate::outbound::archive::{
    errors::ArchiveError, interface::ArchiveOutboundPort, types::{ArchiveReport, ArchiveRequest},
};

struct OneRecord;

impl ArchiveOutboundPort for OneRecord {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError> {
        match request.0 {
            0 => Ok(ArchiveReport(42)),
            _ => Err(ArchiveError::Failure(std::io::ErrorKind::UnexpectedEof)),
        }
    }
}

fn check(service: &impl WeighServicePort) {
    assert_eq!(service.weigh(WeighRequest(0)), Ok(WeighReport(84)));
    assert_eq!(service.weigh(WeighRequest(1)), Err(WeighError::Missing));
}

#[test]
fn weighs_one_record() {
    check(&super::factory::new(OneRecord, instrumentation::Off));
}
```

## Returning the plan

The use case borrows the configured service for each request. It converts the service report and failures into the public vocabulary. Changes to the archive representation stay behind the application contract.

```rust
// src/inbound/use_cases/plan/use_case.rs
//! The `plan` workflow coordinates ports bound to the edge’s selected instruments.
use super::errors::PlanError;
use super::interface::PlanUseCase;
use super::types::{PlanReport, PlanRequest, Weight};
use crate::application::weigh::types::WeighRequest;

use crate::application::weigh::errors::WeighError;
use crate::application::weigh::interface::WeighServicePort as OperationServicePort;
use instrumentation::Instruments;

pub(super) struct PlanUseCaseImpl<S: OperationServicePort, I: Instruments> {
    operation: S,
    kit: I,
}

impl<S: OperationServicePort, I: Instruments> PlanUseCaseImpl<S, I> {
    #[must_use = "retain the configured workflow to process requests"]
    pub(super) fn new(operation: S, kit: I) -> Self {
        Self { operation, kit }
    }
}

impl<S: OperationServicePort, I: Instruments> PlanUseCase for PlanUseCaseImpl<S, I> {
    fn plan(&self, request: PlanRequest) -> Result<PlanReport, PlanError> {
        let result = self
            .kit
            .measure(instrumentation::point_literal(b"archive.plan"), || {
                self.operation.weigh(WeighRequest(request.record.0))
            });
        match result {
            Ok(report) => Ok(PlanReport {
                weight: Weight(report.0),
            }),
            Err(WeighError::Missing) => Err(PlanError::Missing),
            Err(WeighError::Unavailable(kind)) => Err(PlanError::Unavailable(kind)),
        }
    }
}
```

## Contract and verification

Each use case declares `pub(crate) mod contract;` in `fixtures.rs` and keeps the shared cases in `fixtures/contract.rs`. Include a successful request with its expected report and a refused request with its expected error. The checker returns the result of calling the supplied implementation with the case input. Plan uses the local `PlanUseCase` trait. When another crate owns the trait, use its declared path in both the implementation and the checker, for example `subject: &impl example_api::reading::Reader`.

Use the inbound request, report and error types directly in `CASES`, `check` and `subject`. Keep each import private to its test module.

The two active tests pass the shared `CASES` and `subject` to the crate’s runner. Here `subject` exercises the complete plan through `crate::factory::new`. To exercise just the use case with a fake operation, bind the implementation with `super::factory::new(operation, kit)` and pass it to the same `contract::check`. Keep the expectations independent of either constructor.

The internal fake and positional adapter separately run `outbound::archive::fixtures::contract::check`, so the fake must meet the same port behavior as the real client.

```rust
// src/inbound/use_cases/plan/fixtures.rs
pub(crate) mod contract;

// src/inbound/use_cases/plan/fixtures/contract.rs
//! Shared success and refusal cases.
use super::super::errors::PlanError;
use super::super::interface::PlanUseCase;
use super::super::types::{PlanReport, PlanRequest, RecordId, Weight};
use crate::cases::{Case, CaseName, Expect, Word};

pub(crate) const CASES: &[Case<PlanRequest, PlanReport, PlanError>] = &[
    Case {
        name: CaseName("doubles_the_first_byte"),
        word: Word::Succeeds,
        input: || PlanRequest {
            record: RecordId(0),
        },
        expect: Expect::Value(PlanReport { weight: Weight(84) }),
    },
    Case {
        name: CaseName("missing_record"),
        word: Word::Refuses,
        input: || PlanRequest {
            record: RecordId(1),
        },
        expect: Expect::Error(PlanError::Missing),
    },
];

pub(crate) fn check(subject: &impl PlanUseCase, request: PlanRequest) -> Result<PlanReport, PlanError> {
    subject.plan(request)
}

// src/inbound/use_cases/plan/use_case_test.rs
//! Exercise the complete plan through the public factory.
use super::fixtures::contract::{self, CASES};
use super::errors::PlanError;
use super::types::{ArchiveOffset, PlanReport, PlanRequest};
use crate::cases::{Word, run};

fn subject(request: PlanRequest) -> Result<PlanReport, PlanError> {
    let file = crate::outbound::archive::fixtures::fake::sample();
    let plan = crate::factory::new(file, ArchiveOffset(1), instrumentation::Off);
    contract::check(&plan, request)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
```

The `use-case/shared-behavior` rule checks the case words, expectations and calls. Removing the refusal row or calling `plan.plan(request)` directly from `subject` breaks the shared proof. Run the Rust tests to verify that the configured implementation returns the expected weight and refuses a missing record.

For the acceptance test, supply the Cucumber feature and steps, with `cucumber` and `tokio` as development dependencies. Run these checks from the isolated workspace root.

```sh
tm check
cargo test --offline --manifest-path workflows/atlas/Cargo.toml
```

The isolated `nu-hex` check reported zero findings. Seven Rust tests passed. They exercised the same archive contract with the fake, a file and a cursor. The Cucumber scenario passed all three steps. The public caller doctest passed. Six compile-fail doctests checked the offset type and privacy of the plan factory, inbound implementation, application service, application error and positional adapter. The runner recognizes `Refuses`, `Fails` and `Rejects` as error expectations.

In a separate mutation, importing the service, adapter and use-case implementations from the public factory produced three Rust privacy errors (E0603). Passing a `RecordId` instead of an `ArchiveOffset` produced E0308. The seven `idiomatic-rust/no-bare-*` rules passed against every Atlas Rust source with no path exemptions. Replacing the record field’s `RecordId` with a bare integer triggered `no-bare-integers`.

## Measuring a private component

Compile the benchmark as a separate consumer. Keep the application and adapter modules private. Give each component an independent selector, a production source and a named comparison in the capture manifest. They can share one input and one independent expected answer.

| Selector | First measured source | Point |
|---|---|---|
| `atlas.plan` | `src/inbound/use_cases/plan/use_case.rs` | `archive.plan` |
| `atlas.weigh` | `src/application/weigh/service.rs` | `archive.weigh` |
| `atlas.read` | `src/outbound/archive/adapters/positional/adapter.rs` | `archive.read` |

Each selector drives the public workflow. The recorder restricts the measurement to the selected point. The surrounding workflow still runs, so this does not measure the cost of an isolated function invocation. To substitute an entire private service at construction, use the [external composition design](composition.md).

For example, the application replay restores two input bytes and an independently supplied two-byte answer. It opens the archive at byte one and verifies the computed weight.

```rust
// benches/application/weigh.rs
use atlas::inbound::use_cases::plan::{
    interface::PlanUseCase,
    types::{ArchiveOffset, PlanRequest, RecordId},
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

pub(crate) struct WeighReplay;
impl ReplayCase<RecordingKit> for WeighReplay {
    const OPERATION: OperationId = OperationId::new("atlas.weigh");
    type Prepared = (ComponentKit, [u8; 2]);
    type Expected = u16;
    type Output<'a> = Option<u16>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = capture
            .file("archive.bin")?
            .try_into()
            .map_err(|_| ReplayError::new("expected two input bytes"))?;
        let answer = capture
            .file("expected.bin")?
            .try_into()
            .map_err(|_| ReplayError::new("expected one u16"))?;
        Ok(Preparation {
            prepared: (kit.at_point("archive.weigh"), input),
            expected: u16::from_le_bytes(answer),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let workflow = atlas::factory::new(
            std::io::Cursor::new(state.1),
            ArchiveOffset(1),
            state.0.clone(),
        );
        workflow
            .plan(PlanRequest {
                record: RecordId(0),
            })
            .ok()
            .map(|v| v.weight.0)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "weight",
            (actual == Some(*expected))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong archive weight")),
        );
    }
}
```

Register the case with the package's existing suite. Use the selector to run the operation and its negative control from the repository root.

```sh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- check --package atlas --case atlas.weigh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package atlas --case atlas.weigh
```

In the disposable Atlas package, all three selectors recorded one expected point and rejected a changed weight. Selecting `archive.read` for `atlas.weigh` still returned 84, but failed the checks for the expected point, count, unexpected point and production entry. The rule checks visible calls and follows uniquely identifiable service contracts. It cannot tell which receiver was used from a Rust method name alone. The replay runner checks the actual recorded execution.
