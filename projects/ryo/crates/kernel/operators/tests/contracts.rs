//! Exercise the observable contract with the same static services used by an executor.
#![cfg(test)]

#[path = "support/file_loans/factory.rs"]
mod file_loans;
#[path = "support/function_file/factory.rs"]
mod function_file;
#[path = "support/kernel/factory.rs"]
mod kernel_fixture;
#[path = "support/operations/factory.rs"]
mod operations;
#[path = "support/operator_catalog/factory.rs"]
mod operator_catalog;
#[path = "support/producer/factory.rs"]
mod producer;
#[path = "support/projection/recorder.rs"]
mod projection;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/run/factory.rs"]
mod run_factory;
#[path = "support/scalar_selection/fixtures.rs"]
mod scalar_fixtures;
#[path = "support/stops/factory.rs"]
mod stops;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/prefix/factory.rs"]
mod syntax;
#[path = "support/tables/fake.rs"]
mod tables;
