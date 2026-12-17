//! Canonical instruction slots.
use super::types::{DomainId, NeedId};
/// Canonical domain index representing all tree positions.
pub(crate) const DOMAIN_ANY: DomainId = DomainId(0_usize);

/// Canonical domain index representing the empty node set.
pub(crate) const DOMAIN_EMPTY: DomainId = DomainId(1_usize);

/// Canonical need index representing a trivially satisfied requirement.
pub(crate) const NEED_ANY: NeedId = NeedId(0_usize);

/// Canonical need index representing an unsatisfiable requirement.
pub(crate) const NEED_EMPTY: NeedId = NeedId(1_usize);
