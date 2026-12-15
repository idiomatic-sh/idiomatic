//! Constant diagnostic strings and instrumentation names for `query run`.

/// Diagnostic returned when `Runner::run` receives an empty query list.
pub(super) const EMPTY_QUERIES_MESSAGE: &str = "at least one query is required";

/// Diagnostic used if an inner `QueryUseCase` ever returns fewer answers than requests.
pub(super) const MISSING_ANSWER_MESSAGE: &str =
    "query use case returned fewer answers than requests";

/// Source identifier assigned to the root RyoQL query document.
pub(super) const ROOT_SOURCE_ID: &str = "<query>";

/// Time spent dispatching a checked tabular query.
pub(super) const RUN_DISPATCH: &[u8] = b"sdk.run.dispatch";
