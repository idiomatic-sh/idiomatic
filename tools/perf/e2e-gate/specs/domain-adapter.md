# Domain adapter proposal

An adapter implements a service contract and keeps its representation private. Return opaque handles when callers need to retain state. A concept with an independent contract can publish that contract. Keep nested collections and their item implementations private.

## Scaffold a service

The example uses an existing crate named `store` with `idiomatic.arch/domain-adapter` assigned once at the crate directory. Its Ryo integration is `idiomatic.ryo/domain-adapter-crate`. The example uses no external Rust dependencies.

```sh
tm scaffold interface --at store/src/ledger
tm scaffold service --at store/src/ledger
tm scaffold service-test --at store/src/ledger
tm scaffold concept-module --at store --set concept=ledger
```

```text
store/src/
├── lib.rs                  existing crate root
├── composition.rs          public construction
├── ledger.rs               declares interface, service and test
└── ledger/
    ├── interface.rs        LedgerServicePort
    ├── service.rs          LedgerService<D>
    └── service_test.rs     compiled under cfg(test)
```

These four commands add the concept and its three roles. The library root and composition file already exist in the fixture. Declare `pub mod ledger;` in the root and expose the constructor through `composition`. Repeat for a second name without adding a manifest entry.

## Filled example

```rust
// ledger/interface.rs
pub trait LedgerServicePort {
    fn ledger(&self, request: usize) -> Result<usize, ()>;
}

// ledger/service.rs
use super::interface::LedgerServicePort;
pub(crate) struct LedgerService<D> { dependencies: D }

impl<D> LedgerService<D> {
    pub(crate) fn new(dependencies: D) -> Self { Self { dependencies } }
}

impl LedgerServicePort for LedgerService<usize> {
    fn ledger(&self, request: usize) -> Result<usize, ()> {
        request.checked_sub(self.dependencies).ok_or(())
    }
}

// composition.rs
pub fn ledger(amount: usize) -> impl crate::ledger::interface::LedgerServicePort {
    crate::ledger::service::LedgerService::new(amount)
}
```

This example uses a single configured amount and one failure case. For an operation with distinct failures, define the public error at the concept boundary. Only the runtime request varies per call. The constructor retains dependencies selected at the composition root.

## What was verified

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
