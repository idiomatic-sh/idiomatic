//! Register the worker allocations suite.
#[path = "prefix/allocations_suite.rs"]
mod prefix;
#[path = "prepare/allocations_suite.rs"]
mod prepare;
#[path = "run/allocations_suite.rs"]
mod run;
#[path = "worker/allocations_suite.rs"]
mod worker;
