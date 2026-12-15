//! Register the worker contracts suite.
#[path = "compare/contracts_suite.rs"]
mod compare;
#[path = "kernel_prepare/contracts_suite.rs"]
mod kernel_prepare;
#[path = "kernels/contracts_suite.rs"]
mod kernels;
#[path = "prefix/contracts_suite.rs"]
mod prefix;
#[path = "prepare/contracts_suite.rs"]
mod prepare;
#[path = "run/contracts_suite.rs"]
mod run;
#[path = "snapshot/contracts_suite.rs"]
mod snapshot;
#[path = "worker/contracts_suite.rs"]
mod worker;
