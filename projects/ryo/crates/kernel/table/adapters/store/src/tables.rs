//! Columnar table storage, lending readers, packed transport blocks, populations and answer rows.

pub(crate) mod composition;
pub mod concepts;
pub mod constants;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
pub(crate) mod types_test;
