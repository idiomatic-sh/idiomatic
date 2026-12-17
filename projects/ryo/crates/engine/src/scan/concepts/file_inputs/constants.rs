//! Standard explanation for unsupported optional catalog requests.

/// Provider has no coverage for the requested optional relation.
pub(super) const UNAVAILABLE_CAPABILITY: &str =
    "The requested optional capability is unavailable from this provider.";
