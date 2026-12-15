# Domain adapter proposal

The `store` crate records the last successful ledger balance in memory. It imports the contract, request, report, and error from [the engine domain](domain.md#filled-example). The caller supplies the ledger implementation, a storage slot and the instrumentation kit. The returned handle exposes only `engine::ledger::interface::LedgerServicePort`.

The root factory forwards inputs unchanged to one private entry factory. The caller constructs any independently selected helper through its contract and its own public `factory::new`. Keep the adapter implementation private.

## Scaffold a service

Register `idiomatic.arch/domain-adapter` at the existing `store` crate. Its Ryo integration is `idiomatic.ryo/domain-adapter-crate`. Add dependencies on `engine` and `instrumentation`. The contract already has an owner, so omit the local interface scaffold.

```sh
tm scaffold service --at store/src/ledger
tm scaffold component-construction --at store/src/ledger
tm scaffold service-test --at store/src/ledger
tm scaffold concept-module --at store --set concept=ledger
```

Follow the [domain contract, allocation and replay instructions](domain.md#executable-evidence) with `--at store` and the same concept name. Bind the adapter through the public factory and verify the consumer’s contract against the independently recorded answer.

## Filled example

```rust
// src/lib.rs
pub mod factory;
mod ledger;
```

```rust
// src/ledger.rs
pub(crate) mod factory;
mod service;
#[cfg(test)]
mod service_test;
```

```rust
// src/factory.rs
use engine::ledger::{interface::LedgerServicePort, types::Balance};
use instrumentation::Instruments;
use std::cell::Cell;

pub fn new(
    ledger: impl LedgerServicePort,
    last: &Cell<Option<Balance>>,
    kit: impl Instruments,
) -> impl LedgerServicePort {
    crate::ledger::factory::new(ledger, last, kit)
}
```

```rust
// src/ledger/factory.rs
use super::service::RecordingService;
use engine::ledger::{interface::LedgerServicePort, types::Balance};
use instrumentation::Instruments;
use std::cell::Cell;

pub(crate) fn new(
    ledger: impl LedgerServicePort,
    last: &Cell<Option<Balance>>,
    kit: impl Instruments,
) -> impl LedgerServicePort {
    RecordingService::new(ledger, last, kit)
}
```

```rust
// src/ledger/service.rs
use engine::ledger::{
    errors::LedgerError, interface::LedgerServicePort,
    types::{Balance, LedgerReport, LedgerRequest},
};
use instrumentation::Instruments;
use std::cell::Cell;

pub(super) struct RecordingService<'a, L, I> {
    ledger: L,
    last: &'a Cell<Option<Balance>>,
    kit: I,
}

impl<'a, L: LedgerServicePort, I: Instruments> RecordingService<'a, L, I> {
    pub(super) fn new(ledger: L, last: &'a Cell<Option<Balance>>, kit: I) -> Self {
        Self { ledger, last, kit }
    }
}

impl<L: LedgerServicePort, I: Instruments> LedgerServicePort for RecordingService<'_, L, I> {
    fn ledger(&self, request: LedgerRequest) -> Result<LedgerReport, LedgerError> {
        self.kit.measure(instrumentation::point_literal(b"ledger.record"), || {
            let report = self.ledger.ledger(request)?;
            self.last.set(Some(Balance(report.remaining.0)));
            Ok(report)
        })
    }
}
```

Run the same checker on the supplied engine and the recording adapter. A refusal preserves the last successful balance, including zero. The caller owns the single-threaded slot and can retrieve the value with `take()`, which clears the slot.

```rust
// src/ledger/service_test.rs
use engine::ledger::{
    errors::LedgerError, interface::LedgerServicePort,
    types::{Balance, Debit, LedgerReport, LedgerRequest},
};
use std::cell::Cell;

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
fn refusal_preserves_the_last_success() {
    let last = Cell::new(None);
    let engine = engine::factory::new(Debit(3), instrumentation::Off);
    check(&engine);
    check(&super::factory::new(engine, &last, instrumentation::Off));
    assert_eq!(last.take(), Some(Balance(0)));
}
```

The external caller can use the domain and the adapter through the same trait.

```rust
use engine::ledger::{
    interface::LedgerServicePort, types::{Balance, Debit, LedgerRequest},
};
use std::cell::Cell;

fn main() {
    let last = Cell::new(None);
    let engine = engine::factory::new(Debit(6), instrumentation::Off);
    let store = store::factory::new(engine, &last, instrumentation::Off);
    let report = store.ledger(LedgerRequest { available: Balance(10) }).unwrap();
    assert_eq!(last.take(), Some(report.remaining));
}
```

## Factory verification

This standalone Rust 2024 example uses the filled `engine` crate above. The unit test and separate caller ran successfully. The storage is volatile and single-threaded. Rust compiled both libraries, tests and callers with warnings denied. With the workspace dependency locks present, isolated Tastemaker checks of both the domain and the adapter reported zero findings and zero suppressions.

## Nested collections

See [Collections](collections.md) for entry contracts, local factories and tests.
