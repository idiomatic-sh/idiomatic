//! Project context lookup; only the filesystem adapter may inspect disk package markers.
pub(crate) mod adapters;
pub(crate) mod factory;
pub(crate) mod interface;

#[cfg(test)]
pub(crate) mod fixtures;
