#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// Shared worker fixtures compile against the same crate name in unit and external suites.
#[cfg(test)]
extern crate self as ryo_operators;
#[cfg(test)]
use kernels::service_test as test_kernels;

#[cfg(test)]
use run::service_test::{
    file_loans, kernel_fixture, test_admission, test_dispatch, test_feeds, test_observed,
    test_operations, test_probes, test_streams, test_tables as tables, test_tables,
    test_worker as run_factory, test_worker,
};

/// Select a scoped worker for a single kernel invocation.
pub mod active_kernel;
/// Scalar expressions and bound comparisons.
pub mod compare;
/// Sensitivity of operator results to incomplete inputs.
pub mod completeness;
/// Provider-selected access to a declared relation.
pub mod fact_reader;
/// Bind the fact reader used by direct and gated producer demands.
pub mod fact_selection;
pub mod factory;
/// File bytes, path handles and dictionary access for a worker.
pub mod file_resources;
/// Per-file worker operations over the selected ports.
pub mod file_run;
/// Bind the worker frame and its recorder.
pub mod frame_owner;
/// Bind and execute operator kernels.
pub mod kernel_prepare;
/// Execute prepared steps against the worker store.
pub mod kernels;
/// Bind scalar cell matching to one worker file.
pub mod match_binding;
/// Recorder ownership for measured operations.
pub mod observation;
/// Shared operands of authored calls.
pub mod operands;
/// Query vocabulary and per-operation output schemas.
pub mod operator_catalog;
/// Relations, syntax and file facts supplied by the engine.
pub mod plan_inputs;
/// Resolve the logical graph and its demands.
pub mod prepare;
/// Bind a file provider to the active worker’s restricted writer.
pub mod relation_fill;
/// Syntax rendering requests and outcomes.
pub mod render_rows;
/// Evaluate the graph on a worker.
pub mod run;
/// Select recursive producer execution.
pub mod run_driver;
/// Share the configured scalar vocabulary with stops, kernels and comparisons.
pub mod scalar_bindings;
/// Test bound predicates using the current file dictionary.
pub mod scalar_match;
/// Select scalar implementations for comparisons, kernel execution and stop decisions.
pub mod scalar_selection;
/// Persist and restore prepared graphs and their compiled syntax prefixes.
pub mod snapshot;
/// Ordinals and relation inputs in an authored or prepared plan.
pub mod steps;
/// Borrow a selected stop policy for the active file.
pub mod stop_file;
/// File-local reasons for an early empty result.
pub mod stops;
/// Bind plan codecs or syntax execution to their worker inputs.
pub mod worker;
/// Worker frame access with controlled table writes.
pub mod worker_frame;
/// Restricted table writes for engine workers.
pub mod worker_write;
pub mod write_policy;

#[cfg(test)]
mod cases;
/// Fused syntax execution selected by the worker.
pub mod prefix;
/// Prefix shortcuts bound to the current plan inputs and file resources.
pub mod prefix_file;
/// Open a one-shot syntax pass using the worker's selected evaluator.
pub mod prefix_pass;
