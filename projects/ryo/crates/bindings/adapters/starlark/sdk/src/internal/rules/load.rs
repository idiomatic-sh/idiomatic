//! `rules load` entry wiring and schema boundary translation.

pub(crate) mod composition;
mod entry;
pub(crate) mod factory;
pub(crate) mod schemas;

#[cfg(test)]
mod composition_test;
#[cfg(test)]
mod entry_test;
