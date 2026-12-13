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

The commands add the concept module, interface, component factory, service and test. Add the public types and error below. Each crate has one public constructor, `factory::new`. Add further concepts to the same crate without adding another constructor or manifest entry.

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

The service tests cover the two sides of the balance check and the exact boundary.

```rust
// src/ledger/service_test.rs
use super::{
    errors::LedgerError,
    interface::LedgerServicePort,
    types::{Balance, Debit, LedgerReport, LedgerRequest},
};

#[test]
fn subtracts_the_configured_debit() {
    let ledger = crate::factory::new(Debit(3), instrumentation::Off);
    let result = ledger.ledger(LedgerRequest { available: Balance(4) });
    assert_eq!(result, Ok(LedgerReport { remaining: Balance(1) }));
}

#[test]
fn allows_the_exact_balance() {
    let ledger = crate::factory::new(Debit(3), instrumentation::Off);
    let result = ledger.ledger(LedgerRequest { available: Balance(3) });
    assert_eq!(result, Ok(LedgerReport { remaining: Balance(0) }));
}

#[test]
fn refuses_an_overdraft() {
    let ledger = crate::factory::new(Debit(3), instrumentation::Off);
    let result = ledger.ledger(LedgerRequest { available: Balance(2) });
    assert_eq!(result, Err(LedgerError::Insufficient));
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

All three tests passed. The external caller ran successfully with both debits. Rust rejected direct access to the service from the crate factory and from the external caller. It also rejected an external call to the component constructor and a `Balance` supplied instead of a `Debit`. The seven `no-bare-*` rules passed for both the library and the caller. The isolated Tastemaker role check passed with zero findings and zero suppressions.

## Nested services

For a debit policy owned by Ledger, add `pub(crate) mod concepts;` in `ledger.rs` and `pub(crate) mod policy;` in `ledger/concepts.rs`. The policy has the same boundary as Ledger.

```rust
// src/ledger/concepts/policy.rs
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
```

```rust
// src/ledger/concepts/policy/factory.rs
use super::{interface::PolicyServicePort, service::PolicyService};
use crate::ledger::types::Debit;

pub(crate) fn new(amount: Debit) -> impl PolicyServicePort {
    PolicyService::new(amount)
}
```

This optional variant replaces the original component factory body and service implementation. The public constructor still takes a debit and a kit. The private constructor now accepts a policy instead of a debit. The policy contract exposes `fn amount(&self) -> &Debit`.

```rust
// src/ledger/factory.rs
use super::{concepts::policy, interface::LedgerServicePort, service::LedgerService, types::Debit};
use instrumentation::Instruments;

pub(crate) fn new(amount: Debit, kit: impl Instruments) -> impl LedgerServicePort {
    let policy = policy::factory::new(amount);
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

The policy implementation and its test are omitted. The verification above covers the original Ledger example only.

## Nested collections

See [Collections](collections.md) for entry contracts, local factories and tests.
