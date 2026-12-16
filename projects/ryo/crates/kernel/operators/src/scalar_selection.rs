//! Select scalar implementations for one worker family.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
