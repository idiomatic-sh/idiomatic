//! Stable measuring-point and outcome literals for the `query` use case.

/// Measuring point covering one `QueryUseCase::query` call.
pub(super) const POINT_QUERY_CALL: &[u8] = b"query.call";

/// Outcome recorded when a `query` call completes cleanly.
pub(super) const OUTCOME_COMPLETED: &[u8] = b"completed";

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
pub(super) const FIXTURE_CROSS_FILE_RELATION: &str = "cf_rel";
#[cfg(test)]
pub(super) const FIXTURE_REPO_PARTIAL: &str = "repo partial";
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
