//! Stable measuring-point, count, and outcome literals for the `rows` use case.

/// Measuring point covering one `RowsUseCase::rows` call.
pub(super) const POINT_ROWS: &[u8] = b"query.rows";

/// Measuring point covering memory budget probes before and after execution.
pub(super) const POINT_ROWS_MEMORY: &[u8] = b"query.rows.memory";

/// Resolve the headings and construct the ordered pipeline request.
pub(super) const POINT_ROWS_REQUEST: &[u8] = b"query.rows.request";

/// Project a successful result into the table delivered to the caller.
pub(super) const POINT_ROWS_REPORT: &[u8] = b"query.rows.report";

/// Count name for input queries.
pub(super) const COUNT_QUERIES_IN: &[u8] = b"queries_in";

/// Count name for total rows counted before truncation.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Outcome recorded when `rows` answered a table cleanly.
pub(super) const OUTCOME_OK: &[u8] = b"ok";

/// Outcome recorded when `rows` refused or failed the run.
pub(super) const OUTCOME_REFUSED: &[u8] = b"refused";

/// Diagnostic wording for a missing query parameter on a single-query `rows` call.
pub(super) const MISSING_PARAMETER_MESSAGE: &str = "missing parameter";

/// Diagnostic wording when the pipeline returns an empty answer vector for a rows request.
pub(super) const EMPTY_PIPELINE_RESULT_MESSAGE: &str =
    "pipeline returned no result for rows request";

/// Separator placed between rule identifiers in memory-budget error messages.
pub(super) const RULE_ID_SEPARATOR: &str = ", ";
