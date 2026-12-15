# Collection items

A collection defines one contract for several implementations. The edge chooses the fee schedule. The crate factory passes it to that member’s `factory::new`. The caller can then use the item through the collection contract. Adding another member requires its files and module declaration. The workspace manifest has no per-item list.

## Layout

This standalone [domain](domain.md) example uses a pricing concept. Its public API exposes the tier, fee and pricing service contract. The collection stays internal. A [domain adapter](domain-adapter.md) uses the same layout. The general collection role also supports a contract imported from another crate. In that case the imported trait replaces the local `interface.rs`.

```text
src/
├── lib.rs
├── factory.rs
├── pricing.rs
└── pricing/
    ├── factory.rs
    ├── interface.rs
    ├── service.rs
    ├── service_test.rs
    ├── types.rs
    ├── collections.rs
    └── collections/
        ├── fees.rs
        └── fees/
            ├── interface.rs
            ├── flat.rs
            └── flat/
                ├── factory.rs
                ├── item.rs
                └── item_test.rs
```

## Scaffold an executable member

For a domain crate registered at `engine`, request the collection and its first member together.

```sh
tm scaffold domain-crate --at engine --set concept=pricing --set collection=fees --set entry=flat
```

The parent render creates `fees/interface.rs`, `fees/flat.rs` and the three files under `fees/flat/` shown above. Fill the constructor, implementation and proof together. Run the same command with a different entry for a sibling. Existing files are preserved, so declare the sibling in the existing collection module.

A declaration-only catalog owns its own member template. It supplies data and a proof without constructing a runtime object.

## Filled example

The fee schedule is an injected function. The item owns it for its lifetime. An individual call carries just the account tier. The associated type bindings on the factory result tell the caller which request it accepts and which fee it returns.

```rust
// src/lib.rs
pub mod factory;
pub mod pricing;

// src/pricing.rs
pub(crate) mod collections;
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;

// src/pricing/types.rs
pub enum Tier { Member, Guest }

#[derive(Debug, PartialEq, Eq)]
pub enum Fee { Waived, Standard }

// src/pricing/interface.rs
use super::types::{Fee, Tier};

pub trait PricingServicePort {
    fn pricing(&self, tier: Tier) -> Fee;
}

// src/pricing/collections.rs
pub(crate) mod fees;

// src/pricing/collections/fees.rs
pub(crate) mod flat;
pub(crate) mod interface;

// src/pricing/collections/fees/interface.rs
pub(crate) trait FeesItem {
    type Request;
    type Output;

    fn apply(&self, request: Self::Request) -> Self::Output;
}

// src/pricing/collections/fees/flat.rs
pub(crate) mod factory;
mod item;

#[cfg(test)]
mod item_test;
```

The private `item` module lets its sibling factory construct the implementation. The crate can name the factory and the trait. It cannot name `flat::item::FlatItem` from outside `flat`.

```rust
// src/pricing/collections/fees/flat/item.rs
use super::super::interface::FeesItem;
use crate::pricing::types::{Fee, Tier};

pub(super) struct FlatItem<S> {
    schedule: S,
}

impl<S> FlatItem<S> {
    pub(super) fn new(schedule: S) -> Self {
        Self { schedule }
    }
}

impl<S: Fn(Tier) -> Fee> FeesItem for FlatItem<S> {
    type Request = Tier;
    type Output = Fee;

    fn apply(&self, request: Tier) -> Fee {
        (self.schedule)(request)
    }
}

// src/pricing/collections/fees/flat/factory.rs
use super::super::interface::FeesItem;
use crate::pricing::types::{Fee, Tier};
use super::item::FlatItem;

pub(crate) fn new(
    schedule: impl Fn(Tier) -> Fee,
) -> impl FeesItem<Request = Tier, Output = Fee> {
    FlatItem::new(schedule)
}
```

The edge supplies the schedule and instruments to the public crate constructor. Only the crate and its pricing service need to know the collection contract. The service measures each call using the same instrumentation dependency as the [domain example](domain.md).

