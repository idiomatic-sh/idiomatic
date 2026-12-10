//! `query cache`: caller-chosen findings stores for [`crate::resources::query::run::types::Linter`].

pub(crate) mod composition;
pub(crate) mod entry;
pub(crate) mod schemas;

#[cfg(test)]
mod entry_test;

#[cfg(test)]
mod composition_test;

pub use crate::domain::cache::types::KeptRun;
pub use entry::{at, at_with, memory, memory_with, off};
