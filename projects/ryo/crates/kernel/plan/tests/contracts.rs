//! Integration contract test harness for `ryo_plan`.
#![cfg(test)]

#[path = "support/instruments/fixtures.rs"]
mod fixtures;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;
