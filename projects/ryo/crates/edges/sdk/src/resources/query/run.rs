//! `query run`: tabular RyoQL execution over a repository.

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod constants;
mod entry;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod composition_test;
#[cfg(test)]
mod entry_test;
