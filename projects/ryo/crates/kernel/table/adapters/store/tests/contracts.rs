//! Public store contracts exercised as an external caller.
#![cfg(test)]

use ryo_store as subject;
use ryo_store::{column_pool, tables};
#[path = "support/worker/builder.rs"]
mod worker_builder;

#[path = "suites/contracts.rs"]
mod suites;
mod support;