```rust
// src/factory.rs
use crate::pricing::{self, interface::PricingServicePort, types::{Fee, Tier}};

pub fn new(schedule: impl Fn(Tier) -> Fee, kit: impl instrumentation::Instruments)
    -> impl PricingServicePort
{
    let fees = pricing::collections::fees::flat::factory::new(schedule);
    pricing::factory::new(fees, kit)
}

// src/pricing/factory.rs
use super::{
    collections::fees::interface::FeesItem, interface::PricingServicePort,
    service::PricingService, types::{Fee, Tier},
};

pub(crate) fn new(
    fees: impl FeesItem<Request = Tier, Output = Fee>,
    kit: impl instrumentation::Instruments,
) -> impl PricingServicePort {
    PricingService::new(fees, kit)
}

// src/pricing/service.rs
use super::{
    collections::fees::interface::FeesItem, interface::PricingServicePort,
    types::{Fee, Tier},
};
use instrumentation::Instruments;

pub(super) struct PricingService<F, I> {
    fees: F,
    kit: I,
}

impl<F, I> PricingService<F, I> {
    pub(super) fn new(fees: F, kit: I) -> Self {
        Self { fees, kit }
    }
}

impl<F: FeesItem<Request = Tier, Output = Fee>, I: Instruments> PricingServicePort
    for PricingService<F, I>
{
    fn pricing(&self, tier: Tier) -> Fee {
        self.kit.measure(instrumentation::point_literal(b"pricing.fee"), || {
            self.fees.apply(tier)
        })
    }
}

// src/pricing/service_test.rs
use super::{interface::PricingServicePort, types::{Fee, Tier}};

fn check(service: &impl PricingServicePort) {
    assert_eq!(service.pricing(Tier::Member), Fee::Waived);
    assert_eq!(service.pricing(Tier::Guest), Fee::Standard);
}

#[test]
fn honors_the_supplied_schedule() {
    let fees = super::collections::fees::flat::factory::new(|tier| match tier {
        Tier::Member => Fee::Waived,
        Tier::Guest => Fee::Standard,
    });
    check(&super::factory::new(fees, instrumentation::Off));
}
```

An external caller that imports this crate as `billing` needs only the public types and service contract.

```rust
// caller.rs
use billing::pricing::{interface::PricingServicePort, types::{Fee, Tier}};

fn main() {
    let schedule = |tier| match tier {
        Tier::Member => Fee::Waived,
        Tier::Guest => Fee::Standard,
    };
    let service = billing::factory::new(schedule, instrumentation::Off);
    assert_eq!(service.pricing(Tier::Guest), Fee::Standard);
}
```

The member test supplies a schedule directly and exercises both outcomes through the returned contract.

```rust
// src/pricing/collections/fees/flat/item_test.rs
use super::super::interface::FeesItem;
use crate::pricing::types::{Fee, Tier};
use super::factory;

#[test]
fn uses_the_injected_schedule() {
    let fees = factory::new(|tier| match tier {
        Tier::Member => Fee::Waived,
        Tier::Guest => Fee::Standard,
    });
    assert_eq!(fees.apply(Tier::Member), Fee::Waived);
    assert_eq!(fees.apply(Tier::Guest), Fee::Standard);
}
```

## Scope and verification

The Rust 2024 example compiled with warnings denied against the instrumentation library. Both unit tests and the separately compiled external caller passed.

- The general `collection` role places `item` on every member directory. Each item owns a private implementation, a crate-visible factory and a test.
- The `domain-collection` role also supports declarations that supply only associated constants or types. They have no runtime dependency to inject. An operation on the contract or a function in the member requires a factory. TM treats macro calls in either file as executable because it cannot inspect their expansion.
- Native TM scenarios cover module visibility, sibling factory placement, the constructor signature and the distinction between behavior and associated data. A macro such as `reads!` can declare an implementation. Its invocation alone cannot establish the generated trait bindings or prove that the implementation uses the supplied dependencies. Rust compilation checks those bindings, and behavioral tests exercise the injected collaborator.
