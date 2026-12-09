//! Measuring-vocabulary literals for the `refusal` port.

use instrumentation::{OutcomeName, PointName, outcome_literal, point_literal};

/// Measuring point recorded around [`super::interface::RefusalPort::refusal`].
pub(crate) const REFUSAL_EXPLAIN_POINT: PointName = const { point_literal(b"refusal.explain") };

/// Outcome recorded when a refusal had no source span.
pub(crate) const REFUSAL_UNSPANNED_OUTCOME: OutcomeName = const { outcome_literal(b"unspanned") };
