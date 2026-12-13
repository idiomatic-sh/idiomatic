//! Syntax kind vocabulary check.

pub(crate) mod constants;
/// Kind-check interface.
pub mod interface;
/// Concrete [`interface::KindCheckServicePort`] service.
pub mod service;
#[cfg(test)]
mod service_test;
/// Kind-check outcome types.
pub mod types;
