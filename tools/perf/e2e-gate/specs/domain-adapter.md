# Domain adapter proposal

An adapter implements a service contract and keeps its representation private. Return opaque handles when callers need to retain state. A concept with an independent contract can publish that contract. Keep nested collections and their item implementations private.

## Scaffold a service

The example uses an existing crate named `store` with `idiomatic.arch/domain-adapter` assigned once at the crate directory. Its Ryo integration is `idiomatic.ryo/domain-adapter-crate`. The fresh scaffold has no Rust dependencies. The filled example binds the instrumentation interface and `thiserror`.

```sh
tm scaffold interface --at store/src/ledger
tm scaffold service --at store/src/ledger
tm scaffold service-test --at store/src/ledger
tm scaffold concept-module --at store --set concept=ledger
```

```text
store/src/
├── lib.rs                  existing crate root
├── factory.rs              public construction
├── ledger.rs               declares interface, service and test
└── ledger/
    ├── errors.rs           LedgerError
    ├── types.rs            LedgerRequest and LedgerReport
    ├── interface.rs        LedgerServicePort
    ├── service.rs          LedgerService<I>
    └── service_test.rs     compiled under cfg(test)
```

These four commands add the concept and its three roles. The fixture already has a library root and the shared crate factory. Declare `pub mod factory;` and `pub mod ledger;` in `src/lib.rs`. As in every crate, put public constructors in `src/factory.rs`. The edge passes the amount and instruments to `factory::ledger`. Repeat for a second name without adding a manifest entry.

## Filled example

The ledger owns its public request, result and failure. The amount and instruments are fixed for the lifetime of the service. The caller supplies only the available balance per operation. The following excerpts show the ledger files and its constructor in the shared factory.

```rust
// src/ledger.rs
//! The `ledger` concept.
pub mod errors;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
```

```rust
// src/ledger/types.rs
#[derive(Debug, PartialEq, Eq)]
pub struct LedgerRequest { pub available: usize }

#[derive(Debug, PartialEq, Eq)]
pub struct LedgerReport { pub remaining: usize }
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
use super::{errors::LedgerError, interface::LedgerServicePort, types::{LedgerReport, LedgerRequest}};
use instrumentation::Instruments;

pub(crate) struct LedgerService<I: Instruments> {
    amount: usize,
    kit: I,
}

impl<I: Instruments> LedgerService<I> {
    pub(crate) fn new(amount: usize, kit: I) -> Self {
        Self { amount, kit }
    }
}

impl<I: Instruments> LedgerServicePort for LedgerService<I> {
    fn ledger(&self, request: LedgerRequest) -> Result<LedgerReport, LedgerError> {
        self.kit.measure(instrumentation::point_literal(b"ledger.debit"), || {
            request.available.checked_sub(self.amount)
                .map(|remaining| LedgerReport { remaining })
                .ok_or(LedgerError::Insufficient)
        })
    }
}
```

```rust
// src/factory.rs
pub fn ledger(amount: usize, kit: impl instrumentation::Instruments)
    -> impl crate::ledger::interface::LedgerServicePort
{
    crate::ledger::service::LedgerService::new(amount, kit)
}
```

A separate caller can use the contract and match its failure. This example illustrates usage. It adds no required caller file.

```rust
use store::ledger::{errors::LedgerError, interface::LedgerServicePort, types::LedgerRequest};

fn main() {
    let ledger = store::factory::ledger(3, instrumentation::Off);
    assert_eq!(ledger.ledger(LedgerRequest { available: 10 }).unwrap().remaining, 7);
    assert_eq!(ledger.ledger(LedgerRequest { available: 1 }), Err(LedgerError::Insufficient));
}
```

## Factory verification

The filled example passed TM 0.1.4 with zero suppressions. All 5 tests passed. The external caller above ran successfully. Rust rejected a direct import of `ledger::service::LedgerService` with E0603.

## Earlier service verification

These results predate the shared crate factory.

- TM and Rust rejected each of the six open inputs individually. They cover request, report, error, contract binding, behavior and test. Use a Rust test build to include the last one.
- The filled `ledger` and `quota` examples passed `tm check` with zero suppressions. Their tests check both successful subtraction and underflow. Repeating the scaffold preserved every file.
- An external crate called each constructor through its public contract. Direct imports of both private service modules failed with Rust error E0603.
- These results cover the reusable service design. Production crate migration and remote CI remain open.

## Nested collections

The adapter uses the [same collection template and constructor rules as the domain](domain.md#nested-collections-in-a-domain-or-domain-adapter). The adapter example in that proposal generates `palette/collections/colors/red`, injects its dependencies at construction and tests the result through its interface. A second entry named `blue` required no new spec registration. Keep the collection module private.

```sh
tm scaffold idiomatic.arch/domain-adapter --at adapter --set concept=palette --set collection=colors --set entry=red
tm scaffold idiomatic.arch/domain-collection --at adapter/src/palette/collections/colors --set entry=red
```
