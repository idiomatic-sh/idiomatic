//! Constants of the per-file walk contract.

#[cfg(test)]
use crate::author::types::Why;
#[cfg(test)]
use crate::connection::concepts::vocabulary::types::ParseConfigurationIdentity;

/// Standard explanation when an optional capability is unavailable from a language provider.
#[cfg(test)]
pub(crate) const UNAVAILABLE_CAPABILITY: Why =
    Why::literal(b"The requested optional capability is unavailable from this provider.");

/// Empty parser configuration identity for fixture walks without configuration.
#[cfg(test)]
pub(crate) const NO_CONFIGURATION: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"");
