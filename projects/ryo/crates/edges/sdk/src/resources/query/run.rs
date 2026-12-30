//! `query run` SDK entry composing single-file, streaming, and multi-file query execution.

pub(crate) mod composition;
mod constants;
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
