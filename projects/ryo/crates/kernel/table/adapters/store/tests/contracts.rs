//! Public store contracts exercised as an external caller.
#![cfg(test)]

use ryo_store as subject;
#[path = "support/worker/builder.rs"]
mod worker_builder;

#[path = "suites/contracts.rs"]
mod suites;
mod support;
