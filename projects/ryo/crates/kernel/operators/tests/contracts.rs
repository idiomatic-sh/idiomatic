//! Exercise the observable contract with the same static services used by an executor.
#![cfg(test)]

#[path = "support/run/builder.rs"]
mod builder;
#[path = "support/run/operations.rs"]
mod operations;
#[path = "support/instruments/projection.rs"]
mod projection;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/prefix/builder.rs"]
mod syntax;
#[path = "support/tables/fake.rs"]
mod tables;
