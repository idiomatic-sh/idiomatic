//! Load dictionary seeding, own-plan preparation, and `Programs` assembly.

/// Dictionary seeding and own-plan assembly operations.
pub(crate) mod service;
#[cfg(test)]
mod service_test;
/// Assembled load output handed back to [`crate::load::service`].
pub(crate) mod types;
