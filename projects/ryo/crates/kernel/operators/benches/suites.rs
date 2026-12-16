//! Operator replay suites.
pub(crate) mod active_kernel;
pub(crate) mod compare;
pub(crate) mod file_run;
pub(crate) mod kernel_prepare;
pub(crate) mod kernels;
pub(crate) mod operator_catalog;
pub(crate) mod prefix;
#[path = "../tests/support/prefix/recorder.rs"]
mod prefix_observed;
#[path = "../tests/support/prefix/fixtures.rs"]
mod prefix_query;
pub(crate) mod prepare;
pub(crate) mod run;
pub(crate) mod run_driver;
pub(crate) mod snapshot;
pub(crate) mod stops;
pub(crate) mod worker;
