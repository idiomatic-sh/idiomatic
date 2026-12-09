//! Measuring-vocabulary literals for the `load` port.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point recorded around one [`super::interface::LoadPort::load`] envelope.
pub(crate) const LOAD_GROUPS_POINT: PointName = const { point_literal(b"load.groups") };

/// Measuring point recorded around loading one compatible rule/schema group.
pub(crate) const LOAD_GROUP_POINT: PointName = const { point_literal(b"load.group") };

/// Count name reporting how many groups were loaded in one envelope.
pub(crate) const LOAD_GROUPS_COUNT: CountName = const { count_literal(b"groups") };

/// Outcome recorded when at least one group was loaded.
pub(crate) const LOAD_LOADED_OUTCOME: OutcomeName = const { outcome_literal(b"loaded") };

/// Outcome recorded when an empty admission envelope needed zero loads.
pub(crate) const LOAD_EMPTY_OUTCOME: OutcomeName = const { outcome_literal(b"empty") };
