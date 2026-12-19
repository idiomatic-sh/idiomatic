//! A single execution retains exclusive access to the worker up to publication or rollback.
pub mod factory;
pub mod interface;
#[cfg(test)]
pub(in crate::kernels) mod interface_test;
mod service;
#[cfg(test)]
mod service_test;
