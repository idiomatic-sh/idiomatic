//! Public store contracts exercised as an external caller.
#![cfg(test)]

use ryo_store as subject;

#[path = "suites/contracts.rs"]
mod suites;
mod support;

#[path = "support/pool/measured.rs"]
mod pool;
