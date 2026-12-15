#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// Shared worker fixtures compile against the same crate name in unit and external suites.
#[cfg(test)]
extern crate self as ryo_operators;
pub use compare::service::{CompareService, FunctionItems};
#[cfg(test)]
use kernels::service_test as test_kernels;
pub use operator_catalog::service::{OperatorCatalogService, OperatorItems};
pub use prepare::service::{PrepareService, emit, input, logical_program, node};
pub use run::concepts::resources::service::{bytes, capture_path};
#[cfg(test)]
use run::service_test::{
    test_admission, test_dispatch, test_feeds, test_observed, test_operations, test_probes,
    test_streams, test_tables as tables, test_tables, test_worker as builder, test_worker,
};
pub use stops::service::StopsService;

/// Scalar expressions and bound comparisons.
pub mod compare;
/// Sensitivity of operator results to incomplete inputs.
pub mod completeness;
pub mod factory;
/// Bind and execute operator kernels.
pub mod kernel_prepare;
/// Execute prepared steps against the worker store.
pub mod kernels;
/// Bind scalar cell matching to one worker file.
pub mod match_binding;
/// Shared operands of authored calls.
pub mod operands;
/// Query vocabulary and per-operation output schemas.
pub mod operator_catalog;
/// Resolve the logical graph and its demands.
pub mod prepare;
/// Evaluate the graph on a worker.
pub mod run;
/// Test bound predicates using the current file dictionary.
pub mod scalar_match;
/// Ordinals and relation inputs in an authored or prepared plan.
pub mod steps;
/// File-local reasons for an early empty result.
pub mod stops;
/// Bind plan codecs or syntax execution to their worker inputs.
pub mod worker;
/// Restricted table writes for engine workers.
pub mod worker_write;

#[cfg(test)]
mod cases;
/// Fused syntax execution selected by the worker.
pub mod prefix;
