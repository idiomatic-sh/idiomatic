//! `query run`: `Runner`, `WorkerPool`, `DefaultScheduler`, and `SequentialScheduler`.

pub(crate) mod composition;
#[cfg(test)]
mod composition_test;
pub(crate) mod connections;
pub(crate) mod constants;
pub(crate) mod corpus;
pub(crate) mod entry;
pub(crate) mod factory;
pub(crate) mod headings;
pub(crate) mod interface;
pub(crate) mod openers;
pub(crate) mod pool;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod entry_test;
