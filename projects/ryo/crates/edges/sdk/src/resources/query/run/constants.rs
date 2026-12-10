//! Constant diagnostic strings and instrumentation names for `query run`.

/// Diagnostic returned when `Runner::run` receives an empty query list.
pub(super) const EMPTY_QUERIES_MESSAGE: &str = "at least one query is required";

/// Diagnostic used if an inner `QueryUseCase` ever returns fewer answers than requests.
pub(super) const MISSING_ANSWER_MESSAGE: &str =
    "query use case returned fewer answers than requests";

/// Source identifier assigned to the root RyoQL query document.
pub(super) const ROOT_SOURCE_ID: &str = "<query>";

/// Point name emitted around `Linter` construction.
pub(super) const POINT_LINTER_NEW: &[u8] = b"sdk.linter.new";

/// Point name emitted around non-empty `Linter::lint` rounds.
pub(super) const POINT_LINTER_LINT: &[u8] = b"sdk.linter.lint";

/// Count name for input request counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Count name for output answer counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";
