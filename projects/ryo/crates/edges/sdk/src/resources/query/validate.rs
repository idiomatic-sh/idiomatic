//! `query validate`.

pub(crate) mod composition;
pub(crate) mod constants;
mod entry;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
mod types;

pub use entry::operator_word;
pub use types::Validator;

#[cfg(test)]
mod composition_test;

#[cfg(test)]
mod entry_test;
