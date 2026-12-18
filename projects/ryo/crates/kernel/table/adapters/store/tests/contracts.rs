//! Public store contracts exercised as an external caller.
#![cfg(test)]

use ryo_store as subject;
#[path = "support/store/factory.rs"]
mod graph;

#[path = "suites/contracts.rs"]
mod suites;
mod support;

#[path = "support/columns/fake.rs"]
mod pool;
