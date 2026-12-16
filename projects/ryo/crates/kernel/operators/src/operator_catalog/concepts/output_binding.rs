//! Borrow the selected worker and active IO for one operator write.
pub mod factory;
pub mod interface;
#[cfg(test)]
pub(crate) mod interface_test;
mod service;
#[cfg(test)]
mod service_test;
