//! Instrumentation point for per-file decision DAG initialization.

/// Resetting deduplication state is separate from dispatching a syntax node.
pub(super) const POINT_RESET_FILE: &str =
    "ryo_operators::direct_match::concepts::decision_dag::service.reset_file";
