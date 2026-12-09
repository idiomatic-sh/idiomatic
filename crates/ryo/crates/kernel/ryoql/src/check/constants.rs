//! Names reported by the check service.

/// Instrumentation point for `ryoql.check.link`.
pub(super) const CHECK_LINK_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.link");
/// Instrumentation point for `ryoql.check.inputs`.
pub(super) const CHECK_INPUTS_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.inputs");
/// Instrumentation point for `ryoql.check.validate`.
pub(super) const CHECK_VALIDATE_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.validate");
/// Instrumentation point for `ryoql.check`.
pub(super) const CHECK_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check");
/// Instrumentation outcome for `accepted`.
pub(super) const ACCEPTED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"accepted");
/// Instrumentation outcome for `refused`.
pub(super) const REFUSED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"refused");
/// Instrumentation point for `ryoql.check.parsed`.
pub(super) const CHECK_PARSED_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.parsed");
/// Instrumentation point for `ryoql.check.locate`.
pub(super) const CHECK_LOCATE_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.locate");
/// Instrumentation point for `ryoql.check.summary`.
pub(super) const CHECK_SUMMARY_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.check.summary");
