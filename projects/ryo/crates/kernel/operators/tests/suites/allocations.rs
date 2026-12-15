//! Register the worker allocations suite.
#[path = "compare/allocations_suite.rs"]
mod compare;
#[path = "prefix/allocations_suite.rs"]
mod prefix;
#[path = "prepare/allocations_suite.rs"]
mod prepare;
#[path = "run/allocations_suite.rs"]
mod run;
#[path = "snapshot/allocations_suite.rs"]
mod snapshot;
#[path = "worker/allocations_suite.rs"]
mod worker;
