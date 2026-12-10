//! `query run`: `Linter`, `WorkerPool`, `DefaultScheduler`, `SequentialScheduler`, and
//! `query::run`.

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod corpus;
pub(crate) mod entry;
pub(crate) mod headings;
pub(crate) mod openers;
pub(crate) mod pool;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod entry_test;
