//! Copy table readers, piece iterators and raw untranslated readers.

pub(crate) mod interface;
pub(crate) mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
