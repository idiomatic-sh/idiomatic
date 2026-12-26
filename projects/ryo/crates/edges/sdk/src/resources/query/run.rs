//! `query run` SDK entry composing caller-selected `QueryUseCase` execution.

pub(crate) mod composition;
pub(crate) mod entry;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod composition_test;
#[cfg(test)]
mod entry_test;
