//! Stable measuring-point, count, outcome, and display literals for the `query` use case.

/// Default maximum number of rows retained in a [`super::types::RunReport`].
pub(super) const DEFAULT_ROW_LIMIT: usize = 20_usize;

/// Measuring point covering one `QueryUseCase::query` call.
pub(super) const POINT_QUERY_CALL: &[u8] = b"query.call";

/// Outcome recorded when a `query` call completes cleanly.
pub(super) const OUTCOME_COMPLETED: &[u8] = b"completed";

/// Measuring point covering one `QueryUseCase::rows` call.
pub(super) const POINT_ROWS: &[u8] = b"query.rows";

/// Measuring point covering memory budget probes before and after `rows` execution.
pub(super) const POINT_ROWS_MEMORY: &[u8] = b"query.rows.memory";

/// Measuring point covering heading resolution and ordered request construction for `rows`.
pub(super) const POINT_ROWS_REQUEST: &[u8] = b"query.rows.request";

/// Measuring point covering tabular report projection for `rows`.
pub(super) const POINT_ROWS_REPORT: &[u8] = b"query.rows.report";

/// Count name for input queries in `rows`.
pub(super) const COUNT_QUERIES_IN: &[u8] = b"queries_in";

/// Count name for total rows counted before truncation in `rows`.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Outcome recorded when `rows` answered a table cleanly.
pub(super) const OUTCOME_OK: &[u8] = b"ok";

/// Outcome recorded when `rows` refused or failed the run.
pub(super) const OUTCOME_REFUSED: &[u8] = b"refused";

/// Display text for [`super::types::QueryFlag::Raised`].
pub(super) const FLAG_RAISED: &str = "true";

/// Display text for [`super::types::QueryFlag::Lowered`].
pub(super) const FLAG_LOWERED: &str = "false";

/// Display text for [`super::types::UnspannedRefusal`].
pub(super) const UNSPANNED_REFUSAL_DISPLAY: &str = "unspanned";

/// Display text for [`super::types::EmptyHeadings`].
pub(super) const EMPTY_HEADINGS_DISPLAY: &str = "empty";

/// Diagnostic wording for a missing query parameter on a single-query `rows` call.
pub(super) const MISSING_PARAMETER_MESSAGE: &str = "missing parameter";

/// Diagnostic wording when the pipeline returns an empty answer vector for a `rows` request.
pub(super) const EMPTY_PIPELINE_RESULT_MESSAGE: &str =
    "pipeline returned no result for rows request";

/// Separator placed between rule identifiers in memory-budget error messages.
pub(super) const RULE_ID_SEPARATOR: &str = ", ";

#[cfg(test)]
pub(super) const FIXTURE_LINE_COUNT_QUERY: &str =
    "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);";
#[cfg(test)]
pub(super) const FIXTURE_BROKEN_QUERY: &str = "let broken = ???;";
#[cfg(test)]
pub(super) const FIXTURE_BROKEN_MARKER: &str = "???";
#[cfg(test)]
pub(super) const FIXTURE_BROKEN_RELATION: &str = "broken";
#[cfg(test)]
pub(super) const FIXTURE_RELATION_LINE_COUNT: &str = "filesystem.line-count";
#[cfg(test)]
pub(super) const FIXTURE_COLUMN_LINES: &str = "lines";
#[cfg(test)]
pub(super) const FIXTURE_MISSING_REASON: &str = "missing";
#[cfg(test)]
pub(super) const FIXTURE_REPO_ROOT: &str = "/repo";
#[cfg(test)]
pub(super) const FIXTURE_PARSE_EXPECT: &str = "fixture query must wrap";
#[cfg(test)]
pub(super) const FIXTURE_RULE_ID_EXPECT: &str = "fixture rule id must be valid";
#[cfg(test)]
pub(super) const FIXTURE_PREPARE_EXPECT: &str = "fixture logical program must prepare";
