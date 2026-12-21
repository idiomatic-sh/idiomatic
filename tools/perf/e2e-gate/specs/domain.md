# Domain proposal

A concept owns the service contract, input, result and public failure vocabulary. Keep borrowed data borrowed across the operation. The consumer never chooses storage through a method parameter.

## Scaffold a service

The example uses an existing crate named `engine` with `idiomatic.arch/domain` assigned once at the crate directory. Its Ryo integration is `idiomatic.ryo/domain-crate`. The fresh scaffold has no Rust dependencies. The filled example binds the instrumentation interface and `thiserror`.

```sh
tm scaffold interface --at engine/src/ledger
tm scaffold service --at engine/src/ledger
tm scaffold component-construction --at engine/src/ledger
tm scaffold service-test --at engine/src/ledger
tm scaffold concept-module --at engine --set concept=ledger
```

```text
engine/src/
├── lib.rs                  existing crate root
├── factory.rs              public construction
├── ledger.rs               declares the concept modules
└── ledger/
    ├── errors.rs           LedgerError
    ├── types.rs            Debit, Balance, LedgerRequest and LedgerReport
    ├── interface.rs        LedgerServicePort
    ├── factory.rs          crate-private construction
    ├── service.rs          LedgerService<I>
    └── service_test.rs     compiled under cfg(test)
```

The commands add the concept module, interface, component factory, service and test. Add the public types and error below. The crate entry `factory::new` delegates once to the private factory of the returned component. Each independently selected dependency exposes its own contract and constructor to the caller. TM discovers them without per-component registration. The initial scaffold prints the entry. When adding a sibling for independent injection, use `pub mod factory;` and `pub fn new` on that sibling. TM derives the entry from the call in `src/factory.rs` and checks both visibilities.

Import the service port by name in `service.rs`. Use the imported name in the trait implementation, as in `impl<I: Instruments> LedgerServicePort for LedgerService<I>`. TM compares the written path. The component and its constructor are both `pub(super)` so only the parent module and its children can use them.

For a service whose only dependency is its recorder, the generic service scaffold names the first bound `Dependency`. Bind it to the required trait by import, or spell the actual bound as in the ledger example below. In Ryo the instrument type must implement `instrumentation::Instruments`. Its generic parameter can have any name. Give other collaborators separate fields and constructor inputs. A type alias or aggregate is unnecessary for a single collaborator.

```rust
use instrumentation::Instruments as Dependency;

pub(super) struct LedgerService<Recorder> {
    kit: Recorder,
}

impl<Recorder: Dependency> LedgerService<Recorder> {
    pub(super) fn new(kit: Recorder) -> Self {
        Self { kit }
    }
}
```

## Executable evidence

Ryo assigns `idiomatic.ryo/kernel` once. Each direct package inherits `idiomatic.ryo/domain-crate`. The table directory groups its interface and adapters. The service at `src/ledger/service.rs` owns contract and allocation suites and a selectable replay. On the Ryo stack, use the same `concept` capture for the service and all its proofs. Pick a fixture name for the input and its independently recorded answer.

```sh
tm scaffold idiomatic.ryo/domain-crate --at crates/kernel/engine --set concept=ledger --set case=ledger/boundary
```

For a domain adapter, substitute its registered spec and directory. The same command can name a collection and an item. To add proof files to an existing service in a crate named `engine`, use the narrower commands below. TM preserves existing files, so review the existing benchmark dispatch and module declarations after extending a crate.

```sh
tm scaffold domain-benchmarks --at engine --set concept=ledger
tm scaffold replay-case --at engine --set case=ledger/boundary
tm scaffold crate-bench --at engine
```

```text
engine/
├── benches/
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/ledger.rs
└── tests/
    ├── allocations.rs
    ├── contracts.rs
    ├── fixtures/ledger/boundary/case.toml
    └── suites/
        ├── allocations.rs
        ├── contracts.rs
        └── ledger/
            ├── allocations_suite.rs
            ├── allocations.rs
            ├── contracts_suite.rs
            └── contract.rs
```

Keep `benches/suites.rs` limited to native module declarations, one per replay suite. The performance target imports `mod suites;` and runs the registered replays. When multiple suites share fixture construction and oracle checks, use the existing benchmark fixture role. Keep measured calls under `benches/` so TM can check interface coverage. The integration test builder placement is separate.

```sh
tm scaffold bench-fixtures --at engine
```

```rust
// benches/performance.rs
mod fixtures;
mod suites;
```

Bind the replay runner and DHAT as development dependencies. Give Cargo an explicit `[[bench]]` named `performance` at `benches/performance.rs` with `harness = false`. Register both `[[test]]` targets, `contracts` and `allocations`. The allocation target sets the global allocator and provides the `isolated` helper. When extending an authored target, retain its existing code and check that the helper matches the generated cases. Its generated cases run in separate processes so concurrent test threads cannot share a profiler.

