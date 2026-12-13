//! Factory opening worker stores on assigned column pool shares.

pub mod interface;
pub(crate) mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
