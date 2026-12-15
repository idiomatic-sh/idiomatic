//! Measuring-vocabulary literals for the `load` port.

/// Measuring point recorded around one [`super::interface::LoadOutboundPort::load`] envelope.
pub(crate) const LOAD_GROUPS_POINT: &[u8] = b"load.groups";

/// Measuring point recorded around loading one compatible rule/schema group.
pub(crate) const LOAD_GROUP_POINT: &[u8] = b"load.group";

/// Count name reporting how many groups were loaded in one envelope.
pub(crate) const LOAD_GROUPS_COUNT: &[u8] = b"groups";

/// Outcome recorded when at least one group was loaded.
pub(crate) const LOAD_LOADED_OUTCOME: &[u8] = b"loaded";

/// Outcome recorded when an empty admission envelope needed zero loads.
pub(crate) const LOAD_EMPTY_OUTCOME: &[u8] = b"empty";

/// Outcome recorded when a precompiled rule pack was restored from the on-disk `.ryopack` cache.
pub(crate) const LOAD_HIT_OUTCOME: &[u8] = b"hit";

/// Outcome recorded when a rule group missed the on-disk `.ryopack` cache and compiled fresh.
pub(crate) const LOAD_MISS_OUTCOME: &[u8] = b"miss";
