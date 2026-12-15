//! Load dictionary seeding, own-plan preparation, and `Programs` assembly.
pub(crate) mod factory;
pub(crate) mod interface;

/// Dictionary seeding and own-plan assembly operations.
mod service;
#[cfg(test)]
mod service_test;
/// Assembled load output handed back to [`crate::load::service`].
pub(crate) mod types;
