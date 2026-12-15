//! Copy table readers, piece iterators and raw untranslated readers.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
