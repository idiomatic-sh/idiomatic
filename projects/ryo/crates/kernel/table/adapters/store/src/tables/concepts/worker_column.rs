//! Copy column cursors and threshold-triggered translation caches for lent columns.

pub(crate) mod interface;
pub mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
