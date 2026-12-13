# Domain proposal

A concept owns the service contract, input, result and public failure vocabulary. Keep borrowed data borrowed across the operation. The consumer never chooses storage through a method parameter.

## Scaffold a service

The example uses an existing crate named `engine` with `idiomatic.arch/domain` assigned once at the crate directory. Its Ryo integration is `idiomatic.ryo/domain-crate`. The example uses no external Rust dependencies.

```sh
tm scaffold interface --at engine/src/ledger
tm scaffold service --at engine/src/ledger
tm scaffold service-test --at engine/src/ledger
tm scaffold concept-module --at engine --set concept=ledger
```

```text
engine/src/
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

## Nested collections in a domain or domain adapter

Register the owning domain or adapter once. The concept owns the private collection list and each collection’s module. The nested `domain-collection` spec discovers its own interface, entries, item implementations and proofs.

```sh
tm scaffold idiomatic.arch/domain --at domain --set concept=pricing --set collection=fees --set entry=flat
tm scaffold idiomatic.arch/domain-collection --at domain/src/pricing/collections/fees --set entry=flat

tm scaffold idiomatic.arch/domain-adapter --at adapter --set concept=palette --set collection=colors --set entry=red
tm scaffold idiomatic.arch/domain-collection --at adapter/src/palette/collections/colors --set entry=red
```

The collection paths are shown below. The parent scaffolds also offer optional concept roles.

```text
domain/src/
├── pricing.rs
└── pricing/
    ├── collections.rs
    └── collections/
        ├── fees.rs
        └── fees/
            ├── interface.rs
            ├── flat.rs
            └── flat/
                ├── item.rs
                └── item_test.rs
adapter/src/
├── palette.rs
└── palette/
    ├── collections.rs
    └── collections/
        ├── colors.rs
        └── colors/
            ├── interface.rs
            ├── red.rs
            └── red/
                ├── item.rs
                └── item_test.rs
```

Define the associated data and operations on the collection interface. Existing interfaces stay intact. The examples use a request, an output and an operation called `apply`. The member template leaves these and the actual test call open. `FlatItem<D>::new(dependencies)` retains the dependencies privately. Only the request enters `apply(&self, request)`. The test supplies the dependencies, a request and an independently expected answer. Declarative members can supply associated data without a constructor.

Two disposable Rust crates isolated the nested roles, with minimal Cargo manifests and library roots and unused optional concept files removed. Both `tm check` and Rust rejected all seven blanks per collection. After filling the flat fee and red-channel extraction, both tests passed and TM reported zero findings. Rescaffolding preserved the completed files.

```sh
tm scaffold idiomatic.arch/domain-collection --at adapter/src/palette/collections/colors --set entry=blue
```

A sibling needs no manifest change. The existing `colors.rs` is preserved, so add `pub(crate) mod blue;` there. TM reported the unlinked files and all six new member blanks. After linking and filling the sibling, `tm check` passed and `cargo test --offline --workspace --lib` passed all three tests.

For a declarative member implemented through a generator, supply the declaration name while scaffolding the member. For example, the following command leaves the declaration, generator call and independent proof open. It creates no service constructor.

```sh
tm scaffold idiomatic.arch/domain-collection --at domain/src/catalog/collections/records --set entry=event --set declaration=event
```

An additional two-member exercise checked both renderings. TM and Rust rejected twelve named blanks, then TM and all five filled tests passed. Scaffolding beside pre-existing member constants and types declared both modules. An existing parent file is always preserved. Add the new module declaration there to complete the link.

A separate check filled a fresh `DiscountsItem` contract using `reduce(&self, amount: u16)`. TM and Rust rejected all seven blanks. With a discount of seven, the injected operation reduced twelve to five. TM passed without suppressions, the four tests in the isolated workspace passed and a second render preserved the hashes of all four files.

The module template distinguishes a concept’s data files from its child collection’s files. Tests with and without existing collection data confirmed that only the collection’s own modules were linked. TM rejects inherent methods in collection interfaces and data files. Traits in the data files are also findings.