For the first subject, fill the performance entry point. When adding a sibling, retain the existing registrations. TM preserves authored indexes. Add any missing module declarations to the benchmark and both test indexes.

```rust
// benches/performance.rs
mod suites;

fn main() -> Result<(), ryo_replay::ReplayError> {
    let mut suite = ryo_replay::Suite::from_env(std::io::stdout())?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("tests/fixtures/ledger/boundary");
    suite.run::<suites::ledger::LedgerReplay>(ryo_replay::Capture::manifest(&fixture))?;
    suite.finish()
}
```

In `LedgerReplay`, decode the checked input and independent answer in `prepare`. Bind the supplied recorder to the production point. Run the operation through the public service port. Compare the result in `verify` using the manifest’s comparison names. Keep allocations for restoring the input outside the measured workload. Supply captured files, hashes and provenance next to the manifest.

From the repository root, select the package and operation as declared. For example, a package named `demo-engine` exposing `ledger.boundary` would run these checks.

```sh
cargo test --locked --manifest-path projects/ryo/Cargo.toml -p demo-engine --test contracts --test allocations
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- check --package demo-engine --case ledger.boundary
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package demo-engine --case ledger.boundary
```

The first replay command checks the operation in isolation. The audit repeats it with a changed decoded answer. A missing selector, disconnected production point or accepted wrong answer fails verification.

## Filled example

The caller chooses a `Debit` and an instrumentation kit once. Each request supplies a `Balance`. The two quantities have distinct Rust types so the compiler catches a balance passed as a debit. Only the contract, values and error cross the crate boundary.

```rust
// src/lib.rs
pub mod factory;
pub mod ledger;
```

```rust
// src/ledger.rs
//! The `ledger` concept.
pub mod errors;
pub mod interface;
pub(crate) mod factory;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
```

```rust
// src/ledger/types.rs
#[derive(Debug, PartialEq, Eq)]
pub struct Debit(pub usize);

#[derive(Debug, PartialEq, Eq)]
pub struct Balance(pub usize);

#[derive(Debug, PartialEq, Eq)]
pub struct LedgerRequest { pub available: Balance }

#[derive(Debug, PartialEq, Eq)]
pub struct LedgerReport { pub remaining: Balance }
```

```rust
// src/ledger/errors.rs
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum LedgerError {
    #[error("insufficient balance")]
    Insufficient,
}
```

```rust
// src/ledger/interface.rs
use super::{errors::LedgerError, types::{LedgerRequest, LedgerReport}};

pub trait LedgerServicePort {
    fn ledger(&self, request: LedgerRequest) -> Result<LedgerReport, LedgerError>;
}
```

```rust
// src/ledger/service.rs
use super::{errors::LedgerError, interface::LedgerServicePort, types::{Balance, Debit, LedgerReport, LedgerRequest}};
use instrumentation::Instruments;

pub(super) struct LedgerService<I: Instruments> {
    amount: Debit,
    kit: I,
}

impl<I: Instruments> LedgerService<I> {
    pub(super) fn new(amount: Debit, kit: I) -> Self {
        Self { amount, kit }
    }
}

impl<I: Instruments> LedgerServicePort for LedgerService<I> {
    fn ledger(&self, request: LedgerRequest) -> Result<LedgerReport, LedgerError> {
        self.kit.measure(instrumentation::point_literal(b"ledger.debit"), || {
            request.available.0.checked_sub(self.amount.0)
                .map(|remaining| LedgerReport { remaining: Balance(remaining) })
                .ok_or(LedgerError::Insufficient)
        })
    }
}
```

The component factory can name its sibling service. The public crate factory sees only the component constructor and its contract.

```rust
// src/ledger/factory.rs
use super::{interface::LedgerServicePort, service::LedgerService, types::Debit};
use instrumentation::Instruments;

pub(crate) fn new(amount: Debit, kit: impl Instruments) -> impl LedgerServicePort {
    LedgerService::new(amount, kit)
}
```

```rust
// src/factory.rs
pub fn new(amount: crate::ledger::types::Debit, kit: impl instrumentation::Instruments)
    -> impl crate::ledger::interface::LedgerServicePort
{
    crate::ledger::factory::new(amount, kit)
}
```

The checker takes any implementation of the ledger contract configured with a debit of three. It verifies the remaining balance, exact payment and refusal.

