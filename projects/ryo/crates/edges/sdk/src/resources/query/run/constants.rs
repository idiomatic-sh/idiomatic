//! Constant diagnostic strings and instrumentation names for `query run`.

/// Diagnostic returned when `Runner::run` receives an empty query list.
pub(super) const EMPTY_QUERIES_MESSAGE: &str = "at least one query is required";

/// Diagnostic used if an inner `QueryUseCase` ever returns fewer answers than requests.
pub(crate) const MISSING_ANSWER_MESSAGE: &str =
    "query use case returned fewer answers than requests";

/// Source identifier assigned to the root RyoQL query document.
pub(crate) const ROOT_SOURCE_ID: &str = "<query>";

/// Diagnostic returned when heading resolution receives an empty root query.
pub(crate) const BLANK_ROOT_HEADING_MESSAGE: &str = "query text is blank";

/// Time spent dispatching a checked tabular query.
pub(super) const RUN_DISPATCH: &[u8] = b"sdk.run.dispatch";

/// Fallback message returned when a missing contribution cannot be attributed to a disk open error.
pub(super) const CANNOT_READ_FILE_MESSAGE: &str = "cannot read the file";

/// Refusal message returned when a missing-contribution path escapes its repository root.
pub(super) const PATH_ESCAPES_ROOT_MESSAGE: &str = "path escapes repository root";

/// Diagnostic returned when a disk request supplies an empty repository root path.
pub(crate) const EMPTY_ROOT_MESSAGE: &str = "repository root path must not be empty";
