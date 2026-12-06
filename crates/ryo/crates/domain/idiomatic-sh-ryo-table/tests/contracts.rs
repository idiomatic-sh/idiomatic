//! Public table behavior exercised as an external caller.
#![cfg(test)]
use ryo_table as subject;
// Executable table contracts.
#[path = "support/row_lookup/builder.rs"]
mod capture;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/ports.rs"]
mod support;
