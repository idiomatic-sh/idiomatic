//! Marking passes over expanded plan steps.

pub(crate) mod concepts;
/// Column and counter spellings owned by the marking passes.
pub(crate) mod constants;
/// Public [`interface::Passes`] seam.
pub mod interface;
/// Concrete [`service::PassesService`].
pub mod service;
#[cfg(test)]
mod service_test;
