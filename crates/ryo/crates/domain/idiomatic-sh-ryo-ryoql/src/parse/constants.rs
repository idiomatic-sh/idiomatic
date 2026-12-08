//! Names reported by the parse service.

/// Instrumentation count for `rows_in`.
pub(super) const ROWS_IN_COUNT: instrumentation::CountName =
    instrumentation::count_literal(b"rows_in");
/// Instrumentation count for `rows_out`.
pub(super) const ROWS_OUT_COUNT: instrumentation::CountName =
    instrumentation::count_literal(b"rows_out");
/// Instrumentation point for `ryoql.parse.modules`.
pub(super) const PARSE_MODULES_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.parse.modules");
/// Instrumentation outcome for `parsed`.
pub(super) const PARSED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"parsed");
/// Instrumentation outcome for `unread`.
pub(super) const UNREAD_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"unread");
/// Instrumentation point for `ryoql.parse.rules`.
pub(super) const PARSE_RULES_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.parse.rules");
