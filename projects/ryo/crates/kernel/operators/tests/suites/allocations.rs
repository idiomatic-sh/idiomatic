//! Register the operator allocations suite.
#[path = "active_kernel/allocations_suite.rs"]
mod active_kernel;
#[path = "compare/allocations_suite.rs"]
mod compare;
#[path = "fact_selection/allocations_suite.rs"]
mod fact_selection;
#[path = "file_run/allocations_suite.rs"]
mod file_run;
#[path = "frame_owner/allocations_suite.rs"]
mod frame_owner;
#[path = "kernel_prepare/allocations_suite.rs"]
mod kernel_prepare;
#[path = "kernels/allocations_suite.rs"]
mod kernels;
#[path = "operator_catalog/allocations_suite.rs"]
mod operator_catalog;
#[path = "prefix/allocations_suite.rs"]
mod prefix;
#[path = "prepare/allocations_suite.rs"]
mod prepare;
#[path = "run/allocations_suite.rs"]
mod run;
#[path = "run_driver/allocations_suite.rs"]
mod run_driver;
#[path = "scalar_selection/allocations_suite.rs"]
mod scalar_selection;
#[path = "snapshot/allocations_suite.rs"]
mod snapshot;
#[path = "stops/allocations_suite.rs"]
mod stops;
#[path = "worker/allocations_suite.rs"]
mod worker;
#[path = "write_policy/allocations_suite.rs"]
mod write_policy;