```rust
// src/ledger/service_test.rs
use super::{
    errors::LedgerError,
    interface::LedgerServicePort,
    types::{Balance, Debit, LedgerReport, LedgerRequest},
};

fn check(service: &impl LedgerServicePort) {
    assert_eq!(
        service.ledger(LedgerRequest { available: Balance(4) }),
        Ok(LedgerReport { remaining: Balance(1) }),
    );
    assert_eq!(
        service.ledger(LedgerRequest { available: Balance(3) }),
        Ok(LedgerReport { remaining: Balance(0) }),
    );
    assert_eq!(
        service.ledger(LedgerRequest { available: Balance(2) }),
        Err(LedgerError::Insufficient),
    );
}

#[test]
fn debit_contract() {
    check(&super::factory::new(Debit(3), instrumentation::Off));
}
```

A separate caller can reuse the opaque service through its public trait.

```rust
use engine::ledger::{
    errors::LedgerError,
    interface::LedgerServicePort,
    types::{Balance, Debit, LedgerReport, LedgerRequest},
};

fn main() {
    let ledger = engine::factory::new(Debit(3), instrumentation::Off);
    let result = ledger.ledger(LedgerRequest { available: Balance(10) });
    assert_eq!(result, Ok(LedgerReport { remaining: Balance(7) }));
    let result = ledger.ledger(LedgerRequest { available: Balance(1) });
    assert_eq!(result, Err(LedgerError::Insufficient));

    let other = engine::factory::new(Debit(6), instrumentation::Off);
    let result = other.ledger(LedgerRequest { available: Balance(10) });
    assert_eq!(result, Ok(LedgerReport { remaining: Balance(4) }));
}
```

## Factory verification

The test passed all three comparisons. The external caller ran successfully with both debits. Rust rejected direct access to the service from the crate factory and from the external caller. It also rejected an external call to the component constructor and a `Balance` supplied instead of a `Debit`. The seven `no-bare-*` rules passed for both the library and the caller. The isolated Tastemaker role check passed with zero findings and zero suppressions.

## Nested services

For a debit policy owned by Ledger, add `pub mod concepts;` in `ledger.rs` and `pub mod policy;` in `ledger/concepts.rs`. The policy has the same boundary as Ledger.

```rust
// src/ledger/concepts/policy.rs
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
```

```rust
// src/ledger/concepts/policy/factory.rs
use super::{interface::PolicyServicePort, service::PolicyService};
use crate::ledger::types::Debit;

pub fn new(amount: Debit, kit: impl instrumentation::Instruments) -> impl PolicyServicePort {
    PolicyService::new(amount, kit)
}
```

The caller selects a policy through its contract. The ledger does not know how the policy was configured. Substituting an implementation changes just the caller.

```rust
// External caller
use engine::ledger::{concepts::policy, types::Debit};
use instrumentation::Off;

let selected = policy::factory::new(Debit(3), Off);
let ledger = engine::factory::new(selected, Off);
```

```rust
// src/factory.rs
use crate::ledger::{concepts::policy::interface::PolicyServicePort, interface::LedgerServicePort};

pub fn new(policy: impl PolicyServicePort, kit: impl instrumentation::Instruments) -> impl LedgerServicePort {
    crate::ledger::factory::new(policy, kit)
}

// src/ledger/factory.rs
use super::{concepts::policy::interface::PolicyServicePort, interface::LedgerServicePort, service::LedgerService};
use instrumentation::Instruments;

pub(crate) fn new(policy: impl PolicyServicePort, kit: impl Instruments) -> impl LedgerServicePort {
    LedgerService::new(policy, kit)
}
```

```rust
// src/ledger/service.rs
use super::{
    concepts::policy::interface::PolicyServicePort, errors::LedgerError,
    interface::LedgerServicePort, types::{Balance, LedgerReport, LedgerRequest},
};
use instrumentation::Instruments;

pub(super) struct LedgerService<P, I> {
    policy: P,
    kit: I,
}

impl<P: PolicyServicePort, I: Instruments> LedgerService<P, I> {
    pub(super) fn new(policy: P, kit: I) -> Self {
        Self { policy, kit }
    }
}

impl<P: PolicyServicePort, I: Instruments> LedgerServicePort for LedgerService<P, I> {
    fn ledger(&self, request: LedgerRequest) -> Result<LedgerReport, LedgerError> {
        self.kit.measure(instrumentation::point_literal(b"ledger.debit"), || {
            request.available.0.checked_sub(self.policy.amount().0)
                .map(|remaining| LedgerReport { remaining: Balance(remaining) })
                .ok_or(LedgerError::Insufficient)
        })
    }
}
```

For the policy test, call `check(&super::factory::new(Debit(3), instrumentation::Off))` from an active test. In `fn check(policy: &impl PolicyServicePort)`, compare `policy.amount()` with `&Debit(3)`. This infallible operation needs no refusal case. For the ledger test, construct that policy and pass it to the ledger factory in place of the debit. The verification above covers the original Ledger example only.

## Nested collections

See [Collections](collections.md) for entry contracts, local factories and tests.
