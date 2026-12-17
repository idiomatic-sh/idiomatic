//! Integration contract test harness for `ryo_programs`.
#![cfg(test)]

#[path = "support/instruments/fixtures.rs"]
mod fixtures;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;

#[path = "support/selection/builder.rs"]
mod composition;

#[path = "support/graph/builder.rs"]
pub(crate) mod graph;

#[path = "support/prepare/builder.rs"]
mod prepare;
