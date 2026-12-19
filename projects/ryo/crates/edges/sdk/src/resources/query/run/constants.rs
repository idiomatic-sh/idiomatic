//! Constant diagnostic strings, report keys, and instrumentation names for `query run`.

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

/// Line prefix for admission epoch counters in session report lines.
pub(crate) const REPORT_PREFIX_ADMISSION_EPOCH: &str = "ADMISSION_EPOCH ";
/// Line prefix for multi-round counter lines in session report lines.
pub(crate) const REPORT_PREFIX_TM_ROUND_COUNTS: &str = "TM_ROUND_COUNTS ";
/// Line prefix for live session summary lines in session report lines.
pub(crate) const REPORT_PREFIX_CHECK_SESSION_LIVE: &str = "CHECK_SESSION live ";

/// Key for reused admission binding entries.
pub(crate) const KEY_REUSED_BINDING_ENTRIES: &str = "reused_binding_entries";
/// Key for bulk-screened file count.
pub(crate) const KEY_BULK_SCREEN_FILES: &str = "bulk_screen_files";
/// Key for total calls count.
pub(crate) const KEY_CALLS: &str = "calls";
/// Key for total requests count.
pub(crate) const KEY_REQUESTS: &str = "requests";
/// Key for failed calls count.
pub(crate) const KEY_FAILED_CALLS: &str = "failed_calls";
/// Key for prepared programs count.
pub(crate) const KEY_PROGRAMS: &str = "programs";
/// Key for prepared bindings count.
pub(crate) const KEY_BINDINGS: &str = "bindings";
/// Key for candidate source files count.
pub(crate) const KEY_SOURCES: &str = "sources";
/// Key for file reads count.
pub(crate) const KEY_READS: &str = "reads";
/// Key for file parses count.
pub(crate) const KEY_PARSES: &str = "parses";
/// Key for distinct `(file, rule)` pairs count.
pub(crate) const KEY_DISTINCT_PAIRS: &str = "distinct_pairs";
/// Key for skipped evaluations count.
pub(crate) const KEY_SKIPPED: &str = "skipped";
/// Key for evaluated rules count.
pub(crate) const KEY_EVALUATED: &str = "evaluated";
/// Key for productive evaluations count.
pub(crate) const KEY_PRODUCTIVE: &str = "productive";
/// Key for empty evaluations count.
pub(crate) const KEY_EMPTY: &str = "empty";
/// Key for refused files count.
pub(crate) const KEY_REFUSED: &str = "refused";
/// Key for bound screen proofs count.
pub(crate) const KEY_BOUND_PROOFS: &str = "bound_proofs";
/// Key for literal positions inspected count.
pub(crate) const KEY_LITERAL_POSITIONS: &str = "literal_positions";
/// Key for certified pairs count.
pub(crate) const KEY_CERTIFIED_PAIRS: &str = "certified_pairs";
/// Key for requirement programs count.
pub(crate) const KEY_REQUIREMENT_PROGRAMS: &str = "requirement_programs";
/// Key for requirement bindings count.
pub(crate) const KEY_REQUIREMENT_BINDINGS: &str = "requirement_bindings";
/// Key for project visits count.
pub(crate) const KEY_VISIT_PROJECTS: &str = "visit_projects";
