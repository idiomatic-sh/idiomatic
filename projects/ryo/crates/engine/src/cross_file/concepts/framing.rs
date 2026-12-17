//! Request work-group planning, host/fact binding, and per-entry input framing.

pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
