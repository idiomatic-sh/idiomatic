//! Capability collections reported by a walk engine.

use ryo_relations::catalog::types::OptionalCapability;

/// Optional capabilities promised by a language registration.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionalCapabilities(pub Vec<OptionalCapability>);
