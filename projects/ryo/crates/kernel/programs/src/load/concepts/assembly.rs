//! Load dictionary seeding, own-plan preparation, and `Programs` assembly.
pub mod factory;
pub mod interface;

/// Dictionary seeding and own-plan assembly operations.
mod service;
#[cfg(test)]
mod service_test;
/// Assembled load output handed back to the [`crate::load::interface::LoadServicePort`].
pub mod types;
