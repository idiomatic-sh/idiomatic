//! Request work-group planning, host/fact binding, and per-entry input framing.

pub mod schema;
pub mod service;
pub mod types;

#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
