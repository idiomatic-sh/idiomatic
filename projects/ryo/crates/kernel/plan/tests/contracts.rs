#![cfg(test)]
//! Integration contract test harness for `ryo_plan`.
#[path = "support/typing/factory.rs"]
mod graph;
#[path = "support/expansion/fixtures.rs"]
mod inputs;

#[path = "support/instruments/fixtures.rs"]
mod fixtures;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;
