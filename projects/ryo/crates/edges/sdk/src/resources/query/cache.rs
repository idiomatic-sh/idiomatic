//! `query cache`: caller-chosen findings stores for [`crate::query::Linter`].

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod constants;
mod entry;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod entry_test;

#[cfg(test)]
mod composition_test;

pub use crate::domain::cache::types::KeptRun;
