//! Measuring-vocabulary literals for the `kept_run` port.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point recorded around [`super::interface::KeptRunPort::lookup`].
pub(crate) const KEPT_RUN_LOOKUP_POINT: PointName = const { point_literal(b"kept_run.lookup") };

/// Measuring point recorded around [`super::interface::KeptRunPort::keep`].
pub(crate) const KEPT_RUN_KEEP_POINT: PointName = const { point_literal(b"kept_run.keep") };

/// Count name reporting how many scopes were opened or published.
pub(crate) const KEPT_RUN_SCOPES_COUNT: CountName = const { count_literal(b"scopes") };

/// Outcome recorded when a kept-run snapshot was opened.
pub(crate) const KEPT_RUN_OPENED_OUTCOME: OutcomeName = const { outcome_literal(b"opened") };

/// Outcome recorded when changed scopes were published to the store.
pub(crate) const KEPT_RUN_PUBLISHED_OUTCOME: OutcomeName = const { outcome_literal(b"published") };

/// Outcome recorded when lookup or keep was intentionally skipped (off or no changes).
pub(crate) const KEPT_RUN_SKIPPED_OUTCOME: OutcomeName = const { outcome_literal(b"skipped") };

/// Outcome recorded when the backing store refused lookup or keep.
pub(crate) const KEPT_RUN_REFUSED_OUTCOME: OutcomeName = const { outcome_literal(b"refused") };
