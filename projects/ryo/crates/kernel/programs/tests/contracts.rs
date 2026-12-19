//! Integration contract test harness for `ryo_programs`.
#![cfg(test)]

#[path = "support/instruments/fixtures.rs"]
mod fixtures;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;

#[path = "support/selection/factory.rs"]
mod composition;

#[path = "support/graph/factory.rs"]
pub(crate) mod graph;

#[path = "support/prepare/factory.rs"]
mod prepare;
