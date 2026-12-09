//! Measuring-vocabulary literals for the `query_headings` port.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point recorded around [`super::interface::QueryHeadingsPort::headings`].
pub(crate) const QUERY_HEADINGS_RESOLVE_POINT: PointName =
    const { point_literal(b"query_headings.resolve") };

/// Count name reporting how many headings were resolved.
pub(crate) const QUERY_HEADINGS_HEADINGS_COUNT: CountName = const { count_literal(b"headings") };

/// Outcome recorded when projection headings were resolved.
pub(crate) const QUERY_HEADINGS_RESOLVED_OUTCOME: OutcomeName =
    const { outcome_literal(b"resolved") };

/// Outcome recorded when the query was refused before headings could be resolved.
pub(crate) const QUERY_HEADINGS_REFUSED_OUTCOME: OutcomeName =
    const { outcome_literal(b"refused") };
