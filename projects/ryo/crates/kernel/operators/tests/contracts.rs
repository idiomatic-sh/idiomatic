//! Exercise the observable contract with the same static services used by an executor.
#![cfg(test)]

#[path = "support/run/builder.rs"]
mod builder;
#[path = "support/file_loans/builder.rs"]
mod file_loans;
#[path = "support/function_file/builder.rs"]
mod function_file;
#[path = "support/kernel/builder.rs"]
mod kernel_fixture;
#[path = "support/operations/builder.rs"]
mod operations;
#[path = "support/operator_catalog/builder.rs"]
mod operator_catalog;
#[path = "support/producer/builder.rs"]
mod producer;
#[path = "support/projection/recorder.rs"]
mod projection;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/scalar_selection/fixtures.rs"]
mod scalar_fixtures;
#[path = "support/stops/builder.rs"]
mod stops;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/prefix/builder.rs"]
mod syntax;
#[path = "support/tables/fake.rs"]
mod tables;
