//! Syntax kind vocabulary check.

pub(crate) mod constants;
pub mod factory;
/// Kind-check interface.
pub mod interface;
/// Concrete [`interface::KindCheckServicePort`] service.
mod service;
#[cfg(test)]
mod service_test;
/// Kind-check outcome types.
pub mod types;
