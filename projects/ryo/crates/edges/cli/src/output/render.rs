//! The private `Render` adapters: one per output format, picked once at composition.

pub(crate) mod adapters;
#[cfg(test)]
mod contract;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;
