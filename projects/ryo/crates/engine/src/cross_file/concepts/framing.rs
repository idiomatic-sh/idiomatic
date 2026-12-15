//! Request work-group planning, host/fact binding, and per-entry input framing.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
